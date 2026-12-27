//! Native Win32 layered widget windows (UpdateLayeredWindow, HWND_BOTTOM, zero DWM ears).

use crate::config::{DeskGridConfig, WidgetInstance};
use crate::draw::{self, FocusTimer, HitAction, HitRegion};
use crate::gdi::{DibCanvas, wide};
use crate::glass::{self, GlassParams};
use crate::grid::{DesktopGrid, WidgetSize, system_dpi_scale};
use crate::telemetry::TelemetrySnapshot;
use crate::theme::DeskTheme;
use crate::tray::show_widget_menu;
use crate::wallpaper;
use std::cell::RefCell;
use std::ptr::{null, null_mut};
use std::sync::Once;
use std::time::Instant;
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::Graphics::Gdi::GetStockObject;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

#[derive(Clone, Debug)]
pub enum WidgetEvent {
    EnterEdit,
    AlignAll,
    Remove(String),
    SetSize(String, WidgetSize),
    Moved(String, f64, f64),
    DragEnd,
    Action(HitAction),
}

thread_local! {
    static EVENTS: RefCell<Vec<WidgetEvent>> = const { RefCell::new(Vec::new()) };
}

pub fn push_event(ev: WidgetEvent) { EVENTS.with(|q| q.borrow_mut().push(ev)); }
pub fn drain_events() -> Vec<WidgetEvent> { EVENTS.with(|q| std::mem::take(&mut *q.borrow_mut())) }

struct DragState {
    active: bool,
    start_cursor: POINT,
    start_x: f64,
    start_y: f64,
    last_render: Instant,
}

pub struct WidgetWindow {
    pub hwnd: HWND,
    pub id: String,
    pub x: f64,
    pub y: f64,
    pub w: f64,
    pub h: f64,
    pub edit_mode: bool,
    canvas: Option<DibCanvas>,
    hits: Vec<HitRegion>,
    drag: DragState,
}

static REG_CLASS: Once = Once::new();

impl WidgetWindow {
    pub fn create(inst: &WidgetInstance) -> Box<Self> {
        REG_CLASS.call_once(|| unsafe {
            let cls = wide("DeskGridWidgetWnd");
            let wc = WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(wnd_proc),
                cbClsExtra: 0, cbWndExtra: 0,
                hInstance: GetModuleHandleW(null()),
                hIcon: null_mut(),
                hCursor: LoadCursorW(null_mut(), IDC_ARROW),
                hbrBackground: GetStockObject(0),
                lpszMenuName: null(),
                lpszClassName: cls.as_ptr(),
            };
            RegisterClassW(&wc);
        });

