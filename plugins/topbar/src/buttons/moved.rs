//! "Only this monitor's windows": a window moved to another display changes bars, and no window event says so (the
//! foreground stays the same), so the bar looks on its one second tick.

use super::*;
use std::hash::{DefaultHasher, Hash, Hasher};

thread_local! {
    static SEEN: Cell<u64> = const { Cell::new(0) };
}

/// Which display each window is on, as one number.
fn places(wins: impl Iterator<Item = isize>, monitor: impl Fn(isize) -> isize) -> u64 {
    let mut h = DefaultHasher::new();
    wins.for_each(|w| (w, monitor(w)).hash(&mut h));
    h.finish()
}

/// Puts the buttons on the right bars again after a window changed displays.
pub(crate) unsafe fn follow_moved_windows(hwnd: HWND) {
    if opt(Opt::OwnMonitor) == 0 || !second::enabled() { return; }
    let now = BTNS.with_borrow(|b| places(b.iter().flat_map(|b| &b.wins).map(|&w| w as isize), |w| mon_id(MonitorFromWindow(w as HWND, MONITOR_DEFAULTTONEAREST))));
    if SEEN.replace(now) != now {
        refresh_windows();
        InvalidateRect(hwnd, null(), 0);
        second::invalidate();
    }
}

#[cfg(test)]
mod tests {
    use super::places;

    #[test]
    fn a_window_on_another_display_changes_the_number() {
        let sig = |second: isize| places([10, 20].into_iter(), |w| if w == 20 { second } else { 1 });
        assert_eq!(sig(1), sig(1));
        assert_ne!(sig(1), sig(2)); // the same windows, one of them moved
    }
}
