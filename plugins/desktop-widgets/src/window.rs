//! One layered top-level window per widget: registration, placement, show/hide and painting.

use std::ptr::null_mut;
use std::sync::Mutex;
use windows_sys::Win32::Foundation::{HWND, POINT, RECT};
use windows_sys::Win32::UI::HiDpi::{GetDpiForSystem, GetDpiForWindow};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use winrust_common::widgets::{Kind, Size, State, ALL};
use crate::canvas::Canvas;
use crate::geom;
use crate::text::Texts;
use crate::theme::Ui;

/// Posted to a widget window to redraw itself from the providers' current snapshots.
pub const WM_REPAINT: u32 = WM_APP + 2;

pub struct Drag {
    pub start_cursor: POINT,
    pub card_start: (i32, i32),
    pub moved: bool,
}

pub struct WidgetWin {
    pub kind: Kind,
    pub hwnd: HWND,
    pub hover: bool,
    pub drag: Option<Drag>,
    canvas: Option<Canvas>,
}

static WINDOWS: Mutex<Vec<(isize, Kind)>> = Mutex::new(Vec::new());

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

pub fn dpi_of(hwnd: HWND) -> i32 {
    let d = unsafe { GetDpiForWindow(hwnd) } as i32;
    if d > 0 { d } else { (unsafe { GetDpiForSystem() }) as i32 }
}

pub fn cursor_pt() -> POINT {
    let mut p: POINT = unsafe { std::mem::zeroed() };
    unsafe { GetCursorPos(&mut p) };
    p
}

pub fn client_size(hwnd: HWND) -> (i32, i32) {
    let mut r: RECT = unsafe { std::mem::zeroed() };
    unsafe { GetWindowRect(hwnd, &mut r) };
    (r.right - r.left, r.bottom - r.top)
}

pub fn register(hinst: windows_sys::Win32::Foundation::HINSTANCE) -> bool {
    let class = wide("WinRustDesktopWidget");
    let wc = WNDCLASSEXW {
        cbSize: std::mem::size_of::<WNDCLASSEXW>() as u32,
        lpfnWndProc: Some(crate::winproc::widget_proc),
        hInstance: hinst,
        hCursor: unsafe { LoadCursorW(null_mut(), IDC_ARROW) },
        lpszClassName: class.as_ptr(),
        ..unsafe { std::mem::zeroed() }
    };
    unsafe { RegisterClassExW(&wc) != 0 }
}

pub fn create_all(hinst: windows_sys::Win32::Foundation::HINSTANCE) {
    for kind in ALL {
        let mut win = Box::new(WidgetWin { kind, hwnd: null_mut(), hover: false, drag: None, canvas: None });
        let class = wide("WinRustDesktopWidget");
        let title = wide(kind.title());
        let ptr = &mut *win as *mut WidgetWin;
        let ex = WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE;
        let (w, h) = geom::window_px(Size::One, 96);
        let hwnd = unsafe { CreateWindowExW(ex, class.as_ptr(), title.as_ptr(), WS_POPUP, 0, 0, w, h, null_mut(), null_mut(), hinst, ptr as *const _) };
        if hwnd.is_null() {
            continue;
        }
        win.hwnd = hwnd;
        if kind == Kind::Apps {
            unsafe { windows_sys::Win32::UI::Shell::DragAcceptFiles(hwnd, 1) };
        }
        std::mem::forget(win); // owned by the window, dropped in WM_NCDESTROY
        windows().push((hwnd as isize, kind));
    }
}

pub fn windows() -> std::sync::MutexGuard<'static, Vec<(isize, Kind)>> {
    WINDOWS.lock().unwrap_or_else(|e| e.into_inner())
}

fn hwnd_of(kind: Kind) -> Option<HWND> {
    windows().iter().find(|&&(_, k)| k == kind).map(|&(h, _)| h as HWND)
}

pub fn repaint_kind(kind: Kind) {
    if let Some(h) = hwnd_of(kind) {
        unsafe { PostMessageW(h, WM_REPAINT, 0, 0) };
    }
}

pub fn repaint_all() {
    let list: Vec<isize> = windows().iter().map(|&(h, _)| h).collect();
    for h in list {
        unsafe { PostMessageW(h as HWND, WM_REPAINT, 0, 0) };
    }
}

pub fn destroy_all() {
    let list: Vec<isize> = windows().iter().map(|&(h, _)| h).collect();
    for h in list {
        unsafe { DestroyWindow(h as HWND) };
    }
}

/// Moves, sizes, shows or hides a widget window according to its saved state and target monitor.
pub fn apply(kind: Kind, state: &State, visible: bool, force: bool, work: RECT, target_dpi: i32) {
    unsafe {
        let Some(hwnd) = hwnd_of(kind) else { return };
        let dpi = if target_dpi > 0 { target_dpi } else { dpi_of(hwnd) };
        let (x, y, w, h) = geom::window_rect(state, dpi, work);
        let mut wr: RECT = std::mem::zeroed();
        GetWindowRect(hwnd, &mut wr);
        let resized = wr.right - wr.left != w || wr.bottom - wr.top != h;
        let moved = wr.left != x || wr.top != y;
        if moved || resized {
            // just above the desktop layer; WM_WINDOWPOSCHANGING enforces the same anchor
            SetWindowPos(hwnd, crate::zorder::anchor(hwnd), x, y, w, h, SWP_NOACTIVATE);
        }
        let shown = IsWindowVisible(hwnd) != 0;
        if visible {
            if !shown {
                // Paint even when paused: a paused layered window with no frame is completely invisible.
                paint_with_dpi(hwnd, dpi);
                ShowWindow(hwnd, SW_SHOWNOACTIVATE);
            } else if force || resized {
                paint_with_dpi(hwnd, dpi);
            }
        } else if shown {
            ShowWindow(hwnd, SW_HIDE);
            if let Some(p) = ptr_of(hwnd) {
                (*p).hover = false;
            }
        }
    }
}

pub fn ptr_of(hwnd: HWND) -> Option<*mut WidgetWin> {
    unsafe {
        let p = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut WidgetWin;
        if p.is_null() { None } else { Some(p) }
    }
}

pub fn paint(hwnd: HWND) {
    paint_with_dpi(hwnd, dpi_of(hwnd));
}

fn paint_with_dpi(hwnd: HWND, dpi: i32) {
    unsafe {
        let Some(p) = ptr_of(hwnd) else { return };
        let win = &mut *p;
        let st = crate::app::widget_state(win.kind);
        let (w, h) = client_size(hwnd);
        if w <= 0 || h <= 0 {
            return;
        }
        let ui = Ui::new(win.kind, st.size, dpi, w, h);
        let stale = win.canvas.as_ref().is_none_or(|c| c.w != w || c.h != h);
        if stale {
            win.canvas = Canvas::new(w, h);
        }
        let Some(canvas) = win.canvas.as_mut() else { return };
        let mut texts = Texts::new();
        let hover = win.hover;
        canvas.shapes(|g| {
            crate::gfx::with_card(g, ui.card.left as f32, ui.card.top as f32, ui.s, |cg| {
                crate::paint::card(cg, &ui, hover, &mut texts);
            });
        });
        let bounds = RECT { left: 0, top: 0, right: w, bottom: h };
        canvas.text(|dc| {
            texts.draw(dc, bounds);
        });
        canvas.present(hwnd);
    }
}
