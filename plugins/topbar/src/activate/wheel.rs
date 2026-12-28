//! topbar: the wheel over an app's button minimizes, restores, or maximizes its window (#1927, `Opt::WheelWindow`).

use super::*;
use super::focus::last_active_in;

/// How the mouse wheel over an app's button acts on its window (`Opt::WheelWindow`).
/// The original toggle saved `1` (maximize / restore / minimize).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub(crate) enum WheelWindowMode {
    Off = 0,
    MaxRestoreMin = 1,
    MinRestore = 2,
}

impl WheelWindowMode {
    pub(crate) fn from_opt(v: u32) -> Self {
        match v {
            1 => Self::MaxRestoreMin,
            2 => Self::MinRestore,
            _ => Self::Off,
        }
    }
}

pub(crate) fn wheel_window_mode() -> WheelWindowMode {
    WheelWindowMode::from_opt(opt(Opt::WheelWindow))
}

/// How long the wheel stays with the window of its last notch.
const SAME_TURN_MS: u64 = 2000;

thread_local! {
    static LAST: Cell<(HWND, u64)> = const { Cell::new((null_mut(), 0)) }; // the window of the last notch, and when
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Shown { Minimized, Normal, Maximized }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Action {
    None,
    /// Already minimized, scrolling down: cancel any in-flight restore thread without touching `WAS_MAX`.
    CancelRestore,
    Minimize,
    /// Restore from minimized (back to its original maximized/normal state) or bring a background window to front.
    RestoreOrBring,
    /// Change state between Normal and Maximized (and bring to front if behind other windows).
    Resize { maximize: bool },
}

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

fn decide(mode: WheelWindowMode, from: Shown, steps: i32, can_maximize: bool, is_fg: bool) -> Action {
    if steps == 0 {
        return Action::None;
    }
    match mode {
        WheelWindowMode::Off => Action::None,
        WheelWindowMode::MinRestore => match (from, steps) {
            (Shown::Normal | Shown::Maximized, ..=-1) => Action::Minimize,
            (Shown::Minimized, ..=-1) => Action::CancelRestore,
            (Shown::Minimized, 1..) => Action::RestoreOrBring,
            (Shown::Normal | Shown::Maximized, 1..) if !is_fg => Action::RestoreOrBring,
            _ => Action::None,
        },
        WheelWindowMode::MaxRestoreMin => {
            let to = after(from, steps, can_maximize);
            if to == from {
                if from == Shown::Minimized && steps < 0 {
                    Action::CancelRestore
                } else if steps > 0 && !is_fg {
                    Action::RestoreOrBring
                } else {
                    Action::None
                }
            } else if to == Shown::Minimized {
                Action::Minimize
            } else if from == Shown::Minimized {
                Action::RestoreOrBring
            } else {
                Action::Resize { maximize: to == Shown::Maximized }
            }
        }
    }
}

/// Whether `fg` is `w` itself or an owned popup/dialog belonging to `w`.
unsafe fn is_foreground(w: HWND, fg: HWND) -> bool {
    !fg.is_null() && (fg == w || GetWindow(fg, GW_OWNER) == w || GetAncestor(fg, GA_ROOTOWNER) == w)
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
    let mode = wheel_window_mode();
    if mode == WheelWindowMode::Off || steps == 0 {
        return;
    }
    let now = now_ms();
    let (last, at) = LAST.get();
    let last = (now.saturating_sub(at) < SAME_TURN_MS).then_some(last);
    let fg = GetForegroundWindow();
    let Some(w) = pick(wins, last, || last_active_in(wins, (!fg.is_null()).then_some(fg))) else { return };
    LAST.set((w, now));
    let from = if IsIconic(w) != 0 { Shown::Minimized } else if IsZoomed(w) != 0 { Shown::Maximized } else { Shown::Normal };
    let can_maximize = GetWindowLongW(w, GWL_STYLE) as u32 & WS_MAXIMIZEBOX != 0;
    let is_fg = is_foreground(w, fg);
    let action = decide(mode, from, steps, can_maximize, is_fg);
    if action != Action::None {
        clear_toggle();
    }
    match action {
        Action::None => {}
        Action::CancelRestore => focus::cancel_restore(w),
        Action::Minimize => minimize(w),
        Action::RestoreOrBring => bring(w), // like a click: a minimized one comes back as it was, one behind other windows comes to the front
        Action::Resize { maximize } => {
            ShowWindowAsync(w, if maximize { SW_MAXIMIZE } else { SW_RESTORE });
            if !is_fg {
                bring(w);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{Action, Shown::*, WheelWindowMode, after, decide, pick};

    #[test]
    fn wheel_window_mode_preserves_legacy_flag_and_normalizes_unknown_values() {
        assert_eq!(WheelWindowMode::from_opt(0), WheelWindowMode::Off);
        assert_eq!(WheelWindowMode::from_opt(1), WheelWindowMode::MaxRestoreMin);
        assert_eq!(WheelWindowMode::from_opt(2), WheelWindowMode::MinRestore);
        assert_eq!(WheelWindowMode::from_opt(3), WheelWindowMode::Off);
        assert_eq!(WheelWindowMode::from_opt(u32::MAX), WheelWindowMode::Off);
    }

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
    fn min_restore_toggles_between_minimized_and_original_state() {
        let m = WheelWindowMode::MinRestore;
        // scrolling down minimizes any visible window (normal or maximized), and when already minimized cancels any in-flight restore
        assert_eq!(decide(m, Normal, -1, true, true), Action::Minimize);
        assert_eq!(decide(m, Maximized, -1, true, true), Action::Minimize);
        assert_eq!(decide(m, Maximized, -1, true, false), Action::Minimize);
        assert_eq!(decide(m, Minimized, -1, true, false), Action::CancelRestore);
        // scrolling up restores a minimized window to its original state, or brings a background window to front,
        // without ever maximizing a normal foreground window
        assert_eq!(decide(m, Minimized, 1, true, false), Action::RestoreOrBring);
        assert_eq!(decide(m, Minimized, 2, true, false), Action::RestoreOrBring);
        assert_eq!(decide(m, Normal, 1, true, false), Action::RestoreOrBring);
        assert_eq!(decide(m, Maximized, 1, true, false), Action::RestoreOrBring);
        assert_eq!(decide(m, Normal, 1, true, true), Action::None);
        assert_eq!(decide(m, Maximized, 1, true, true), Action::None);
        assert_eq!(decide(m, Normal, 0, true, false), Action::None);
    }

    #[test]
    fn max_restore_min_keeps_original_three_state_stepping() {
        let m = WheelWindowMode::MaxRestoreMin;
        assert_eq!(decide(m, Minimized, 1, true, false), Action::RestoreOrBring);
        assert_eq!(decide(m, Normal, 1, true, true), Action::Resize { maximize: true });
        assert_eq!(decide(m, Normal, 1, false, true), Action::None);
        assert_eq!(decide(m, Normal, 1, false, false), Action::RestoreOrBring);
        assert_eq!(decide(m, Maximized, 1, true, true), Action::None);
        assert_eq!(decide(m, Maximized, 1, true, false), Action::RestoreOrBring);
        assert_eq!(decide(m, Maximized, -1, true, true), Action::Resize { maximize: false });
        assert_eq!(decide(m, Maximized, -2, true, true), Action::Minimize);
        assert_eq!(decide(m, Normal, -1, true, true), Action::Minimize);
        assert_eq!(decide(m, Minimized, -1, true, false), Action::CancelRestore);
        assert_eq!(decide(m, Minimized, -2, true, false), Action::CancelRestore);
        assert_eq!(decide(WheelWindowMode::Off, Normal, -1, true, true), Action::None);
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
}