        let (w, h) = inst.size.dimensions();
        let mut bx = Box::new(Self {
            hwnd: null_mut(), id: inst.id.clone(), x: inst.x, y: inst.y, w, h,
            edit_mode: false, canvas: None, hits: Vec::new(),
            drag: DragState { active: false, start_cursor: POINT { x: 0, y: 0 }, start_x: inst.x, start_y: inst.y, last_render: Instant::now() },
        });
        let ptr: *mut WidgetWindow = &mut *bx;
        let dpi = system_dpi_scale();
        let cls = wide("DeskGridWidgetWnd");
        unsafe {
            bx.hwnd = CreateWindowExW(
                WS_EX_LAYERED | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
                cls.as_ptr(), null(), WS_POPUP,
                (inst.x * dpi).round() as i32, (inst.y * dpi).round() as i32,
                (w * dpi).round() as i32, (h * dpi).round() as i32,
                null_mut(), null_mut(), GetModuleHandleW(null()), ptr.cast(),
            );
            ShowWindow(bx.hwnd, SW_SHOWNOACTIVATE);
            SetWindowPos(bx.hwnd, HWND_BOTTOM, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOSENDCHANGING);
        }
        bx
    }

    pub fn set_edit_mode(&mut self, enabled: bool) {
        self.edit_mode = enabled;
        unsafe {
            if enabled {
                SetWindowPos(self.hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            } else {
                SetWindowPos(self.hwnd, HWND_NOTOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                SetWindowPos(self.hwnd, HWND_BOTTOM, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOSENDCHANGING);
            }
        }
    }

    pub fn sync_bounds(&mut self, inst: &WidgetInstance) {
        let (w, h) = inst.size.dimensions();
        self.x = inst.x; self.y = inst.y; self.w = w; self.h = h;
    }

    pub fn render(&mut self, inst: &WidgetInstance, cfg: &DeskGridConfig, theme: &DeskTheme, snap: &TelemetrySnapshot, focus: &FocusTimer, fast_drag: bool) {
        let dpi = system_dpi_scale();
        let (pw, ph) = ((self.w * dpi).round().max(2.0) as i32, (self.h * dpi).round().max(2.0) as i32);
        if self.canvas.as_ref().is_none_or(|c| c.w != pw || c.h != ph) {
            self.canvas = DibCanvas::new(pw, ph);
        }
        let Some(canvas) = self.canvas.as_mut() else { return };
        let pyr = wallpaper::current_pyramid();
        let params = GlassParams {
            logical_x: self.x, logical_y: self.y, logical_w: self.w, logical_h: self.h,
            dpi, theme, is_panel: false, color_tint: draw::card_glass_tint(inst, theme, snap), edit_highlight: self.edit_mode,
        };
        if fast_drag && dpi > 1.25 {
            let (lw, lh) = (self.w.round().max(2.0) as usize, self.h.round().max(2.0) as usize);
            let mut small = vec![0u8; lw * lh * 4];
            glass::render_glass(&pyr, &params, lw, lh, &mut small);
            upscale_nearest(&small, lw, lh, canvas.bytes_mut(), pw as usize, ph as usize);
        } else {
            glass::render_glass(&pyr, &params, pw as usize, ph as usize, canvas.bytes_mut());
        }
        self.hits.clear();
        let (hits, edit_mode) = (&mut self.hits, self.edit_mode);
        canvas.paint_gdip(|g| {
            draw::paint_widget(g, inst, cfg, theme, snap, focus, pw as f32, ph as f32, dpi as f32, edit_mode, hits);
        });
        canvas.present(self.hwnd, (self.x * dpi).round() as i32, (self.y * dpi).round() as i32);
    }
}

impl Drop for WidgetWindow {
    fn drop(&mut self) {
        if !self.hwnd.is_null() {
            unsafe { SetWindowLongPtrW(self.hwnd, GWLP_USERDATA, 0); DestroyWindow(self.hwnd); }
            self.hwnd = null_mut();
        }
    }
}

unsafe extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    if msg == WM_NCCREATE {
        let cs = unsafe { &*(lparam as *const CREATESTRUCTW) };
        unsafe { SetWindowLongPtrW(hwnd, GWLP_USERDATA, cs.lpCreateParams as isize) };
        return 1;
    }
    let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut WidgetWindow;
    if ptr.is_null() { return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) }; }
    let this = unsafe { &mut *ptr };

    match msg {
        WM_WINDOWPOSCHANGING if !this.edit_mode => {
            let wp = unsafe { &mut *(lparam as *mut WINDOWPOS) };
            wp.hwndInsertAfter = HWND_BOTTOM;
            wp.flags &= !SWP_NOZORDER;
            0
        }
        WM_SYSCOMMAND if (wparam & 0xFFF0) == SC_MINIMIZE as usize => 0,
        WM_MOUSEACTIVATE if !this.edit_mode => MA_NOACTIVATE as isize,
        WM_RBUTTONUP => {
            if let Some(ev) = show_widget_menu(this.hwnd, &this.id) { push_event(ev); }
            0
        }
        WM_LBUTTONDOWN => {
            let lx = (lparam & 0xFFFF) as i16 as f32;
            let ly = ((lparam >> 16) & 0xFFFF) as i16 as f32;
            if let Some(hit) = this.hits.iter().find(|h| h.contains(lx, ly)) {
                match hit.action.clone() {
                    HitAction::Remove => push_event(WidgetEvent::Remove(this.id.clone())),
                    HitAction::SetSize(sz) => push_event(WidgetEvent::SetSize(this.id.clone(), sz)),
                    other => push_event(WidgetEvent::Action(other)),
                }
                return 0;
            }
            if this.edit_mode {
                let mut cur = POINT { x: 0, y: 0 };
                unsafe {
                    GetCursorPos(&mut cur);
                    SetCapture(hwnd);
                    SetWindowPos(hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
                }
                this.drag.active = true;
                this.drag.start_cursor = cur;
                this.drag.start_x = this.x;
                this.drag.start_y = this.y;
                this.drag.last_render = Instant::now();
            }
            0
        }
        WM_MOUSEMOVE if this.drag.active => {
            let mut cur = POINT { x: 0, y: 0 };
            unsafe { GetCursorPos(&mut cur) };
            let dpi = system_dpi_scale();
            let nx = this.drag.start_x + (cur.x - this.drag.start_cursor.x) as f64 / dpi;
            let ny = this.drag.start_y + (cur.y - this.drag.start_cursor.y) as f64 / dpi;
            let m = DesktopGrid::metrics();
            let max_x = m.origin_x + m.cols as f64 * crate::grid::PITCH - this.w;
            let max_y = m.origin_y + m.rows as f64 * crate::grid::PITCH - this.h;
            this.x = nx.clamp(8.0, max_x.max(8.0));
            this.y = ny.clamp(8.0, max_y.max(8.0));
            if this.drag.last_render.elapsed().as_millis() >= 20 {
                this.drag.last_render = Instant::now();
                push_event(WidgetEvent::Moved(this.id.clone(), this.x, this.y));
            }
            0
        }
        WM_LBUTTONUP if this.drag.active => {
            this.drag.active = false;
            unsafe { ReleaseCapture() };
            push_event(WidgetEvent::DragEnd);
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

fn upscale_nearest(src: &[u8], sw: usize, sh: usize, dst: &mut [u8], dw: usize, dh: usize) {
    for y in 0..dh {
        let sy = (y * sh / dh).min(sh - 1);
        for x in 0..dw {
            let sx = (x * sw / dw).min(sw - 1);
            let si = (sy * sw + sx) * 4;
            let di = (y * dw + x) * 4;
            dst[di..di + 4].copy_from_slice(&src[si..si + 4]);
        }
    }
}
