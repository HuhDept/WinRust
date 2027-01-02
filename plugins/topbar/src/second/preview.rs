//! Secondary bar hover preview scheduling and hover scrubbing state.

use crate::*;
use crate::second::{HOT, at_monitor, dock, floats, search};
use super::{PREVIEW_TIMER, button_cx};

thread_local! {
    static SCRUB_BAR: Cell<HWND> = const { Cell::new(null_mut()) };
}

pub(super) fn clear_scrub(hwnd: HWND) {
    if SCRUB_BAR.get() == hwnd { SCRUB_BAR.set(null_mut()); }
}

pub(super) fn preview_target(hwnd: HWND, (on, hit): (HWND, i32)) -> Option<i32> {
    (on == hwnd && hit > 0).then_some(hit) // Start is 0 and tray and status items are negative
}

/// Allocation-free check whether button `i` has at least one window on this bar.
unsafe fn has_wins_here(hwnd: HWND, i: i32) -> bool {
    if i <= 0 { return false; }
    let own = crate::opt(crate::Opt::OwnMonitor) != 0;
    let mon = if own { MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST) } else { null_mut() };
    BTNS.with_borrow(|b| b.get(i as usize).is_some_and(|item| {
        if own { item.wins.iter().any(|&w| MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST) == mon) } else { !item.wins.is_empty() }
    }))
}

/// Arms or reuses hover preview timer after a secondary bar hover target transition.
pub(super) unsafe fn on_hover_change(hwnd: HWND, h: i32) {
    let open = crate::thumbs::preview_open_on_bar(hwnd);
    let reused = h > 0 && crate::thumbs::select_open_button(hwnd, h);
    let has_wins = open && !reused && has_wins_here(hwnd, h);
    let (next_arm, scrub) = crate::bar::input::step_scrub(SCRUB_BAR.get() == hwnd, h, has_wins, open, reused);
    if next_arm { SCRUB_BAR.set(hwnd); } else { clear_scrub(hwnd); }
    if (h >= 0 && !reused) || h == SEARCH {
        SetTimer(hwnd, PREVIEW_TIMER, crate::bar::input::preview_hover_ms(crate::opt(crate::Opt::PreviewDelay), false, scrub), None);
    }
}

/// The previews of the windows behind the button the pointer rests on (#2550), or its name: an app with no window here,
/// Start, Search.
pub(super) unsafe fn show(hwnd: HWND) {
    if fly::any_open() || crate::fullscreen::capture_overlay_active() {
        clear_scrub(hwnd);
        return;
    }
    if HOT.get() == (hwnd, SEARCH) && !floats(hwnd) {
        return search::tip(hwnd);
    }
    let (on, h) = HOT.get();
    if on != hwnd || h < 0 {
        return; // the tray and the status items say their name at once (WM_MOUSEMOVE)
    }
    let cx = at_monitor(hwnd, || if floats(hwnd) { dock::button_cx(hwnd, h) } else { button_cx(hwnd, h) });
    if preview_target(hwnd, (on, h)).is_some() && cx.is_some_and(|cx| crate::thumbs::show_preview_on(hwnd, h, cx)) {
        SCRUB_BAR.set(hwnd);
        return;
    }
    clear_scrub(hwnd);
    crate::thumbs::hide_preview(); // another button's
    let (mut c, mut b): (RECT, RECT) = (zeroed(), zeroed());
    if let Some(cx) = cx && GetClientRect(hwnd, &mut c) != 0 && GetWindowRect(hwnd, &mut b) != 0 {
        tray::hover::start(hwnd, None, h, tip_line(crate::second::edge_of(hwnd).is_vert(), cx, b, c));
    }
}

/// The line across the bar at `cx` (screen x, or screen y on a side edge) in its client area `c`: what the tip is
/// centred on. `b`: the bar's window.
fn tip_line(vert: bool, cx: i32, b: RECT, c: RECT) -> RECT {
    if vert { RECT { top: cx - b.top, bottom: cx - b.top, ..c } } else { RECT { left: cx - b.left, right: cx - b.left, ..c } }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::second::layout::CHEV;

    #[test]
    fn secondary_preview_targets_an_app_on_the_hovered_bar() {
        let bar = std::ptr::without_provenance_mut(1);
        let other = std::ptr::without_provenance_mut(2);
        assert_eq!(preview_target(bar, (bar, 1)), Some(1));
        assert_eq!(preview_target(bar, (other, 1)), None);
        for hit in [NONE, 0, CLOCK, CHEV, TAPP, TAPP + 1] {
            assert_eq!(preview_target(bar, (bar, hit)), None);
        }
    }

    #[test]
    fn a_tip_is_centred_on_its_button_on_every_edge() {
        let side = RECT { left: 0, top: -1440, right: 60, bottom: 0 }; // on a monitor above the main one
        let r = tip_line(true, -1000, side, RECT { left: 0, top: 0, right: 60, bottom: 1440 });
        assert_eq!((r.left, r.top, r.right, r.bottom), (0, 440, 60, 440));
        let flat = RECT { left: -1920, top: 1020, right: 0, bottom: 1080 };
        let r = tip_line(false, -1000, flat, RECT { left: 0, top: 0, right: 1920, bottom: 60 });
        assert_eq!((r.left, r.top, r.right, r.bottom), (920, 0, 920, 60));
    }
}
