//! Waits for the interactive `Default` input desktop before creating `topbar`'s `Shell_TrayWnd`
//! or hiding Explorer's taskbar at sign-in (#5006).
//!
//! During Windows logon, Explorer creates its `Shell_TrayWnd` while the active input desktop is
//! still `Winlogon`. Taking over `Shell_TrayWnd` or mutating taskbar/work-area state before
//! Winlogon finishes switching to `Default` stalls Winlogon logon notifications for ~30 s.

use super::*;
use std::time::{Duration, Instant};

pub(super) const DEFAULT_DESKTOP_WAIT: Duration = Duration::from_secs(20);
const POLL_INTERVAL: Duration = Duration::from_millis(100);
const MAX_UNEXPECTED_ERRORS: u32 = 5;
const DESKTOP_READOBJECTS: u32 = 0x0001;
const WSF_VISIBLE: u32 = 0x0001;
const SM_SHUTTINGDOWN: i32 = 0x2000;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DesktopProbe {
    /// Active input desktop opened and is named `"Default"`.
    Default,
    /// Active input desktop opened under another name (e.g. `"Winlogon"`, `"Screen-saver"`).
    Other,
    /// `OpenInputDesktop` returned `ERROR_ACCESS_DENIED` (secure desktop: `Winlogon`, UAC, or lock screen).
    AccessDenied,
    /// Process window station is non-interactive (`WSF_VISIBLE == 0`, e.g. Session 0).
    NonInteractive,
    /// `OpenInputDesktop` or `GetUserObjectInformationW` failed with another Win32 error code.
    Error(u32),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum DesktopWaitOutcome {
    Ready,
    ShuttingDown,
    NonInteractive,
    FailedSoft,
    TimedOut,
}

impl DesktopWaitOutcome {
    /// Only session shutdown aborts startup; timeouts and non-interactive/error conditions fail soft.
    pub(super) fn should_continue(self) -> bool {
        self != Self::ShuttingDown
    }
}

pub(super) fn parse_desktop_name(buf: &[u16], bytes_needed: u32) -> String {
    let units = ((bytes_needed as usize) / size_of::<u16>()).min(buf.len());
    let slice = &buf[..units];
    let len = slice.iter().position(|&c| c == 0).unwrap_or(slice.len());
    String::from_utf16_lossy(&slice[..len])
}

pub(super) fn is_default_desktop_name(name: &str) -> bool {
    name.eq_ignore_ascii_case("Default")
}

/// Pure single-step decision for waiting on the `Default` input desktop.
pub(super) fn step_wait(
    shutting_down: bool,
    probe: DesktopProbe,
    elapsed: Duration,
    timeout: Duration,
    unexpected_errors: &mut u32,
) -> Option<DesktopWaitOutcome> {
    if shutting_down {
        return Some(DesktopWaitOutcome::ShuttingDown);
    }
    match probe {
        DesktopProbe::Default => Some(DesktopWaitOutcome::Ready),
        DesktopProbe::NonInteractive => Some(DesktopWaitOutcome::NonInteractive),
        DesktopProbe::Other | DesktopProbe::AccessDenied => {
            *unexpected_errors = 0;
            (elapsed >= timeout).then_some(DesktopWaitOutcome::TimedOut)
        }
        DesktopProbe::Error(_) => {
            *unexpected_errors = unexpected_errors.saturating_add(1);
            if *unexpected_errors >= MAX_UNEXPECTED_ERRORS {
                Some(DesktopWaitOutcome::FailedSoft)
            } else if elapsed >= timeout {
                Some(DesktopWaitOutcome::TimedOut)
            } else {
                None
            }
        }
    }
}

pub(super) fn wait_with(
    timeout: Duration,
    poll: Duration,
    mut elapsed: impl FnMut() -> Duration,
    mut shutting_down: impl FnMut() -> bool,
    mut probe: impl FnMut() -> DesktopProbe,
    mut sleep: impl FnMut(Duration),
) -> DesktopWaitOutcome {
    let mut unexpected_errors = 0u32;
    loop {
        if shutting_down() {
            return DesktopWaitOutcome::ShuttingDown;
        }
        if let Some(outcome) = step_wait(false, probe(), elapsed(), timeout, &mut unexpected_errors) {
            return outcome;
        }
        sleep(poll);
    }
}

unsafe fn is_non_interactive_winsta() -> bool {
    use windows_sys::Win32::System::StationsAndDesktops::{
        GetProcessWindowStation, GetUserObjectInformationW, UOI_FLAGS, USEROBJECTFLAGS,
    };
    let winsta = GetProcessWindowStation();
    if winsta.is_null() {
        return false;
    }
    let mut flags: USEROBJECTFLAGS = zeroed();
    let mut needed = 0u32;
    GetUserObjectInformationW(
        winsta as _,
        UOI_FLAGS,
        (&mut flags as *mut USEROBJECTFLAGS).cast(),
        size_of::<USEROBJECTFLAGS>() as u32,
        &mut needed,
    ) != 0
        && (flags.dwFlags & WSF_VISIBLE) == 0
}

unsafe fn probe_input_desktop() -> DesktopProbe {
    use windows_sys::Win32::Foundation::{ERROR_ACCESS_DENIED, GetLastError, SetLastError};
    use windows_sys::Win32::System::StationsAndDesktops::{
        CloseDesktop, GetUserObjectInformationW, OpenInputDesktop, UOI_NAME,
    };
    if is_non_interactive_winsta() {
        return DesktopProbe::NonInteractive;
    }
    SetLastError(0);
    let desk = OpenInputDesktop(0, 0, DESKTOP_READOBJECTS);
    if desk.is_null() {
        let err = GetLastError();
        return if err == ERROR_ACCESS_DENIED { DesktopProbe::AccessDenied } else { DesktopProbe::Error(err) };
    }
    let mut buf = [0u16; 128];
    let mut needed = 0u32;
    SetLastError(0);
    let ok = GetUserObjectInformationW(
        desk as _,
        UOI_NAME,
        buf.as_mut_ptr().cast(),
        (buf.len() * size_of::<u16>()) as u32,
        &mut needed,
    );
    let err = GetLastError();
    CloseDesktop(desk);
    if ok == 0 {
        return DesktopProbe::Error(err);
    }
    if is_default_desktop_name(&parse_desktop_name(&buf, needed)) {
        DesktopProbe::Default
    } else {
        DesktopProbe::Other
    }
}

unsafe fn session_shutting_down() -> bool {
    CLOSING.load(Relaxed) || GetSystemMetrics(SM_SHUTTINGDOWN) != 0
}

/// Polls until the `Default` input desktop is active, session shutdown starts, or `timeout` elapses.
/// Returns immediately with zero sleep when already on `"Default"` or in a non-interactive station.
pub(super) unsafe fn wait_for_default(timeout: Duration) -> DesktopWaitOutcome {
    let start = Instant::now();
    wait_with(
        timeout,
        POLL_INTERVAL,
        || start.elapsed(),
        || session_shutting_down(),
        || probe_input_desktop(),
        thread::sleep,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_name_parsing_handles_nul_case_and_bounds() {
        let def: Vec<u16> = "Default\0".encode_utf16().collect();
        assert_eq!(parse_desktop_name(&def, (def.len() * 2) as u32), "Default");
        assert!(is_default_desktop_name(&parse_desktop_name(&def, (def.len() * 2) as u32)));
        assert!(is_default_desktop_name("default"));
        assert!(is_default_desktop_name("DEFAULT"));
        assert!(!is_default_desktop_name("Winlogon"));
        assert!(!is_default_desktop_name("Screen-saver"));
        assert!(!is_default_desktop_name(""));
        // Oversized byte count clamps cleanly to buffer length; odd byte count truncates safely.
        let winlogon: Vec<u16> = "Winlogon".encode_utf16().collect();
        assert_eq!(parse_desktop_name(&winlogon, 999), "Winlogon");
        assert_eq!(parse_desktop_name(&def, 1), "");
        assert_eq!(parse_desktop_name(&def, 0), "");
    }

    #[test]
    fn already_default_returns_immediately_without_sleeping() {
        let mut sleeps = 0;
        let out = wait_with(
            Duration::from_secs(20),
            Duration::from_millis(100),
            || Duration::ZERO,
            || false,
            || DesktopProbe::Default,
            |_| sleeps += 1,
        );
        assert_eq!(out, DesktopWaitOutcome::Ready);
        assert!(out.should_continue());
        assert_eq!(sleeps, 0);
    }

    #[test]
    fn waits_through_winlogon_access_denied_and_other_until_default() {
        let probes = [
            DesktopProbe::AccessDenied,
            DesktopProbe::AccessDenied,
            DesktopProbe::Other,
            DesktopProbe::Default,
        ];
        let mut idx = 0usize;
        let elapsed = Cell::new(Duration::ZERO);
        let out = wait_with(
            Duration::from_secs(20),
            Duration::from_millis(100),
            || elapsed.get(),
            || false,
            || {
                let p = probes[idx.min(probes.len() - 1)];
                idx += 1;
                p
            },
            |d| elapsed.set(elapsed.get() + d),
        );
        assert_eq!(out, DesktopWaitOutcome::Ready);
        assert_eq!(elapsed.get(), Duration::from_millis(300));
    }

    #[test]
    fn locked_or_uac_desktop_fails_soft_at_bounded_timeout() {
        let elapsed = Cell::new(Duration::ZERO);
        let out = wait_with(
            Duration::from_millis(500),
            Duration::from_millis(100),
            || elapsed.get(),
            || false,
            || DesktopProbe::AccessDenied,
            |d| elapsed.set(elapsed.get() + d),
        );
        assert_eq!(out, DesktopWaitOutcome::TimedOut);
        assert!(out.should_continue());
        assert_eq!(elapsed.get(), Duration::from_millis(500));
    }

    #[test]
    fn session_shutdown_aborts_wait_cleanly() {
        let polls = Cell::new(0u32);
        let out = wait_with(
            Duration::from_secs(20),
            Duration::from_millis(100),
            || Duration::from_millis(u64::from(polls.get()) * 100),
            || polls.get() >= 2,
            || {
                polls.set(polls.get() + 1);
                DesktopProbe::AccessDenied
            },
            |_| {},
        );
        assert_eq!(out, DesktopWaitOutcome::ShuttingDown);
        assert!(!out.should_continue());
        assert_eq!(polls.get(), 2);
    }

    #[test]
    fn non_interactive_and_persistent_errors_fail_soft_without_full_timeout() {
        let mut sleeps = 0;
        let out = wait_with(
            Duration::from_secs(20),
            Duration::from_millis(100),
            || Duration::ZERO,
            || false,
            || DesktopProbe::NonInteractive,
            |_| sleeps += 1,
        );
        assert_eq!(out, DesktopWaitOutcome::NonInteractive);
        assert!(out.should_continue());
        assert_eq!(sleeps, 0);

        let mut err_polls = 0u32;
        let elapsed = Cell::new(Duration::ZERO);
        let out = wait_with(
            Duration::from_secs(20),
            Duration::from_millis(100),
            || elapsed.get(),
            || false,
            || {
                err_polls += 1;
                DesktopProbe::Error(6)
            },
            |d| elapsed.set(elapsed.get() + d),
        );
        assert_eq!(out, DesktopWaitOutcome::FailedSoft);
        assert!(out.should_continue());
        assert_eq!(err_polls, MAX_UNEXPECTED_ERRORS);
        assert!(elapsed.get() < Duration::from_secs(1));
    }

    #[test]
    fn transient_errors_reset_on_access_denied_and_recover_to_default() {
        let probes = [
            DesktopProbe::Error(6),
            DesktopProbe::Error(6),
            DesktopProbe::AccessDenied,
            DesktopProbe::Error(6),
            DesktopProbe::Error(6),
            DesktopProbe::Default,
        ];
        let mut idx = 0usize;
        let elapsed = Cell::new(Duration::ZERO);
        let out = wait_with(
            Duration::from_secs(20),
            Duration::from_millis(100),
            || elapsed.get(),
            || false,
            || {
                let p = probes[idx.min(probes.len() - 1)];
                idx += 1;
                p
            },
            |d| elapsed.set(elapsed.get() + d),
        );
        assert_eq!(out, DesktopWaitOutcome::Ready);
        assert_eq!(idx, probes.len());
    }
}
