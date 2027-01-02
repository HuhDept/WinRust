//! Immersive Shell runtime (`ShellAppRuntime.exe`) lifecycle and `ShellDesktopSwitchEvent` signaling.
//!
//! Modern Windows CJK IME candidate windows (`TextInputHost.exe` on Win10 2004+ / Win11, or
//! `WindowsInternal.ComposableShell.Experiences.TextInput.InputApp` on Win10 1809–1909) are bound by
//! `InputApp.dll!HostProcessWatchdog` to `GetShellWindow()` and require `twinui.pcshell.dll`'s
//! `TouchKeyboardExperienceManager` plus a signaled `ShellDesktopSwitchEvent`. When `explorer.exe` is
//! replaced, `ShellAppRuntime.exe` hosts those services on Windows builds that ship it.

use crate::autostart::same_session;
use crate::shell::{log, wide};
use crate::watch::OwnedHandle;
use std::{path::PathBuf, ptr, sync::{Once, OnceLock}, thread, time::{Duration, Instant}};
use windows_sys::Win32::{Foundation::HANDLE, System::Threading::{CreateEventW, EVENT_MODIFY_STATE, OpenEventW, SetEvent}};

/// Executable name of Windows' standalone Immersive Shell runtime in System32.
pub(crate) const RUNTIME_EXE: &str = "ShellAppRuntime.exe";
/// Session event checked by `InputAppPreloader` (`twinui.pcshell.dll`) before preloading `TextInputHost.exe` (never prefixed).
pub(crate) const DESKTOP_SWITCH_EVENT: &str = "ShellDesktopSwitchEvent";

/// Bounded wait for `explorer.exe` to release `GetShellWindow()` after termination so `ShellAppRuntime.exe`
/// does not lose `SetShellWindow()` and abort inside `ImmersiveShellController::Start()`.
pub(crate) const EXPLORER_CLEAR_TIMEOUT: Duration = Duration::from_secs(3);
pub(crate) const EXPLORER_CLEAR_POLL: Duration = Duration::from_millis(50);

/// Minimum spacing between spawn/retry attempts so a crashing `ShellAppRuntime.exe` never spin-loops.
pub(crate) const RUNTIME_RETRY_COOLDOWN: Duration = Duration::from_secs(5);
/// Steady-state fallback check interval when no `SYNCHRONIZE` handle is held.
pub(crate) const RUNTIME_POLL_COOLDOWN: Duration = Duration::from_secs(30);

/// Modern Windows text-input host responsible for rendering CJK IME candidate bars.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TextInputHostKind {
    /// Windows 10 1809–1909 (builds `< 19041`).
    ComposableInputApp,
    /// Windows 10 2004–22H2 and Windows 11 (builds `>= 19041`).
    TextInputHost,
}

impl TextInputHostKind {
    pub(crate) const fn label(self) -> &'static str {
        match self {
            Self::ComposableInputApp => "WindowsInternal.ComposableShell.Experiences.TextInput.InputApp",
            Self::TextInputHost => "TextInputHost.exe",
        }
    }
}

/// Standalone Immersive Shell host support on this Windows installation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RuntimeHostSupport {
    ShellAppRuntime,
    ExplorerOnly(TextInputHostKind),
}

pub(crate) const fn text_input_host_for_build(build: u32) -> TextInputHostKind {
    if build >= 19041 { TextInputHostKind::TextInputHost } else { TextInputHostKind::ComposableInputApp }
}

pub(crate) const fn classify_runtime_support(build: u32, runtime_exe_exists: bool) -> RuntimeHostSupport {
    if runtime_exe_exists { RuntimeHostSupport::ShellAppRuntime } else { RuntimeHostSupport::ExplorerOnly(text_input_host_for_build(build)) }
}

