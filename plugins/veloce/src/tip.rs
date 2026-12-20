//! A tooltip: a small rounded box with one line of text under what the pointer rests on (a tray icon). It never takes
//! the focus or a click. Asked for with `schedule`; shown by the host's timer after a short rest, gone at once with
//! `schedule(host, None)`.

use crate::flyout;
use crate::layout::Bounds;
use crate::renderer::Renderer;
use crate::scene::{Font, Weight};
use crate::win::{App, log, register_class};
use std::cell::RefCell;
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, Result, w};

const CLASS: PCWSTR = w!("WinRustVeloceTip");
/// The host window's timer that shows a tooltip once the pointer rests.
pub const TIP_TIMER: usize = 5;
const DELAY_MS: u32 = 450;

struct Shown {
    hwnd: HWND,
    _renderer: Option<Renderer>,
    text: String,
    anchor: Bounds,
}

thread_local! {
    static SHOWN: RefCell<Option<Shown>> = const { RefCell::new(None) };
    /// Text and anchor (screen pixels) waiting for the timer.
    static PENDING: RefCell<Option<(String, Bounds)>> = const { RefCell::new(None) };
}

pub fn register() -> Result<()> {
    register_class(CLASS, Some(tip_proc))
}

/// Shows `tip` (text, and the screen rectangle it is about) after a short rest of the pointer, or hides the tooltip
/// with None. Asking again for what is shown or waiting changes nothing.
pub fn schedule(host: HWND, tip: Option<(String, Bounds)>) {
    let same = |t: &(String, Bounds)| {
        SHOWN.with(|s| s.borrow().as_ref().is_some_and(|s| s.text == t.0 && s.anchor == t.1))
            || PENDING.with(|p| p.borrow().as_ref() == Some(t))
    };
    if tip.as_ref().is_some_and(same) {
        return;
    }
    hide();
    let wait = tip.is_some();
    PENDING.with(|p| *p.borrow_mut() = tip);
    // SAFETY: a timer on veloce's own host window.
    unsafe {
        if wait {
            SetTimer(Some(host), TIP_TIMER, DELAY_MS, None);
        } else {
            let _ = KillTimer(Some(host), TIP_TIMER);
        }
    }
}

/// TIP_TIMER: the pointer rested; show what is waiting.
pub fn fire(app: &App) {
    // SAFETY: our own timer.
    let _ = unsafe { KillTimer(Some(app.host()), TIP_TIMER) };
    let Some((text, anchor)) = PENDING.with(|p| p.borrow_mut().take()) else { return };
    if let Err(e) = show(app, text, anchor) {
        log("tooltip", &e);
    }
}

/// Removes the tooltip now.
pub fn hide() {
    PENDING.with(|p| p.borrow_mut().take());
    if let Some(s) = SHOWN.with(|s| s.borrow_mut().take()) {
        drop(s._renderer);
        // SAFETY: our own window.
        let _ = unsafe { DestroyWindow(s.hwnd) };
    }
}

fn show(app: &App, text: String, anchor: Bounds) -> Result<()> {
    let Some(gpu) = app.gpu() else { return Ok(()) };
    let scale = app.scale;
    // One line: a long tooltip is cut at its first line break.
    let line = text.lines().next().unwrap_or("").trim().to_string();
    if line.is_empty() {
        return Ok(());
    }
    let font_px = app.font_px();
    let text_w = gpu.measure(&line, Font::Ui, font_px, Weight::Regular)?;
    let palette = &app.palette;
    let radius = (palette.layout.pill_radius * scale * 0.5).round();
    let scene = flyout::tip_scene(&line, text_w, font_px, scale, radius, (palette.layout.border_width * scale).max(0.0));
    let (x, y) = flyout::place(anchor, scene.width, scene.height, app.monitor(), (6.0 * scale).round());
    // SAFETY: a window of our own class; strings are static.
    let hwnd = unsafe {
        CreateWindowExW(
            WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT,
            CLASS,
            w!("veloce tooltip"),
            WS_POPUP | WS_VISIBLE,
            x as i32,
            y as i32,
            scene.width as i32,
            scene.height as i32,
            None,
            None,
            Some(GetModuleHandleW(None)?.into()),
            None,
        )?
    };
    let renderer = Renderer::new(&gpu, hwnd, scene.width as u32, scene.height as u32).ok();
    if let Some(r) = &renderer {
        r.draw(&scene, palette, 1.0)?;
    }
    SHOWN.with(|s| *s.borrow_mut() = Some(Shown { hwnd, _renderer: renderer, text, anchor }));
    Ok(())
}

extern "system" fn tip_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        // Never in the way of the pointer.
        WM_NCHITTEST => LRESULT(HTTRANSPARENT as isize),
        WM_MOUSEACTIVATE => LRESULT(MA_NOACTIVATE as isize),
        // SAFETY: default handling of a message for our own window.
        _ => unsafe { DefWindowProcW(hwnd, msg, wp, lp) },
    }
}
