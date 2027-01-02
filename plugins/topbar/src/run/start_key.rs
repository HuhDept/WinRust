//! Only lone Win releases can request Start. Keep the optional double tap wait on
//! the hook thread so a second press can cancel it even when the bar is busy.

use super::*;

const DOUBLE_TAP_MS: u32 = 300;
const TASKLIST_DEDUP_MS: u64 = 400;

static LAST_START_POST: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TasklistAction {
    /// Explorer is running: leave `SC_TASKLIST` / `HSHELL_TASKMAN` to Explorer.
    Pass,
    /// Explorer is absent and WinRust Start was just triggered: consume without double-toggling.
    Swallow,
    /// Explorer is absent and Start was not just triggered: consume and toggle WinRust Start.
    OpenAndSwallow,
}

/// Decides how `WM_SYSCOMMAND(SC_TASKLIST)` and `HSHELL_TASKMAN` are handled on the bar / `Shell_TrayWnd` host (#5205).
pub(crate) fn tasklist_action(explorer_up: bool, now: u64, last_start_ms: u64) -> TasklistAction {
    if explorer_up {
        return TasklistAction::Pass;
    }
    if last_start_ms != 0 && now.saturating_sub(last_start_ms) < TASKLIST_DEDUP_MS {
        TasklistAction::Swallow
    } else {
        TasklistAction::OpenAndSwallow
    }
}

pub(crate) unsafe fn note_start_handled() {
    LAST_START_POST.store(now_ms(), Relaxed);
}

pub(crate) unsafe fn on_tasklist(explorer_up: bool) -> TasklistAction {
    let now = now_ms();
    let act = tasklist_action(explorer_up, now, LAST_START_POST.load(Relaxed));
    if act == TasklistAction::OpenAndSwallow {
        LAST_START_POST.store(now, Relaxed);
    }
    act
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tap {
    Idle,
    Pending { timer: usize, until: u64 },
    Second,
}

thread_local! {
    static TAP: Cell<Tap> = const { Cell::new(Tap::Idle) };
}

pub(super) fn solo(prev_win: u8, mods: u32) -> bool {
    // held_mods includes the Win key just added by track_win_key.
    prev_win == 0 && mods & !sc::MOD_WIN == 0
}

impl Tap {
    fn press(self, now: u64) -> Self {
        match self {
            Self::Pending { until, .. } if now < until => Self::Second,
            _ => Self::Idle,
        }
    }

    fn release(self, enabled: bool, now: u64, arm: impl FnOnce() -> usize) -> (Self, bool) {
        if self == Self::Second {
            return (Self::Idle, false);
        }
        if enabled {
            let timer = arm();
            if timer != 0 {
                return (Self::Pending { timer, until: now + u64::from(DOUBLE_TAP_MS) }, false);
            }
        }
        (Self::Idle, true)
    }

    fn due(self, id: usize, now: u64) -> bool {
        matches!(self, Self::Pending { timer, until } if timer == id && now >= until)
    }
}

unsafe fn open() {
    LAST_START_POST.store(now_ms(), Relaxed);
    PostMessageW(BAR.load(Relaxed) as HWND, WIN_START, 0, 0);
}

pub(super) unsafe fn cancel_pending() {
    if let Tap::Pending { timer, .. } = TAP.get() {
        KillTimer(null_mut(), timer);
        TAP.set(Tap::Idle);
    }
}

/// A second down cancels the first tap even if the second key is held past the deadline.
pub(super) unsafe fn press() {
    let old = TAP.get();
    let next = old.press(now_ms());
    cancel_pending();
    if matches!(old, Tap::Pending { .. }) && next == Tap::Idle {
        open(); // WM_TIMER has not run yet, but the first tap already expired.
    }
    TAP.set(next);
}

/// The hook still masks both lone releases for Explorer, even if neither opens our Start.
pub(super) unsafe fn release() {
    let enabled = opt(Opt::IgnoreDoubleWin) != 0;
    let (next, start) = TAP.get().release(enabled, now_ms(), || SetTimer(null_mut(), 0, DOUBLE_TAP_MS, None));
    TAP.set(next);
    if start { open(); }
}

pub(crate) unsafe fn timer(id: usize) {
    // KillTimer does not remove a WM_TIMER already in the queue.
    let now = now_ms();
    if TAP.get().due(id, now) {
        cancel_pending();
        open();
    } else if let Tap::Pending { timer, until } = TAP.get() && timer == id {
        // An early tick should only wait out the remainder, not another full interval.
        SetTimer(null_mut(), id, (until - now) as u32, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use sc::{MOD_ALT, MOD_CONTROL, MOD_SHIFT, MOD_WIN};

    #[test]
    fn ctrl_held_across_both_win_taps_never_arms_start() {
        for vk in [VK_LWIN, VK_RWIN] {
            let mut win = 0;
            for _ in 0..2 {
                assert!(!solo(win, MOD_CONTROL | MOD_WIN));
                win = synth::win_down_after(win, vk.into(), true);
                win = synth::win_down_after(win, vk.into(), false);
            }
            assert!(solo(win, MOD_WIN));
        }
        assert!(!solo(1, MOD_WIN));
        assert!(!solo(2, MOD_WIN));
        assert!(!solo(0, MOD_SHIFT | MOD_WIN));
        assert!(!solo(0, MOD_ALT | MOD_WIN));
    }

    #[test]
    fn single_tap_is_immediate_by_default_and_if_timer_creation_fails() {
        assert_eq!(Tap::Idle.release(false, 0, || unreachable!()), (Tap::Idle, true));
        assert_eq!(Tap::Idle.release(true, 0, || 0), (Tap::Idle, true));
    }

    #[test]
    fn double_tap_cancels_both_even_when_the_second_press_is_long() {
        let (first, open) = Tap::Idle.release(true, 100, || 7);
        assert!(!open);
        let second = first.press(399);
        assert!(!second.due(7, 400));
        assert_eq!(second.release(true, 800, || unreachable!()), (Tap::Idle, false));
    }

    #[test]
    fn only_the_current_timer_can_open_start_after_the_wait() {
        let (first, _) = Tap::Idle.release(true, 100, || 7);
        assert!(!first.due(7, 399));
        assert!(!first.due(8, 400));
        assert!(first.due(7, 400));
        assert_eq!(first.press(400), Tap::Idle);
        assert!(!Tap::Idle.due(7, 401));
    }

    #[test]
    fn tasklist_consumes_without_explorer_and_deduplicates_recent_start() {
        assert_eq!(tasklist_action(true, 1000, 0), TasklistAction::Pass);
        assert_eq!(tasklist_action(true, 1000, 950), TasklistAction::Pass);
        assert_eq!(tasklist_action(false, 1000, 0), TasklistAction::OpenAndSwallow);
        assert_eq!(tasklist_action(false, 1100, 1000), TasklistAction::Swallow);
        assert_eq!(tasklist_action(false, 1399, 1000), TasklistAction::Swallow);
        assert_eq!(tasklist_action(false, 1400, 1000), TasklistAction::OpenAndSwallow);
    }
}
