//! Presentation of shell attention requests, independent of app-provided badges.
use super::*;

/// Per-window attention flags of `wins` (`pids` parallel) for the preview cards. `all_pids` are the process ids of
/// every window the bar lists on all its buttons and monitors; `flash` is the shell's attention list as
/// (window, pid, hidden). A window listed in `flash` is marked. A hidden flashing window marks the only visible
/// window of its process: WeChat flashes a hidden window (#129, #632). When that process has several visible
/// windows, or the flashing window is visible on another button/monitor, none of them is marked.
pub(crate) fn window_flags(wins: &[HWND], pids: &[u32], all_pids: &[u32], flash: &[(HWND, u32, bool)]) -> Vec<bool> {
    wins.iter().enumerate().map(|(i, &w)| {
        if flash.iter().any(|&(f, _, _)| f == w) {
            return true;
        }
        let pid = pids.get(i).copied().unwrap_or(0);
        pid != 0 && flash.iter().any(|&(_, fp, hidden)| hidden && fp == pid) && all_pids.iter().filter(|&&p| p == pid).count() == 1
    }).collect()
}

/// Per-window attention flags of `wins` for the preview cards, read from FLASH and all buttons' windows.
pub(crate) fn flashing_windows(wins: &[HWND]) -> Vec<bool> {
    if wins.is_empty() { return Vec::new(); }
    let all = BTNS.with_borrow(|b| b.iter().flat_map(|b| b.wins.iter().copied()).collect::<Vec<_>>());
    let all_pids: Vec<u32> = all.iter().map(|&w| unsafe { pid_of(w) }).collect();
    let pids: Vec<u32> = wins.iter().map(|&w| unsafe { pid_of(w) }).collect();
    FLASH.with_borrow(|f| {
        let flash: Vec<(HWND, u32, bool)> = f.iter().map(|&w| (w, unsafe { pid_of(w) }, unsafe { IsWindowVisible(w) } == 0)).collect();
        window_flags(wins, &pids, &all_pids, &flash)
    })
}