/// Builds the `ShellAppRuntime.exe` path under `system32` (never trusting `%SystemRoot%`).
pub(crate) fn runtime_exe_path(system32: &str) -> PathBuf { PathBuf::from(system32).join(RUNTIME_EXE) }
pub(crate) fn runtime_path() -> PathBuf { runtime_exe_path(&winrust_common::launch::system32_dir()) }

/// True when `ShellAppRuntime.exe` exists in System32 on this Windows installation (cached once per process).
pub(crate) fn runtime_available() -> bool {
    static AVAILABLE: OnceLock<bool> = OnceLock::new();
    *AVAILABLE.get_or_init(|| runtime_path().is_file())
}

/// Outcome of one attempt to ensure `ShellAppRuntime.exe` is running.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RuntimeStart {
    Started,
    AlreadyRunning,
    DeferredExplorerActive,
    ShuttingDown,
    Unavailable,
    SpawnFailed,
}

pub(crate) const fn is_shutting_down(metric: i32) -> bool { metric != 0 }

fn system_shutting_down() -> bool {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SM_SHUTTINGDOWN};
    is_shutting_down(unsafe { GetSystemMetrics(SM_SHUTTINGDOWN) })
}

/// Pure guard ordering for starting `ShellAppRuntime.exe`.
/// Short-circuits on missing binary and OS shutdown, and checks `explorer_active` before touching `RunStuffHasBeenRun` (#5411, #5517).
pub(crate) fn ensure_app_runtime_with(
    runtime_exists: bool,
    shutting_down: impl FnOnce() -> bool,
    explorer_active: impl FnOnce() -> bool,
    runtime_running: impl FnOnce() -> bool,
    suppress_run: impl FnOnce(),
    spawn: impl FnOnce() -> bool,
) -> RuntimeStart {
    if !runtime_exists { return RuntimeStart::Unavailable; }
    if shutting_down() { return RuntimeStart::ShuttingDown; }
    if explorer_active() { return RuntimeStart::DeferredExplorerActive; }
    if runtime_running() { return RuntimeStart::AlreadyRunning; }
    suppress_run();
    if spawn() { RuntimeStart::Started } else { RuntimeStart::SpawnFailed }
}

/// Starts `ShellAppRuntime.exe` with the desktop user's normal token when Explorer is no longer the shell (#242, #1120).
pub(crate) fn start_app_runtime() -> RuntimeStart {
    let runtime = runtime_path();
    let result = ensure_app_runtime_with(
        runtime_available(),
        system_shutting_down,
        winrust_common::settings::explorer_shell,
        || winrust_common::proc::pids(RUNTIME_EXE).into_iter().any(same_session),
        winrust_common::settings::suppress_runtime_run,
        || winrust_common::launch::executable_args(&runtime, &[]),
    );
    match result {
        RuntimeStart::Started => log("ShellAppRuntime spawn (user token) -> true"),
        RuntimeStart::SpawnFailed => log("ShellAppRuntime spawn (user token) -> false"),
        RuntimeStart::Unavailable => {
            static LOGGED: Once = Once::new();
            LOGGED.call_once(|| {
                let build = winrust_common::version::windows_build();
                let host = match classify_runtime_support(build, false) {
                    RuntimeHostSupport::ExplorerOnly(kind) => kind.label(),
                    RuntimeHostSupport::ShellAppRuntime => RUNTIME_EXE,
                };
                log(&format!("ShellAppRuntime unavailable at {} (build {build}): modern IME candidate host ({host}) requires Explorer or legacy IME mode", runtime.display()));
            });
        }
        RuntimeStart::AlreadyRunning | RuntimeStart::DeferredExplorerActive | RuntimeStart::ShuttingDown => {}
    }
    result
}

/// Polls `still_active` up to `max_polls` times until it returns `false`.
pub(crate) fn wait_until_cleared_with(mut still_active: impl FnMut() -> bool, max_polls: usize, mut sleep_step: impl FnMut()) -> bool {
    if !still_active() { return true; }
    for _ in 0..max_polls {
        sleep_step();
        if !still_active() { return true; }
    }
    false
}

