//! topbar: the wheel over an app's button minimizes, restores and maximizes its window (#1927, `Opt::WheelWindow`)
//! or cycles between windows in a grouped button (`wheel_cycle`).

use super::*;
use super::focus::last_active_in;

/// How long the wheel stays with the window of its last notch.
const SAME_TURN_MS: u64 = 2000;
/// How long rapid wheel-cycle notches chain from the last targeted window while focus activation settles.
const CYCLE_PENDING_MS: u64 = 500;

thread_local! {
    static LAST: Cell<(HWND, u64)> = const { Cell::new((null_mut(), 0)) }; // the window of the last notch, and when
    static LAST_CYCLE: Cell<(HWND, u64)> = const { Cell::new((null_mut(), 0)) }; // the last window targeted by wheel_cycle
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shown { Minimized, Normal, Maximized }

/// Where the notches of one message (up is positive) take a window, a step each. A minimized one only comes back: `bring`
/// restores it on another thread, and maximizing it before that is done could be undone by it.
fn after(from: Shown, steps: i32, can_maximize: bool) -> Shown {
    match (from, steps) {
        (Shown::Minimized, 1..) | (Shown::Maximized, -1) => Shown::Normal,
        (Shown::Normal, 1..) if can_maximize => Shown::Maximized,
        (Shown::Normal, ..=-1) | (Shown::Maximized, ..=-2) => Shown::Minimized,
        _ => from,
    }
}

/// The window of a button the wheel works: the one it worked a moment ago, else the active or most recently used one.
/// Minimizing a window can activate the next one of its group: without `last` one turn of the wheel would go through them
/// all, and turning it back would not bring back the window it just minimized.
fn pick<T: Copy + PartialEq>(wins: &[T], last: Option<T>, recent: impl FnOnce() -> Option<T>) -> Option<T> {
    match wins {
        [] => None,
        [w] => Some(*w),
        _ => last.filter(|w| wins.contains(w)).or_else(recent).or(wins.first().copied()),
    }
}

/// `steps` notches of the wheel over the button of `wins`. Nothing here waits for the window's program: a busy one must not
/// hold the bar.
pub(crate) unsafe fn wheel_window(wins: &[HWND], steps: i32) {
    if steps == 0 {
        return;
    }
    let now = now_ms();
    let (last, at) = LAST.get();
    let last = (now.saturating_sub(at) < SAME_TURN_MS).then_some(last);
    let fg = GetForegroundWindow();
    let Some(w) = pick(wins, last, || last_active_in(wins, (!fg.is_null()).then_some(fg))) else { return };
    LAST.set((w, now));
    let from = if IsIconic(w) != 0 { Shown::Minimized } else if IsZoomed(w) != 0 { Shown::Maximized } else { Shown::Normal };
    let to = after(from, steps, GetWindowLongW(w, GWL_STYLE) as u32 & WS_MAXIMIZEBOX != 0);
    if to == from {
        return;
    }
    if to == Shown::Minimized {
        minimize(w);
        return;
    }
    if from != Shown::Minimized {
        ShowWindowAsync(w, if to == Shown::Maximized { SW_MAXIMIZE } else { SW_RESTORE });
    }
    if from == Shown::Minimized || w != fg {
        bring(w); // like a click: a minimized one comes back as it was, one behind other windows comes to the front
    }
}

/// Picks the next window to activate when cycling a multi-window button by `steps` wheel notches.
/// Up is positive (`steps > 0`) and steps backward; down is negative (`steps < 0`) and steps forward,
/// matching `step_desktops` and Alt+Tab wheel direction.
fn cycle_target<T: Copy + PartialEq>(wins: &[T], current: Option<T>, steps: i32) -> Option<T> {
    if wins.len() <= 1 || steps == 0 {
        return None;
    }
    let n = wins.len() as i64;
    let delta = -(steps as i64);
    let idx = match current.and_then(|c| wins.iter().position(|&w| w == c)) {
        Some(i) => (i as i64 + delta).rem_euclid(n),
        None if delta > 0 => (delta - 1).rem_euclid(n),
        None => delta.rem_euclid(n),
    };
    Some(wins[idx as usize])
}

/// Cycles between windows of a grouped taskbar button by `steps` wheel notches (scroll down = next, scroll up = previous).
/// Requires at least two windows so single-window buttons keep their normal wheel fallthrough.
#[allow(dead_code)] // wired into WM_MOUSEWHEEL routing in a follow-up ticket
pub(crate) unsafe fn wheel_cycle(wins: &[HWND], steps: i32) {
    if steps == 0 || wins.len() <= 1 {
        return;
    }
    // Sort a local copy by HWND so cycling order does not shift as foreground Z-order changes (matching `click_group`).
    let mut ordered: Vec<HWND> = wins.to_vec();
    ordered.sort_unstable_by_key(|&w| w as usize);

    let now = now_ms();
    let (last, at) = LAST_CYCLE.get();
    let recent_wheel = (!last.is_null() && now.saturating_sub(at) <= CYCLE_PENDING_MS)
        .then_some(last)
        .filter(|w| ordered.contains(w));
    let fg = GetForegroundWindow();
    let fg_opt = (!fg.is_null()).then_some(fg);
    let current = recent_wheel
        .or_else(|| fg_opt.filter(|w| ordered.contains(w)))
        .or_else(|| last_active_in(&ordered, fg_opt));

    let Some(target) = cycle_target(&ordered, current, steps) else {
        return;
    };
    LAST_CYCLE.set((target, now));
    here::bring_here(target);
}

#[cfg(test)]
mod tests {
    use super::{after, cycle_target, pick, Shown::*};

    #[test]
    fn each_notch_is_one_step_and_the_ends_hold() {
        assert_eq!([Minimized, Normal, Maximized].map(|s| after(s, 1, true)), [Normal, Maximized, Maximized]);
        assert_eq!([Minimized, Normal, Maximized].map(|s| after(s, -1, true)), [Minimized, Minimized, Normal]);
        assert_eq!([Minimized, Normal, Maximized].map(|s| after(s, 0, true)), [Minimized, Normal, Maximized]);
        assert_eq!(after(Maximized, -2, true), Minimized); // two notches in one message
        assert_eq!(after(Minimized, 2, true), Normal); // it comes back first
    }

    #[test]
    fn a_window_without_a_maximize_box_is_not_maximized() {
        assert_eq!(after(Normal, 1, false), Normal);
        assert_eq!(after(Minimized, 1, false), Normal);
        assert_eq!(after(Normal, -1, false), Minimized);
    }

    #[test]
    fn the_wheel_stays_with_its_window_then_takes_the_recent_one() {
        assert_eq!(pick(&[1, 2, 3], Some(3), || Some(2)), Some(3));
        assert_eq!(pick(&[1, 2, 3], None, || Some(2)), Some(2));
        assert_eq!(pick(&[1, 2, 3], Some(9), || Some(2)), Some(2)); // the last notch was on another button
        assert_eq!(pick(&[1, 2, 3], None, || None), Some(1));
        assert_eq!(pick(&[1], Some(9), || None), Some(1));
        assert_eq!(pick::<i32>(&[], Some(9), || Some(9)), None);
    }

    #[test]
    fn wheel_cycle_requires_multiple_windows_and_nonzero_steps() {
        assert_eq!(cycle_target::<u32>(&[], None, -1), None);
        assert_eq!(cycle_target(&[10], Some(10), -1), None);
        assert_eq!(cycle_target(&[10], None, 1), None);
        assert_eq!(cycle_target(&[10, 20], Some(10), 0), None);
    }

    #[test]
    fn wheel_cycle_wraps_forward_on_scroll_down_and_backward_on_scroll_up() {
        let wins = [10, 20, 30];
        // scroll down (negative steps) -> next window
        assert_eq!(cycle_target(&wins, Some(10), -1), Some(20));
        assert_eq!(cycle_target(&wins, Some(20), -1), Some(30));
        assert_eq!(cycle_target(&wins, Some(30), -1), Some(10));
        // scroll up (positive steps) -> previous window
        assert_eq!(cycle_target(&wins, Some(10), 1), Some(30));
        assert_eq!(cycle_target(&wins, Some(30), 1), Some(20));
        assert_eq!(cycle_target(&wins, Some(20), 1), Some(10));
        // multi-notch wraparound and extreme step values
        assert_eq!(cycle_target(&wins, Some(10), -2), Some(30));
        assert_eq!(cycle_target(&wins, Some(10), 2), Some(20));
        assert_eq!(cycle_target(&wins, Some(10), -4), Some(20));
        assert_eq!(cycle_target(&wins, Some(10), 4), Some(30));
        assert_eq!(cycle_target(&wins, Some(10), i32::MIN), Some(30));
        assert_eq!(cycle_target(&wins, Some(10), i32::MAX), Some(30));
    }

    #[test]
    fn wheel_cycle_enters_ends_when_current_is_missing_or_foreign() {
        let wins = [10, 20, 30];
        assert_eq!(cycle_target(&wins, None, -1), Some(10));
        assert_eq!(cycle_target(&wins, None, 1), Some(30));
        assert_eq!(cycle_target(&wins, Some(99), -1), Some(10));
        assert_eq!(cycle_target(&wins, Some(99), 1), Some(30));
    }
}
