//! Drag the inner edge of a titled side bar. Preview only the grabbed window;
//! changing the work areas of every monitor waits until the button is released.
use super::*;
use std::sync::{LazyLock, atomic::AtomicU32};
use windows_sys::Win32::UI::HiDpi::GetDpiForWindow;

const MIN: u32 = 120;
const MAX: u32 = 420;
const WIDTH_FILE: &str = "topbar-side-width.txt";

// Shared by all monitors. Geometry queries must not read the file on every paint.
static SAVED_WIDTH: LazyLock<AtomicU32> = LazyLock::new(|| AtomicU32::new(read_width()));

fn read_width() -> u32 {
    std::fs::read_to_string(options::appdata_file(WIDTH_FILE)).ok().and_then(|s| s.trim().parse().ok()).unwrap_or(0)
}

pub(super) fn saved_width() -> u32 {
    SAVED_WIDTH.load(Relaxed)
}

pub(super) fn reload() -> bool {
    let next = read_width();
    SAVED_WIDTH.swap(next, Relaxed) != next
}

pub(super) fn save_width(value: u32) {
    SAVED_WIDTH.store(value, Relaxed);
    let path = options::appdata_file(WIDTH_FILE);
    if value == 0 {
        let _ = winrust_common::user_fs::remove_file(path);
    } else {
        let _ = winrust_common::user_fs::write(path, value.to_string());
    }
}

pub(super) fn width(delta: i32, titles: bool, saved: u32) -> i32 {
    if titles && saved != 0 { saved.clamp(MIN, MAX) as i32 } else { fit::side_width(delta, titles) }
}

#[derive(Clone, Copy)]
struct Drag {
    hwnd: HWND,
    left: bool,
    start: RECT,
    grab: i32,
    scale: f32,
}

thread_local! {
    static DRAG: Cell<Option<Drag>> = const { Cell::new(None) };
}

pub(crate) fn active(hwnd: HWND) -> bool {
    DRAG.get().is_some_and(|d| d.hwnd == hwnd)
}

fn grip(left: bool, x: i32, w: i32, scale: f32) -> bool {
    let inset = if left { w - 1 - x } else { x };
    (0..(5.0 * scale).round() as i32).contains(&inset)
}

impl Drag {
    fn logical(self, x: i32) -> u32 {
        let delta = if self.left { x - self.grab } else { self.grab - x };
        let px = self.start.right - self.start.left + delta;
        ((px as f32 / self.scale).round() as u32).clamp(MIN, MAX)
    }

    fn bounds(self, logical: u32) -> (i32, i32) {
        let w = (logical as f32 * self.scale) as i32;
        (if self.left { self.start.left } else { self.start.right - w }, w)
    }
}

pub(super) unsafe fn input(hwnd: HWND, msg: u32, lp: LPARAM) -> Option<LRESULT> {
    if !matches!(msg, WM_SETCURSOR | WM_LBUTTONDOWN | WM_MOUSEMOVE | WM_LBUTTONUP | WM_CANCELMODE | WM_CAPTURECHANGED | WM_DESTROY | WM_DISPLAYCHANGE | WM_DPICHANGED) {
        return None;
    }
    if let Some(d) = DRAG.get().filter(|d| d.hwnd == hwnd) {
        if msg == WM_SETCURSOR {
            SetCursor(LoadCursorW(null_mut(), IDC_SIZEWE));
            return Some(1);
        }
        let mut pt = POINT::default();
        let valid = second::bar_side_titles(hwnd) && d.left == (second::edge_of(hwnd) == workarea::Edge::Left)
            && matches!(msg, WM_MOUSEMOVE | WM_LBUTTONUP) && GetCursorPos(&mut pt) != 0;
        if valid && msg == WM_MOUSEMOVE {
            let (x, w) = d.bounds(d.logical(pt.x));
            let mut r = RECT::default();
            if GetWindowRect(hwnd, &mut r) != 0 && (r.left, r.right - r.left) != (x, w) {
                SetWindowPos(hwnd, null_mut(), x, d.start.top, w, d.start.bottom - d.start.top, SWP_NOACTIVATE | SWP_NOZORDER);
                InvalidateRect(hwnd, null(), 0);
            }
            return Some(0);
        }
        DRAG.set(None);
        drop_target::bar_press(false);
        if GetCapture() == hwnd { ReleaseCapture(); }
        if valid && d.logical(pt.x) != d.logical(d.grab) && !i18n::policy::read_shell_policy().no_set_taskbar {
            save_width(d.logical(pt.x));
        }
        if !matches!(msg, WM_DESTROY | WM_DISPLAYCHANGE | WM_DPICHANGED) {
            place(BAR.load(Relaxed) as HWND);
            InvalidateRect(hwnd, null(), 0);
            return Some(0);
        }
        return None;
    }
    if !matches!(msg, WM_SETCURSOR | WM_LBUTTONDOWN) || !second::bar_side_titles(hwnd) { return None; }
    if msg == WM_SETCURSOR && lp as u16 != HTCLIENT as u16 { return None; }
    let left = second::edge_of(hwnd) == workarea::Edge::Left;
    let mut start = RECT::default();
    let mut pt = POINT::default();
    if GetWindowRect(hwnd, &mut start) == 0 { return None; }
    if msg == WM_LBUTTONDOWN {
        pt.x = start.left + lp as i16 as i32;
    } else if GetCursorPos(&mut pt) == 0 {
        return None;
    }
    let scale = GetDpiForWindow(hwnd).max(96) as f32 / 96.0;
    if !grip(left, pt.x - start.left, start.right - start.left, scale) { return None; }
    if msg == WM_SETCURSOR {
        SetCursor(LoadCursorW(null_mut(), IDC_SIZEWE));
        return Some(1);
    }
    if i18n::policy::read_shell_policy().no_set_taskbar { return None; }
    SetCapture(hwnd);
    if GetCapture() != hwnd { return None; }
    DRAG.set(Some(Drag { hwnd, left, start, grab: pt.x, scale }));
    drop_target::bar_press(true);
    if hwnd == BAR.load(Relaxed) as HWND {
        tray::hover::leave(hwnd);
        hide_tip(hwnd);
        thumbs::hide_preview();
    }
    Some(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_titled_bars_use_a_saved_width() {
        assert_eq!(width(-6, true, 0), 196);
        assert_eq!(width(8, false, 216), 68);
        assert_eq!(width(0, true, 216), 216);
        assert_eq!(width(0, true, u32::MAX), MAX as i32);
        assert_eq!(width(0, true, 1), MIN as i32);
    }

    #[test]
    fn only_the_inner_edge_is_a_grip() {
        assert!(grip(true, 219, 220, 1.0));
        assert!(!grip(true, 214, 220, 1.0));
        assert!(grip(false, 8, 440, 2.0));
        assert!(!grip(false, 10, 440, 2.0));
        assert!(!grip(false, -1, 440, 2.0));
    }

    #[test]
    fn resize_keeps_the_outer_edge_on_a_negative_origin_monitor() {
        let start = RECT { left: -630, right: -300, ..Default::default() };
        let right = Drag { hwnd: null_mut(), left: false, start, grab: -627, scale: 1.5 };
        let left = Drag { left: true, grab: -304, ..right };
        assert_eq!(right.logical(-627), 220);
        assert_eq!(right.bounds(right.logical(-687)), (-690, 390));
        assert_eq!(left.bounds(left.logical(-244)), (-630, 390));
        assert_eq!(right.logical(0), MIN);
        assert_eq!(left.logical(2000), MAX);
    }
}