/// Waits briefly after `kill_shell_explorer()` for Explorer's `GetShellWindow()` to clear.
pub(crate) fn wait_for_explorer_shell_clear() -> bool {
    let max_polls = (EXPLORER_CLEAR_TIMEOUT.as_millis() / EXPLORER_CLEAR_POLL.as_millis()) as usize;
    wait_until_cleared_with(winrust_common::settings::explorer_shell, max_polls, || thread::sleep(EXPLORER_CLEAR_POLL))
}

struct SyncHandle(OwnedHandle);
// SAFETY: Win32 kernel event handles are process-global and thread-safe to signal with `SetEvent`.
unsafe impl Send for SyncHandle {}
unsafe impl Sync for SyncHandle {}

/// Opens an existing event with `EVENT_MODIFY_STATE` first (so a restricted Winlogon DACL still succeeds),
/// falls back to creating a manual-reset signaled event when missing, signals it, and retains the handle so
/// the kernel object stays alive after `ShellAppRuntime.exe` closes its local handle.
fn ensure_named_event_with(
    name: &str,
    held: &OnceLock<SyncHandle>,
    open_event: impl FnOnce(&str) -> HANDLE,
    create_event: impl FnOnce(&str) -> HANDLE,
    set_event: impl FnOnce(HANDLE) -> bool,
) -> bool {
    if let Some(existing) = held.get() { return set_event(existing.0.raw()); }
    let Some(handle) = OwnedHandle::new(open_event(name)).or_else(|| OwnedHandle::new(create_event(name))) else {
        return false;
    };
    let ok = set_event(handle.raw());
    let _ = held.set(SyncHandle(handle));
    ok
}

/// Ensures `ShellDesktopSwitchEvent` exists and stays signaled for the lifetime of `rs-shell`.
pub(crate) fn ensure_desktop_switch_event() -> bool {
    static HELD: OnceLock<SyncHandle> = OnceLock::new();
    ensure_named_event_with(
        DESKTOP_SWITCH_EVENT,
        &HELD,
        |name| unsafe { OpenEventW(EVENT_MODIFY_STATE, 0, wide(name).as_ptr()) },
        |name| unsafe { CreateEventW(ptr::null(), 1, 1, wide(name).as_ptr()) },
        |h| unsafe { SetEvent(h) != 0 },
    )
}

/// Rate-limited supervision state for `ShellAppRuntime.exe`, shared by Winlogon shell mode and overlay mode.
#[derive(Debug, Default)]
pub(crate) struct RuntimeSupervisor {
    last_check: Option<Instant>,
    last_retry_at: Option<Instant>,
    urgent: bool,
    was_lent: bool,
    unavailable: bool,
}

impl RuntimeSupervisor {
    pub(crate) fn from_initial(initial: RuntimeStart, at: Instant) -> Self {
        let mut s = Self::default();
        s.record(initial, at);
        s
    }

    /// Tracks whether Settings currently borrows Explorer; returns `true` when `lent` transitions `true -> false`
    /// while the runtime is available, marking an urgent respawn so callers can wait for Explorer to clear first.
    pub(crate) fn observe_lent(&mut self, lent: bool) -> bool {
        if lent {
            self.was_lent = true;
            false
        } else if self.was_lent {
            self.was_lent = false;
            if !self.unavailable {
                self.urgent = true;
                return true;
            }
            false
        } else {
            false
        }
    }

    pub(crate) fn note_exited(&mut self) { if !self.unavailable { self.urgent = true; } }
    pub(crate) fn note_explorer_cleared(&mut self) { if !self.unavailable { self.urgent = true; } }

    /// Remaining milliseconds until an urgent retry may run (`None` when idle, unavailable, or Explorer is lent).
    pub(crate) fn next_retry_ms(&self, now: Instant, explorer_lent: bool) -> Option<u32> {
        if !self.urgent || self.unavailable || explorer_lent { return None; }
        let rem = self.last_retry_at.map_or(Duration::ZERO, |last| RUNTIME_RETRY_COOLDOWN.saturating_sub(now.saturating_duration_since(last)));
        Some(rem.as_millis().min(u128::from(u32::MAX)) as u32)
    }

