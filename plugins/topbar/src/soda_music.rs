//! Soda Music (汽水音乐) places a separate topmost player over the bottom right corner.
//! Leave its window alone. Measure against the bar itself, never the tray that moves to make room.

use super::*;
use windows_sys::Win32::Graphics::Dwm::DWMWA_CLOAKED;

thread_local! {
    static SLOT: Cell<(i32, i32)> = const { Cell::new((0, 0)) }; // bar width, reserved pixels
}

// Ignore a stale measurement while the bar is changing size or switching sides.
pub(super) fn width(w: i32) -> i32 {
    let (measured, reserved) = SLOT.get();
    if reserved == 0 || w != measured || vert() || at_top() || dock() || second::lent() { 0 } else { reserved }
}

// The transparent margins can extend beyond the screen. Count the gap to the right as well,
// but ignore a floating player away from the corner, a popup or a window on another monitor.
fn reservation(bar: RECT, player: RECT) -> i32 {
    let (w, h) = (player.right - player.left, player.bottom - player.top);
    let height = bar.bottom - bar.top;
    let overlap = bar.bottom.min(player.bottom) - bar.top.max(player.top);
    let space = bar.right - player.left;
    if height <= 0 || h <= 0 || h > 2 * height || w < 3 * h || 2 * overlap < height.min(h)
        || (bar.right - player.right).abs() > height || space <= 0 || space > (bar.right - bar.left) / 2 {
        return 0;
    }
    space
}

unsafe fn measure(bar: RECT) -> i32 {
    let class = wide("Chrome_WidgetWin_1");
    let flags = WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE;
    let mut h = null_mut();
    loop {
        h = FindWindowExW(null_mut(), h, class.as_ptr(), null());
        if h.is_null() { return 0; }
        if GetWindowLongW(h, GWL_EXSTYLE) as u32 & flags != flags || IsWindowVisible(h) == 0 || IsIconic(h) != 0 {
            continue;
        }
        let mut r = RECT::default();
        if GetWindowRect(h, &mut r) == 0 { continue; }
        let space = reservation(bar, r);
        if space == 0 || !exe_of(h).ends_with(r"\sodamusic.exe") { continue; } // exe_of lowercases the path
        let mut cloaked = 0u32;
        DwmGetWindowAttribute(h, DWMWA_CLOAKED as u32, &mut cloaked as *mut _ as *mut _, 4);
        if cloaked == 0 { return space; }
    }
}

pub(super) unsafe fn poll() {
    let hwnd = BAR.load(Relaxed) as HWND;
    let mut bar = RECT::default();
    let next = if !hwnd.is_null() && !vert() && !at_top() && !dock() && GetWindowRect(hwnd, &mut bar) != 0 {
        (bar.right - bar.left, measure(bar))
    } else {
        (0, 0)
    };
    if SLOT.replace(next) != next && !hwnd.is_null() {
        InvalidateRect(hwnd, null(), 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const BAR_RECT: RECT = RECT { left: 0, top: 1032, right: 1920, bottom: 1080 };
    const PLAYER: RECT = RECT { left: 1520, top: 1036, right: 1908, bottom: 1100 };

    #[test]
    fn counts_the_right_margin_and_clipped_shadow() {
        assert_eq!(reservation(BAR_RECT, PLAYER), 400);
        let bar = RECT { left: -2880, top: 1548, right: 0, bottom: 1620 };
        let player = RECT { left: -600, top: 1554, right: -18, bottom: 1650 };
        assert_eq!(reservation(bar, player), 600);
    }

    #[test]
    fn other_windows_and_positions_leave_the_clock_in_place() {
        for r in [
            RECT { bottom: 1032, top: 968, ..PLAYER },
            RECT { top: 1080, bottom: 1144, ..PLAYER },
            RECT { left: 1000, right: 1388, ..PLAYER },
            RECT { left: 1920, right: 2308, ..PLAYER },
            RECT { top: 600, ..PLAYER },
            RECT { left: 1820, ..PLAYER },
        ] {
            assert_eq!(reservation(BAR_RECT, r), 0);
        }
    }

    #[test]
    fn the_tray_moves_but_the_desktop_corner_stays_put() {
        if vert() || at_top() || dock() { return; }
        unsafe {
            let bar = CreateWindowExW(0, wide("STATIC").as_ptr(), null(), WS_POPUP, 0, 0, 1920, 48,
                HWND_MESSAGE, null_mut(), GetModuleHandleW(null()), null());
            assert!(!bar.is_null());
            let before = layout(1920);
            SLOT.set((1920, reservation(BAR_RECT, PLAYER)));
            let moved = layout(1920);
            assert_eq!(moved.clock.1, before.clock.1 - 400);
            assert_eq!(moved.sys.0, before.sys.0 - 400);
            assert_eq!(moved.apps.0, before.apps.0 - 400);
            assert_eq!(moved.showdesk_x, before.showdesk_x);
            assert_eq!(hit(bar, moved.clock.1 - 1, 24), CLOCK);
            assert_eq!(hit(bar, 1600, 24), NONE);
            assert_eq!(hit(bar, 1919, 24), SHOWDESK);
            assert_eq!(width(1280), 0);
            SLOT.set((1920, 0));
            assert_eq!(layout(1920).clock, before.clock);
            DestroyWindow(bar);
        }
    }
}
