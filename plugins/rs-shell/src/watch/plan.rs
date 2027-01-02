//! Pure supervision wait-time planning and state transitions (no Win32 calls).

/// Cap steady-state waits at 60 s: since Win8, `WaitForMultipleObjects` timeouts do not advance while the PC is
/// suspended, so an unbounded timeout would miss Night Light boundaries or DST jumps for hours.
pub(crate) const MAX_WAIT_MS: u32 = 60_000;
/// Fast tick for shell grace/recovery and pre-handoff startup.
pub(crate) const FAST_POLL_MS: u32 = 1_000;
/// Bounded fallback when an elevated target (e.g. `topbar.exe` under `HighestAvailable`) refuses `OpenProcess(SYNCHRONIZE)`
/// due to UIPI/IL, or while monitoring for stray `explorer.exe` processes.
pub(crate) const STEADY_FALLBACK_MS: u32 = 3_000;
/// Fallback check interval for `ShellAppRuntime.exe` when no handle is held.
pub(crate) const RUNTIME_FALLBACK_MS: u32 = 30_000;
/// Minimum sleep duration to guarantee we never busy-loop on edge inputs or `WAIT_FAILED`.
const MIN_SLEEP_MS: u32 = 100;

const WAIT_TIMEOUT_RAW: u32 = 0x0000_0102;
const WAIT_FAILED_RAW: u32 = 0xFFFF_FFFF;

/// How a supervised target is currently observed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TargetState {
    /// We hold a valid `SYNCHRONIZE` process handle (instant 0 ms wake on exit).
    Handle,
    /// Process is running, but `OpenProcess(SYNCHRONIZE)` failed (e.g. `ACCESS_DENIED` on elevated `topbar.exe`).
    Fallback,
    /// Target window/process is not currently present.
    Missing,
}

/// Decoded result of `WaitForMultipleObjects`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WaitOutcome {
    Signaled(usize),
    Timeout,
    Failed,
}

/// Translates the raw Win32 `WaitForMultipleObjects` return code for `count` handles.
pub(crate) fn decode_wait(raw: u32, count: usize) -> WaitOutcome {
    if raw == WAIT_TIMEOUT_RAW {
        WaitOutcome::Timeout
    } else if raw == WAIT_FAILED_RAW || count == 0 {
        WaitOutcome::Failed
    } else if (raw as usize) < count {
        WaitOutcome::Signaled(raw as usize)
    } else {
        // WAIT_ABANDONED_0 or unexpected value: treat as failure so the caller backs off cleanly.
        WaitOutcome::Failed
    }
}

/// Bounded sleep duration after `WAIT_FAILED` so a broken wait never turns into a hot spin loop.
pub(crate) fn failed_wait_sleep_ms(requested_ms: u32) -> u32 {
    requested_ms.clamp(MIN_SLEEP_MS, STEADY_FALLBACK_MS)
}

/// Inputs for `shell.rs::supervise()`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ShellWaitInput {
    pub(crate) bar: TargetState,
    pub(crate) runtime: Option<TargetState>,
    pub(crate) explorer_lent: bool,
    pub(crate) rt_retry_ms: Option<u32>,
    pub(crate) misses: u32,
}

/// Next wait duration in milliseconds for `shell.rs::supervise()`.
pub(crate) fn shell_wait_ms(inp: ShellWaitInput) -> u32 {
    if inp.bar != TargetState::Handle || inp.misses > 0 {
        return FAST_POLL_MS;
    }
    let mut ms = MAX_WAIT_MS;
    if matches!(inp.runtime, Some(TargetState::Missing | TargetState::Fallback)) {
        ms = ms.min(RUNTIME_FALLBACK_MS);
    }
    if inp.explorer_lent {
        ms = ms.min(STEADY_FALLBACK_MS);
    }
    if let Some(retry) = inp.rt_retry_ms {
        ms = ms.min(retry.max(MIN_SLEEP_MS));
    }
    ms.clamp(MIN_SLEEP_MS, MAX_WAIT_MS)
}

/// Inputs for steady-state `overlay.rs::overlay_watch()`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct OverlayWaitInput {
    pub(crate) bar: Option<TargetState>,
    pub(crate) desktop: Option<TargetState>,
    pub(crate) runtime: Option<TargetState>,
    pub(crate) stray_explorer_watch: bool,
    pub(crate) explorer_lent: bool,
    pub(crate) native_retry_ms: Option<u32>,
    pub(crate) desk_rest_ms: Option<u32>,
    pub(crate) rt_retry_ms: Option<u32>,
    pub(crate) night_light_ms: Option<u32>,
    pub(crate) bar_misses: u32,
    pub(crate) desk_misses: u32,
}

