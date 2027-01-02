//! Only lone Win releases can request Start. Keep the optional double tap wait on
//! the hook thread so a second press can cancel it even when the bar is busy.

use super::*;

const DOUBLE_TAP_MS: u32 = 300;
const TASKLIST_DEDUP_MS: u64 = 400;

static LAST_START_POST: AtomicU64 = AtomicU64::new(0);
static LAST_WIN_RELEASE: AtomicU64 = AtomicU64::new(0);
static PENDING_UNTIL: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TasklistAction {
    /// Explorer is running: leave `SC_TASKLIST` / `HSHELL_TASKMAN` to Explorer.
    Pass,
    /// Explorer is absent and opening Start should be suppressed (fullscreen, remote desktop, pending double-tap,
    /// or recent lone-Win/`WIN_START` trigger): consume without toggling Start or invoking `DefWindowProcW`.
    Swallow,
    /// Explorer is absent and Start was not just triggered: consume and toggle WinRust Start.
    OpenAndSwallow,
}

/// Whether `HSHELL_TASKMAN` / `WM_SYSCOMMAND(SC_TASKLIST)` should suppress opening WinRust Start (while still
/// swallowing the shell message when Explorer is absent so `DefWindowProcW` cannot launch native Start / `explorer.exe`).
pub(crate) fn tasklist_suppressed(
    fullscreen: bool,
    remote_fg: bool,
    now: u64,
    pending_until_ms: u64,
    last_release_ms: u64,
) -> bool {
    fullscreen
        || remote_fg
        || (pending_until_ms != 0 && now < pending_until_ms)
        || (last_release_ms != 0 && now.saturating_sub(last_release_ms) < TASKLIST_DEDUP_MS)
}

/// Decides how `WM_SYSCOMMAND(SC_TASKLIST)` and `HSHELL_TASKMAN` are handled on the bar / `Shell_TrayWnd` host (#5205).
pub(crate) fn tasklist_action(explorer_up: bool, suppress_open: bool, now: u64, last_start_ms: u64) -> TasklistAction {
    if explorer_up {
        return TasklistAction::Pass;
    }
    if suppress_open || (last_start_ms != 0 && now.saturating_sub(last_start_ms) < TASKLIST_DEDUP_MS) {
        TasklistAction::Swallow
    } else {
        TasklistAction::OpenAndSwallow
    }
}

/// Posts `WIN_START` to the bar and stamps `LAST_START_POST` so a simultaneous `HSHELL_TASKMAN` / `SC_TASKLIST`
/// cannot double-toggle Start (#5205).
pub(crate) unsafe fn post_start() {
    LAST_START_POST.store(now_ms(), Relaxed);
    let bar = BAR.load(Relaxed) as HWND;
    if !bar.is_null() {
        PostMessageW(bar, WIN_START, 0, 0);
    }
}

pub(crate) unsafe fn note_start_handled() {
    LAST_START_POST.store(now_ms(), Relaxed);
}

pub(super) unsafe fn note_release_passed() {
    LAST_WIN_RELEASE.store(now_ms(), Relaxed);
}

pub(crate) unsafe fn on_tasklist(explorer_up: bool) -> TasklistAction {
    let now = now_ms();
    let suppress_open = tasklist_suppressed(
        FULLSCREEN.load(Relaxed),
        REMOTE_FG.load(Relaxed),
        now,
        PENDING_UNTIL.load(Relaxed),
        LAST_WIN_RELEASE.load(Relaxed),
    );
    tasklist_action(explorer_up, suppress_open, now, LAST_START_POST.load(Relaxed))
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
    post_start();
}

pub(super) unsafe fn cancel_pending() {
    if let Tap::Pending { timer, .. } = TAP.get() {
        KillTimer(null_mut(), timer);
        TAP.set(Tap::Idle);
    }
    PENDING_UNTIL.store(0, Relaxed);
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
    let now = now_ms();
    LAST_WIN_RELEASE.store(now, Relaxed);
    let enabled = opt(Opt::IgnoreDoubleWin) != 0;
    let (next, start) = TAP.get().release(enabled, now, || SetTimer(null_mut(), 0, DOUBLE_TAP_MS, None));
    TAP.set(next);
    PENDING_UNTIL.store(match next { Tap::Pending { until, .. } => until, _ => 0 }, Relaxed);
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
    fn tasklist_consumes_without_explorer_and_respects_fullscreen_remote_pending_and_dedup() {
        assert_eq!(tasklist_action(true, false, 1000, 0), TasklistAction::Pass);
        assert_eq!(tasklist_action(true, true, 1000, 950), TasklistAction::Pass);
        assert_eq!(tasklist_action(false, false, 1000, 0), TasklistAction::OpenAndSwallow);
        assert_eq!(tasklist_action(false, false, 1100, 1000), TasklistAction::Swallow);
        assert_eq!(tasklist_action(false, false, 1399, 1000), TasklistAction::Swallow);
        assert_eq!(tasklist_action(false, false, 1400, 1000), TasklistAction::OpenAndSwallow);
        // Fullscreen, remote desktop, pending IgnoreDoubleWin, or recent lone-Win release swallow without opening.
        assert_eq!(tasklist_action(false, true, 2000, 0), TasklistAction::Swallow);
        assert!(tasklist_suppressed(true, false, 2000, 0, 0));
        assert!(tasklist_suppressed(false, true, 2000, 0, 0));
        assert!(tasklist_suppressed(false, false, 1200, 1300, 0));
        assert!(!tasklist_suppressed(false, false, 1300, 1300, 0));
        assert!(tasklist_suppressed(false, false, 1399, 0, 1000));
        assert!(!tasklist_suppressed(false, false, 1400, 0, 1000));
    }
}