    fn due(&self, now: Instant) -> bool {
        if self.unavailable { return false; }
        if self.urgent {
            self.last_retry_at.is_none_or(|last| now.saturating_duration_since(last) >= RUNTIME_RETRY_COOLDOWN)
        } else {
            self.last_check.is_none_or(|last| now.saturating_duration_since(last) >= RUNTIME_POLL_COOLDOWN)
        }
    }

    fn record(&mut self, result: RuntimeStart, now: Instant) {
        self.last_check = Some(now);
        match result {
            RuntimeStart::Started => { self.last_retry_at = Some(now); self.urgent = false; }
            RuntimeStart::AlreadyRunning | RuntimeStart::ShuttingDown => { self.urgent = false; }
            RuntimeStart::DeferredExplorerActive | RuntimeStart::SpawnFailed => { self.last_retry_at = Some(now); self.urgent = true; }
            RuntimeStart::Unavailable => { self.urgent = false; self.unavailable = true; }
        }
    }

    /// Runs `run` immediately (used right at Explorer handoff) and updates supervision state.
    pub(crate) fn ensure_now_with(&mut self, now: Instant, run: impl FnOnce() -> RuntimeStart) -> RuntimeStart {
        if self.unavailable { return RuntimeStart::Unavailable; }
        let result = run();
        self.record(result, now);
        result
    }

    pub(crate) fn ensure_now(&mut self, now: Instant) -> RuntimeStart { self.ensure_now_with(now, start_app_runtime) }

    /// Runs `run` if an urgent retry (5 s cooldown) or steady periodic check (30 s) is due.
    pub(crate) fn tick_with(&mut self, now: Instant, run: impl FnOnce() -> RuntimeStart) -> Option<RuntimeStart> {
        if !self.due(now) { return None; }
        let result = run();
        self.record(result, now);
        Some(result)
    }

