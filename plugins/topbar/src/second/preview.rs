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
    if (h > 0 && !reused) || h == SEARCH {
        SetTimer(hwnd, PREVIEW_TIMER, crate::bar::input::preview_hover_ms(crate::opt(crate::Opt::PreviewDelay), false, scrub), None);
    }
}

/// The previews of the windows behind the button the pointer rests on (#2550), or Search's tip.
pub(super) unsafe fn show(hwnd: HWND) {
    if fly::any_open() || crate::fullscreen::capture_overlay_active() {
        clear_scrub(hwnd);
        return;
    }
    if HOT.get() == (hwnd, SEARCH) && !floats(hwnd) {
        return search::tip(hwnd);
    }
    let Some(h) = preview_target(hwnd, HOT.get()) else { return };
    let cx = at_monitor(hwnd, || if floats(hwnd) { dock::button_cx(hwnd, h) } else { button_cx(hwnd, h) });
    if cx.is_some_and(|cx| crate::thumbs::show_preview_on(hwnd, h, cx)) {
        SCRUB_BAR.set(hwnd);
    } else {
        clear_scrub(hwnd);
        crate::thumbs::hide_preview(); // another button's
    }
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
}