/// `flash` after `w` (pid `pid`) is activated: its own entry and the hidden flashing windows of its process are
/// cleared (#632), every other process keeps its request. A visible flashing window of the same process keeps
/// its request too: a popup taking the foreground does not answer the main window's alert (#4962).
pub(super) fn remaining_flash(flash: &mut Vec<HWND>, w: HWND, pid: u32, pid_of: impl Fn(HWND) -> u32, hidden: impl Fn(HWND) -> bool) {
    flash.retain(|&x| x != w && !(pid != 0 && pid_of(x) == pid && hidden(x)));
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[repr(u32)]
pub(super) enum Mode {
    Steady = 0,
    Blink = 1,
    Off = 2,
}

impl Mode {
    pub(super) fn from_opt(value: u32) -> Self {
        match value {
            1 => Self::Blink,
            2 => Self::Off,
            _ => Self::Steady,
        }
    }

    pub(super) fn lit(self, phase: bool) -> bool {
        match self {
            Self::Steady => true,
            Self::Blink => phase,
            Self::Off => false,
        }
    }

    pub(super) fn needs_timer(self, pending: bool) -> bool {
        pending && self == Self::Blink
    }
}

pub(crate) const ATTENTION_CHANGED: u32 = WM_APP + 38;

pub(crate) fn attention_mode() -> Mode {
    if quiet::on() { Mode::Off } else { Mode::from_opt(opt(Opt::Attention)) }
}

pub(crate) fn flash_phase() -> bool { attention_mode().lit(FLASH_ON.get()) }

/// Keep the bar up through both phases of a blink, only where the flashing button is shown.
pub(crate) fn attention_on_bar(mon: isize) -> bool {
    FLASH.with_borrow(|f| !f.is_empty()) && attention_mode() != Mode::Off
        && BTNS.with_borrow(|buttons| buttons.iter().any(|b| b.mon == mon && !b.wins.is_empty() && flashing_in(&b.wins)))
}

pub(crate) fn blink_pending() -> bool {
    attention_mode().needs_timer(FLASH.with_borrow(|f| !f.is_empty()))
}

pub(crate) unsafe fn redraw_attention(hwnd: HWND) {
    InvalidateRect(hwnd, null(), 0);
    second::invalidate();
    let fly = TRAYFLY.get();
    if !fly.is_null() { InvalidateRect(fly, null(), 0); }
    let pv = thumbs::PVWND.get();
    if !pv.is_null() && IsWindowVisible(pv) != 0 { InvalidateRect(pv, null(), 0); }
}

pub(crate) unsafe fn sync_attention(hwnd: HWND) {
    FLASH_ON.set(true);
    let blink = blink_pending();
    let classic = crate::paint::win10::enabled();
    let next = crate::paint::win10::sync_pulses(now_ms(), classic && blink);
    if let Some(ms) = if classic { next } else { blink.then_some(500) } {
        SetTimer(hwnd, FLASH_TIMER, ms, None);
    } else {
        KillTimer(hwnd, FLASH_TIMER);
    }
    redraw_attention(hwnd);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn steady_and_off_ignore_the_timer_phase() {
        for phase in [false, true] {
            assert!(Mode::from_opt(0).lit(phase));
            assert!(!Mode::from_opt(2).lit(phase));
            assert_eq!(Mode::from_opt(1).lit(phase), phase);
        }
        assert_eq!(Mode::from_opt(u32::MAX), Mode::Steady);
    }

    #[test]
    fn timer_only_runs_for_pending_blink_requests() {
        for mode in [Mode::Steady, Mode::Blink, Mode::Off] {
            assert!(!mode.needs_timer(false));
            assert_eq!(mode.needs_timer(true), mode == Mode::Blink);
        }
    }

    #[test]
    fn a_flashing_window_marks_only_the_window_it_identifies() {
        // two WeChat accounts: separate processes, each flashing a hidden window (99, 98)
        let wins = [10 as HWND, 20 as HWND];
        let pids = [1u32, 2];
        for (flash, want) in [
            (vec![(99 as HWND, 1, true)], vec![true, false]),
            (vec![(98 as HWND, 2, true)], vec![false, true]),
            (vec![(99 as HWND, 1, true), (98 as HWND, 2, true)], vec![true, true]),
        ] {
            assert_eq!(window_flags(&wins, &pids, &pids, &flash), want);
        }
        // a visible window listed directly is marked even next to a sibling of its own process
        assert_eq!(window_flags(&wins, &[1, 1], &[1, 1], &[(20 as HWND, 1, false)]), vec![false, true]);
        // a hidden window of a process with two visible windows cannot pick one: none marked
        assert_eq!(window_flags(&wins, &[1, 1], &[1, 1], &[(99 as HWND, 1, true)]), vec![false, false]);
        // the same pid also has a visible window on another button or monitor: still not identifiable
        assert_eq!(window_flags(&[10 as HWND], &[1], &[1, 1], &[(99 as HWND, 1, true)]), vec![false]);
        // a visible flashing window on another button is not a hidden one either
        assert_eq!(window_flags(&[10 as HWND], &[1], &[1], &[(30 as HWND, 1, false)]), vec![false]);
        // a dead flashing window (pid 0) marks nothing
        assert_eq!(window_flags(&wins, &pids, &pids, &[(99 as HWND, 0, true)]), vec![false, false]);
        assert!(window_flags(&[], &[], &[], &[(99 as HWND, 1, true)]).is_empty());
    }

    #[test]
    fn activating_one_window_keeps_another_processes_request() {
        // 11 is the hidden flashing window of process 1 (#632), 12 its visible main window (#4962)
        let pids = [(10 as HWND, 1u32), (11 as HWND, 1), (12 as HWND, 1), (20 as HWND, 2)];
        let mut flash: Vec<HWND> = pids.iter().map(|&(w, _)| w).collect();
        remaining_flash(
            &mut flash,
            10 as HWND,
            1,
            |w| pids.iter().find(|&&(x, _)| x == w).map_or(0, |&(_, p)| p),
            |w| w == 11 as HWND,
        );
        assert_eq!(flash, vec![12 as HWND, 20 as HWND]);
    }
}