    pub(crate) fn tick(&mut self, now: Instant) -> Option<RuntimeStart> { self.tick_with(now, start_app_runtime) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn classifies_win10_and_win11_text_input_host_and_runtime_support() {
        // Windows 10 1809–1909 (17763–18363): ComposableShell InputApp, no ShellAppRuntime
        for build in [17763, 18362, 18363] {
            assert_eq!(text_input_host_for_build(build), TextInputHostKind::ComposableInputApp);
            assert_eq!(
                classify_runtime_support(build, false),
                RuntimeHostSupport::ExplorerOnly(TextInputHostKind::ComposableInputApp)
            );
            assert_eq!(
                TextInputHostKind::ComposableInputApp.label(),
                "WindowsInternal.ComposableShell.Experiences.TextInput.InputApp"
            );
        }
        // Windows 10 2004–22H2 (19041–19045): TextInputHost.exe, ShellAppRuntime absent
        for build in [19041, 19044, 19045] {
            assert_eq!(text_input_host_for_build(build), TextInputHostKind::TextInputHost);
            assert_eq!(
                classify_runtime_support(build, false),
                RuntimeHostSupport::ExplorerOnly(TextInputHostKind::TextInputHost)
            );
        }
        assert_eq!(TextInputHostKind::TextInputHost.label(), "TextInputHost.exe");
        // Windows 11 21H2–26H2 (or any build where ShellAppRuntime.exe exists): uses ShellAppRuntime
        for build in [19045, 22000, 22621, 22631, 26100, 26200, 26300] {
            assert_eq!(classify_runtime_support(build, true), RuntimeHostSupport::ShellAppRuntime);
        }
    }

    #[test]
    fn runtime_exe_path_uses_passed_system32_directory() {
        assert_eq!(runtime_exe_path(r"C:\Windows\System32"), PathBuf::from(r"C:\Windows\System32\ShellAppRuntime.exe"));
        assert_eq!(runtime_exe_path(r"D:\Win\System32"), PathBuf::from(r"D:\Win\System32\ShellAppRuntime.exe"));
        let resolved = runtime_path();
        assert_eq!(resolved.file_name().and_then(|n| n.to_str()), Some(RUNTIME_EXE));
    }

    #[test]
    fn ensure_app_runtime_checks_guards_before_suppressing_run_or_spawning() {
        let suppressed = Cell::new(false);
        let spawned = Cell::new(false);

        // Missing ShellAppRuntime.exe (Win10): short-circuits immediately even if Explorer is active or shutting down.
        assert_eq!(
            ensure_app_runtime_with(
                false,
                || panic!("shutdown check must not run when binary is absent"),
                || panic!("explorer check must not run when binary is absent"),
                || panic!("running check must not run when binary is absent"),
                || suppressed.set(true),
                || { spawned.set(true); true },
            ),
            RuntimeStart::Unavailable
        );
        assert!(!suppressed.get() && !spawned.get());

        // Session shutdown / logoff (`SM_SHUTTINGDOWN != 0`): never spawn or suppress RunStuffHasBeenRun.
        assert!(!is_shutting_down(0));
        assert!(is_shutting_down(1));
        assert_eq!(
            ensure_app_runtime_with(
                true,
                || true,
                || panic!("explorer check must not run during shutdown"),
                || panic!("running check must not run during shutdown"),
                || suppressed.set(true),
                || { spawned.set(true); true },
            ),
            RuntimeStart::ShuttingDown
        );
        assert!(!suppressed.get() && !spawned.get());

        // Explorer still owns GetShellWindow: never suppress RunStuffHasBeenRun or spawn (#5411).
        assert_eq!(
            ensure_app_runtime_with(
                true,
                || false,
                || true,
                || panic!("running check must not run while Explorer is active"),
                || suppressed.set(true),
                || { spawned.set(true); true },
            ),
            RuntimeStart::DeferredExplorerActive
        );
        assert!(!suppressed.get() && !spawned.get());

        // Already running in this session: no-op.
        assert_eq!(
            ensure_app_runtime_with(
                true,
                || false,
                || false,
                || true,
                || suppressed.set(true),
                || { spawned.set(true); true },
            ),
            RuntimeStart::AlreadyRunning
        );
        assert!(!suppressed.get() && !spawned.get());

        // Ready to start: suppresses Run marker before spawning, propagates success and failure.
        let order = std::cell::RefCell::new(Vec::new());
        assert_eq!(
            ensure_app_runtime_with(
                true,
                || false,
                || false,
                || false,
                || order.borrow_mut().push("suppress"),
                || { order.borrow_mut().push("spawn"); true },
            ),
            RuntimeStart::Started
        );
        assert_eq!(*order.borrow(), ["suppress", "spawn"]);

        assert_eq!(
            ensure_app_runtime_with(true, || false, || false, || false, || {}, || false),
            RuntimeStart::SpawnFailed
        );
    }

    #[test]
    fn wait_until_cleared_stops_immediately_or_at_bound() {
        let mut sleeps = 0;
        assert!(wait_until_cleared_with(|| false, 10, || sleeps += 1));
        assert_eq!(sleeps, 0);

        let mut remaining = 3;
        sleeps = 0;
        assert!(wait_until_cleared_with(|| {
            if remaining == 0 { false } else { remaining -= 1; true }
        }, 10, || sleeps += 1));
        assert_eq!(sleeps, 3);

        sleeps = 0;
        assert!(!wait_until_cleared_with(|| true, 4, || sleeps += 1));
        assert_eq!(sleeps, 4);
    }

    #[test]
    fn ensure_desktop_switch_event_opens_existing_creates_missing_and_holds_handle() {
        use windows_sys::Win32::System::Threading::{SYNCHRONIZATION_SYNCHRONIZE, WaitForSingleObject};

        let name = format!(r"Local\WinRustDesktopSwitchTest-{}", std::process::id());
        let held = OnceLock::new();

        // Missing initially -> OpenEventW fails, falls back to CreateEventW(manual_reset=1, initial=1), signals and holds.
        let created = Cell::new(false);
        assert!(ensure_named_event_with(
            &name,
            &held,
            |n| unsafe { OpenEventW(EVENT_MODIFY_STATE, 0, wide(n).as_ptr()) },
            |n| {
                created.set(true);
                unsafe { CreateEventW(ptr::null(), 1, 1, wide(n).as_ptr()) }
            },
            |h| unsafe { SetEvent(h) != 0 },
        ));
        assert!(created.get(), "missing event must be created");
        assert!(held.get().is_some(), "handle must stay open so kernel event persists");

        // Second call reuses held handle without reopening or recreating.
        assert!(ensure_named_event_with(
            &name,
            &held,
            |_| panic!("must reuse held handle"),
            |_| panic!("must reuse held handle"),
            |h| unsafe { SetEvent(h) != 0 },
        ));

        // Another caller (simulating InputAppPreloader / TabSvc) can open it and sees it signaled (WAIT_OBJECT_0 = 0),
        // and a second wait stays signaled (proving manual-reset persistence rather than auto-reset).
        let probe = OwnedHandle::new(unsafe { OpenEventW(SYNCHRONIZATION_SYNCHRONIZE, 0, wide(&name).as_ptr()) })
            .expect("held event must remain visible in session namespace");
        assert_eq!(unsafe { WaitForSingleObject(probe.raw(), 0) }, 0);
        assert_eq!(unsafe { WaitForSingleObject(probe.raw(), 0) }, 0);

        // A second OnceLock sees the existing event via OpenEventW and never invokes CreateEventW.
        let held2 = OnceLock::new();
        assert!(ensure_named_event_with(
            &name,
            &held2,
            |n| unsafe { OpenEventW(EVENT_MODIFY_STATE, 0, wide(n).as_ptr()) },
            |_| panic!("existing event should open with EVENT_MODIFY_STATE without CreateEventW"),
            |h| unsafe { SetEvent(h) != 0 },
        ));

        // Failure on both open and create returns false cleanly.
        let empty = OnceLock::new();
        assert!(!ensure_named_event_with(
            &name,
            &empty,
            |_| ptr::null_mut(),
            |_| ptr::null_mut(),
            |_| panic!("set_event must not run when handle is null"),
        ));
        assert!(empty.get().is_none());
    }

    #[test]
    fn runtime_supervisor_recovers_immediately_on_exit_and_rate_limits_crash_loops() {
        let t0 = Instant::now();
        let mut sup = RuntimeSupervisor::from_initial(RuntimeStart::Started, t0);
        assert_eq!(sup.next_retry_ms(t0, false), None);

        // Steady state: no check before 30 s.
        assert_eq!(sup.tick_with(t0 + Duration::from_secs(29), || panic!("too early")), None);
        assert_eq!(sup.tick_with(t0 + Duration::from_secs(30), || RuntimeStart::AlreadyRunning), Some(RuntimeStart::AlreadyRunning));

        // Handle exits 2 s after a periodic AlreadyRunning check (32 s after last spawn): must respawn immediately!
        sup.note_exited();
        let t_exit = t0 + Duration::from_secs(32);
        assert_eq!(sup.next_retry_ms(t_exit, false), Some(0));
        assert_eq!(sup.tick_with(t_exit, || RuntimeStart::Started), Some(RuntimeStart::Started));
        assert_eq!(sup.next_retry_ms(t_exit, false), None);

        // Rapid crash 1 s later: must wait the remaining 4 s of the 5 s retry cooldown (no spin-loop).
        sup.note_exited();
        let t_crash = t_exit + Duration::from_secs(1);
        assert_eq!(sup.next_retry_ms(t_crash, false), Some(4_000));
        assert_eq!(sup.tick_with(t_crash, || panic!("must respect 5 s cooldown")), None);
        // While Explorer is lent, never wake early to retry.
        assert_eq!(sup.next_retry_ms(t_crash, true), None);

        // Once 5 s have passed since last spawn, retry proceeds.
        let t_retry = t_exit + Duration::from_secs(5);
        assert_eq!(sup.next_retry_ms(t_retry, false), Some(0));
        assert_eq!(sup.tick_with(t_retry, || RuntimeStart::Started), Some(RuntimeStart::Started));
    }

    #[test]
    fn runtime_supervisor_handles_deferred_handoff_explorer_lent_and_unavailable() {
        let t0 = Instant::now();
        // Deferred at handoff (Explorer still tearing down) -> retries in 5 s, not 30 s.
        let mut sup = RuntimeSupervisor::default();
        assert_eq!(sup.ensure_now_with(t0, || RuntimeStart::DeferredExplorerActive), RuntimeStart::DeferredExplorerActive);
        assert_eq!(sup.next_retry_ms(t0 + Duration::from_secs(2), false), Some(3_000));
        assert_eq!(sup.tick_with(t0 + Duration::from_secs(5), || RuntimeStart::Started), Some(RuntimeStart::Started));
        assert_eq!(sup.next_retry_ms(t0 + Duration::from_secs(5), false), None);

        // Settings borrows Explorer (`lent = true`) then releases it (`lent = false`): returns true and marks urgent.
        assert!(!sup.observe_lent(true));
        assert_eq!(sup.next_retry_ms(t0 + Duration::from_secs(20), true), None);
        assert!(sup.observe_lent(false));
        assert!(!sup.observe_lent(false), "release edge fires once");
        assert_eq!(sup.next_retry_ms(t0 + Duration::from_secs(20), false), Some(0));
        assert_eq!(sup.tick_with(t0 + Duration::from_secs(20), || RuntimeStart::Started), Some(RuntimeStart::Started));

        // Stray Explorer killed -> prompt check.
        sup.note_explorer_cleared();
        assert_eq!(sup.next_retry_ms(t0 + Duration::from_secs(26), false), Some(0));
        assert_eq!(sup.tick_with(t0 + Duration::from_secs(26), || RuntimeStart::AlreadyRunning), Some(RuntimeStart::AlreadyRunning));
        assert_eq!(sup.next_retry_ms(t0 + Duration::from_secs(26), false), None);

        // Session shutdown suppresses urgent respawn without permanently disabling recovery if logoff is cancelled.
        sup.note_exited();
        let t_shut = t0 + Duration::from_secs(40);
        assert_eq!(sup.tick_with(t_shut, || RuntimeStart::ShuttingDown), Some(RuntimeStart::ShuttingDown));
        assert_eq!(sup.next_retry_ms(t_shut, false), None);
        assert_eq!(sup.tick_with(t_shut + Duration::from_secs(10), || panic!("must stay quiet during shutdown")), None);
        assert_eq!(sup.tick_with(t_shut + Duration::from_secs(30), || RuntimeStart::Started), Some(RuntimeStart::Started));

        // Win10 without ShellAppRuntime.exe: stops permanently, never wakes or retries.
        let mut win10 = RuntimeSupervisor::from_initial(RuntimeStart::Unavailable, t0);
        win10.note_exited();
        assert!(!win10.observe_lent(true));
        assert!(!win10.observe_lent(false));
        win10.note_explorer_cleared();
        assert_eq!(win10.next_retry_ms(t0 + Duration::from_secs(60), false), None);
        assert_eq!(win10.tick_with(t0 + Duration::from_secs(60), || panic!("must not poll unavailable runtime")), None);
        assert_eq!(win10.ensure_now_with(t0 + Duration::from_secs(60), || panic!("must not run")), RuntimeStart::Unavailable);
    }
}