/// Next wait duration in milliseconds for steady-state `overlay.rs::overlay_watch()`.
pub(crate) fn overlay_wait_ms(inp: &OverlayWaitInput) -> u32 {
    let mut ms = MAX_WAIT_MS;
    if matches!(inp.bar, Some(TargetState::Missing | TargetState::Fallback)) || inp.bar_misses > 0 {
        ms = ms.min(STEADY_FALLBACK_MS);
    }
    if matches!(inp.desktop, Some(TargetState::Missing | TargetState::Fallback)) || inp.desk_misses > 0 {
        ms = ms.min(STEADY_FALLBACK_MS);
    }
    if matches!(inp.runtime, Some(TargetState::Missing | TargetState::Fallback)) {
        ms = ms.min(RUNTIME_FALLBACK_MS);
    }
    if inp.stray_explorer_watch || inp.explorer_lent {
        ms = ms.min(STEADY_FALLBACK_MS);
    }
    for deadline in [inp.native_retry_ms, inp.desk_rest_ms, inp.rt_retry_ms, inp.night_light_ms].into_iter().flatten() {
        ms = ms.min(deadline.max(MIN_SLEEP_MS));
    }
    ms.clamp(MIN_SLEEP_MS, MAX_WAIT_MS)
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BarAction {
    Ok,
    Wait,
    Respawn,
    RestoreAndExit,
}

/// One supervision step for `topbar`. Keeps the miss-counter grace period on polling ticks, while allowing
/// immediate recovery (skipping the miss counter) when a watched process handle signals exit.
pub(crate) fn step_bar(
    up: bool,
    handle_exited: bool,
    misses: &mut u32,
    threshold: u32,
    allow_restart: impl FnOnce() -> bool,
) -> BarAction {
    if up {
        *misses = 0;
        return BarAction::Ok;
    }
    if !handle_exited {
        *misses += 1;
        if *misses < threshold {
            return BarAction::Wait;
        }
    }
    *misses = 0;
    if allow_restart() { BarAction::Respawn } else { BarAction::RestoreAndExit }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum DesktopAction {
    Ok,
    Wait,
    Respawn,
    Pause,
}

/// One supervision step for `rust-explorer --desktop`. Never respawns when `lent` (`explorer_lent()` or Explorer
/// temporarily borrowed by Settings) is true, and respects the 5-minute `PAUSE` cooldown.
pub(crate) fn step_desktop(
    want: bool,
    up: bool,
    lent: bool,
    handle_exited: bool,
    resting: bool,
    dmiss: &mut u32,
    allow_restart: impl FnOnce() -> bool,
) -> DesktopAction {
    if !want || up || lent {
        *dmiss = 0;
        return DesktopAction::Ok;
    }
    if resting {
        *dmiss = 0;
        return DesktopAction::Wait;
    }
    if !handle_exited {
        *dmiss += 1;
        if *dmiss < 2 {
            return DesktopAction::Wait;
        }
    }
    *dmiss = 0;
    if allow_restart() { DesktopAction::Respawn } else { DesktopAction::Pause }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn decode_wait_handles_signaled_timeout_empty_and_failed() {
        assert_eq!(decode_wait(0, 1), WaitOutcome::Signaled(0));
        assert_eq!(decode_wait(2, 3), WaitOutcome::Signaled(2));
        assert_eq!(decode_wait(WAIT_TIMEOUT_RAW, 2), WaitOutcome::Timeout);
        assert_eq!(decode_wait(WAIT_FAILED_RAW, 2), WaitOutcome::Failed);
        assert_eq!(decode_wait(0, 0), WaitOutcome::Failed, "empty handle set must never succeed");
        assert_eq!(decode_wait(0x80, 2), WaitOutcome::Failed, "abandoned/out-of-range maps to Failed");
    }

    #[test]
    fn failed_wait_sleep_is_always_bounded_and_nonzero() {
        assert_eq!(failed_wait_sleep_ms(0), MIN_SLEEP_MS);
        assert_eq!(failed_wait_sleep_ms(50), MIN_SLEEP_MS);
        assert_eq!(failed_wait_sleep_ms(1_000), 1_000);
        assert_eq!(failed_wait_sleep_ms(u32::MAX), STEADY_FALLBACK_MS);
    }

    #[test]
    fn shell_wait_uses_cap_with_handle_and_fast_poll_on_fallback_or_missing() {
        let base = ShellWaitInput {
            bar: TargetState::Handle,
            runtime: None,
            explorer_lent: false,
            rt_retry_ms: None,
            misses: 0,
        };
        assert_eq!(shell_wait_ms(base), MAX_WAIT_MS);
        assert_eq!(shell_wait_ms(ShellWaitInput { runtime: Some(TargetState::Handle), ..base }), MAX_WAIT_MS);
        assert_eq!(shell_wait_ms(ShellWaitInput { runtime: Some(TargetState::Missing), ..base }), RUNTIME_FALLBACK_MS);
        assert_eq!(shell_wait_ms(ShellWaitInput { runtime: Some(TargetState::Fallback), ..base }), RUNTIME_FALLBACK_MS);
        assert_eq!(shell_wait_ms(ShellWaitInput { explorer_lent: true, ..base }), STEADY_FALLBACK_MS);
        assert_eq!(shell_wait_ms(ShellWaitInput { rt_retry_ms: Some(4_500), ..base }), 4_500);
        assert_eq!(shell_wait_ms(ShellWaitInput { rt_retry_ms: Some(0), ..base }), MIN_SLEEP_MS);
        assert_eq!(shell_wait_ms(ShellWaitInput { bar: TargetState::Fallback, ..base }), FAST_POLL_MS);
        assert_eq!(shell_wait_ms(ShellWaitInput { bar: TargetState::Missing, ..base }), FAST_POLL_MS);
        assert_eq!(shell_wait_ms(ShellWaitInput { misses: 2, ..base }), FAST_POLL_MS);
    }

    #[test]
    fn overlay_wait_caps_at_60s_and_honors_earliest_deadline() {
        let base = OverlayWaitInput {
            bar: Some(TargetState::Handle),
            desktop: Some(TargetState::Handle),
            runtime: None,
            stray_explorer_watch: false,
            explorer_lent: false,
            native_retry_ms: None,
            desk_rest_ms: None,
            rt_retry_ms: None,
            night_light_ms: Some(3_600_000), // 1 hour away: must be capped at 60 s for suspend/DST safety
            bar_misses: 0,
            desk_misses: 0,
        };
        assert_eq!(overlay_wait_ms(&base), MAX_WAIT_MS);
        assert_eq!(overlay_wait_ms(&OverlayWaitInput { bar: None, ..base }), MAX_WAIT_MS);
        // While Settings holds the lent mutex, cap wait at 3 s so releasing it is noticed promptly.
        assert_eq!(overlay_wait_ms(&OverlayWaitInput { explorer_lent: true, ..base }), STEADY_FALLBACK_MS);

        // Elevated topbar (ACCESS_DENIED) falls back to 3 s bounded polling.
        assert_eq!(overlay_wait_ms(&OverlayWaitInput { bar: Some(TargetState::Fallback), ..base }), STEADY_FALLBACK_MS);

        // Night Light boundary in 12 s wakes in 12 s when all handles are held.
        assert_eq!(overlay_wait_ms(&OverlayWaitInput { night_light_ms: Some(12_000), ..base }), 12_000);

        // Zero deadline is clamped to MIN_SLEEP_MS to prevent a busy-loop.
        assert_eq!(overlay_wait_ms(&OverlayWaitInput { night_light_ms: Some(0), ..base }), MIN_SLEEP_MS);

        // Missing runtime falls back to 30 s, urgent runtime retry wakes at its cooldown, stray explorer watch caps at 3 s.
        assert_eq!(overlay_wait_ms(&OverlayWaitInput { runtime: Some(TargetState::Missing), ..base }), RUNTIME_FALLBACK_MS);
        assert_eq!(overlay_wait_ms(&OverlayWaitInput { rt_retry_ms: Some(4_000), ..base }), 4_000);
        assert_eq!(overlay_wait_ms(&OverlayWaitInput { rt_retry_ms: Some(0), ..base }), MIN_SLEEP_MS);
        assert_eq!(overlay_wait_ms(&OverlayWaitInput { stray_explorer_watch: true, ..base }), STEADY_FALLBACK_MS);
    }

    #[test]
    fn step_bar_preserves_grace_period_and_instant_handle_exit() {
        let mut misses = 0;
        // Fallback/missing path requires `threshold` misses before respawning.
        assert_eq!(step_bar(false, false, &mut misses, 2, || true), BarAction::Wait);
        assert_eq!(misses, 1);
        assert_eq!(step_bar(false, false, &mut misses, 2, || true), BarAction::Respawn);
        assert_eq!(misses, 0);

        // Instant wake when process handle actually exited: skips grace count, still honors Restarts.
        assert_eq!(step_bar(false, true, &mut misses, 6, || true), BarAction::Respawn);
        assert_eq!(step_bar(false, true, &mut misses, 6, || false), BarAction::RestoreAndExit);

        // Bar back up resets misses.
        misses = 4;
        assert_eq!(step_bar(true, false, &mut misses, 6, || panic!("must not check restarts when up")), BarAction::Ok);
        assert_eq!(misses, 0);
    }

    #[test]
    fn step_desktop_respects_explorer_lent_and_pause_cooldown() {
        let mut dmiss = 0;
        // Never respawns when explorer_lent() is true, even if handle exited.
        assert_eq!(step_desktop(true, false, true, true, false, &mut dmiss, || panic!("lent")), DesktopAction::Ok);
        assert_eq!(dmiss, 0);

        // Never respawns while in 5-minute pause.
        assert_eq!(step_desktop(true, false, false, true, true, &mut dmiss, || panic!("resting")), DesktopAction::Wait);

        // Instant exit triggers respawn or pause according to Restarts.
        assert_eq!(step_desktop(true, false, false, true, false, &mut dmiss, || true), DesktopAction::Respawn);
        assert_eq!(step_desktop(true, false, false, true, false, &mut dmiss, || false), DesktopAction::Pause);

        // Without handle exit, requires 2 misses before respawning.
        assert_eq!(step_desktop(true, false, false, false, false, &mut dmiss, || true), DesktopAction::Wait);
        assert_eq!(step_desktop(true, false, false, false, false, &mut dmiss, || true), DesktopAction::Respawn);
    }
}
