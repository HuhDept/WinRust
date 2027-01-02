//! Shell and overlay share a single watchdog and the same topbar startup path.

use crate::shell::{bar_up, find_exe, log, wide};
use crate::quiet;
use std::{thread, time::{Duration, Instant}};
use winrust_common::topbar_task::{LaunchAction, SkipReason, is_paused, precheck_blocks_direct_shell, probe_topbar_policy, try_start_topbar_task};
use windows_sys::Win32::{
    Foundation::HWND,
    UI::WindowsAndMessaging::{IsWindowVisible, SendMessageTimeoutW, SMTO_ABORTIFHUNG, SMTO_ERRORONEXIT, WM_NULL},
};

pub(crate) fn desktop_window() -> HWND {
    winrust_common::desktop::find_winrust_desktop()
}

pub(crate) fn sink_app_runtime_below_desktop() -> bool {
    let d = desktop_window();
    if d.is_null() { return false; }
    let mut saw = winrust_common::desktop::sink_shell_app_runtime_below(d);
    let host = winrust_common::desktop::find_wallpaper_host(d);
    if !host.is_null() {
        saw |= winrust_common::desktop::sink_shell_app_runtime_below(host);
    }
    saw
}

/// Ensures our desktop's `WorkerW` host exists and sits above `ShellAppRuntime.exe`'s `Progman`
/// before live-wallpaper apps attach or re-attach (#1232).
pub(crate) fn prepare_desktop_for_wallpapers() -> bool {
    let d = desktop_window();
    if d.is_null() { return false; }
    let mut res: usize = 0;
    unsafe { SendMessageTimeoutW(d, 0x052C, 0xD, 1, SMTO_ABORTIFHUNG, 1000, &mut res) };
    let _ = sink_app_runtime_below_desktop();
    true
}

/// Waits briefly after spawning `ShellAppRuntime.exe` until its `Progman` appears and is sunk below our desktop,
/// so `TaskbarCreated` never wakes live-wallpaper apps while `ShellAppRuntime`'s `Progman` is still on top.
pub(crate) fn wait_and_sink_app_runtime(max: Duration) {
    let start = Instant::now();
    while start.elapsed() < max {
        if sink_app_runtime_below_desktop() {
            return;
        }
        thread::sleep(Duration::from_millis(50));
    }
    let _ = sink_app_runtime_below_desktop();
}

/// `ShellAppRuntime.exe` creates its own `Progman` asynchronously after spawn; re-sink it a few times.
pub(crate) fn sink_app_runtime_soon() {
    thread::spawn(|| {
        for ms in [150u64, 500, 1500] {
            thread::sleep(Duration::from_millis(ms));
            let _ = sink_app_runtime_below_desktop();
        }
    });
}

pub(crate) fn notify_running_wallpapers() {
    let n = winrust_common::desktop::notify_wallpaper_apps_shell_ready();
    if n > 0 { log(&format!("notified {n} live-wallpaper window(s) of shell ready")); }
}

pub(crate) fn wait_for_desktop_ready(max: Duration) -> bool {
    let start = Instant::now();
    while start.elapsed() < max {
        let d = desktop_window();
        if !d.is_null() && unsafe { IsWindowVisible(d) != 0 } {
            return prepare_desktop_for_wallpapers();
        }
        thread::sleep(Duration::from_millis(100));
    }
    prepare_desktop_for_wallpapers()
}

/// A hidden Progman counts as present for respawn, but not for ending Explorer (#3356).
/// rust-explorer creates it before loading the desktop and only shows it after WM_CREATE.
#[derive(Default)]
pub(crate) struct Handoff {
    desktop: isize,
    stable: u8,
}

impl Handoff {
    pub(crate) fn ready(&mut self) -> bool {
        let h = desktop_window();
        let visible = !h.is_null() && bar_up() && unsafe { IsWindowVisible(h) != 0 };
        self.observe(h as isize, visible, || unsafe {
            // Bound the probe so a stalled desktop cannot stall the topbar watchdog too.
            SendMessageTimeoutW(h, WM_NULL, 0, 0, SMTO_ABORTIFHUNG | SMTO_ERRORONEXIT, 250, std::ptr::null_mut()) != 0
        })
    }

    fn observe(&mut self, desktop: isize, visible: bool, responds: impl FnOnce() -> bool) -> bool {
        if desktop != self.desktop {
            self.desktop = desktop;
            self.stable = 0;
        }
        self.stable = if visible && responds() { self.stable.saturating_add(1) } else { 0 };
        self.stable >= 3
    }
}

/// One supervisor per session, shared by shell and overlay: started fast from the user's Run key at logon, while the "rs-overlay" scheduled task
/// (LogonTrigger can lag by 30-60 s) and manual restarts would otherwise run a second watchdog over the same desktop.
pub(crate) fn claim_supervisor() -> bool {
    static HELD: std::sync::OnceLock<isize> = std::sync::OnceLock::new();
    // Keep the original name so a running overlay from an older build also excludes a second supervisor.
    claim_named(r"Local\WinRustRsShellOverlay", &HELD)
}

fn claim_named(name: &str, held: &std::sync::OnceLock<isize>) -> bool {
    use windows_sys::Win32::{
        Foundation::{CloseHandle, ERROR_ACCESS_DENIED, ERROR_ALREADY_EXISTS, GetLastError},
        System::Threading::CreateMutexW,
    };

    if held.get().is_some() { return true; }
    unsafe {
        let h = CreateMutexW(std::ptr::null(), 1, wide(name).as_ptr());
        if h.is_null() { return GetLastError() != ERROR_ACCESS_DENIED; } // a higher-integrity owner may already hold it
        if GetLastError() == ERROR_ALREADY_EXISTS {
            CloseHandle(h);
            return false;
        }
        let _ = held.set(h as isize); // keep the mutex handle open for the life of this process
        true
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TopbarStart {
    StartedOrRunning,
    Skipped(SkipReason),
    SpawnFailed,
}

pub(crate) fn spawn_outcome(already_up: bool, spawned: bool) -> TopbarStart {
    if already_up || spawned {
        TopbarStart::StartedOrRunning
    } else {
        TopbarStart::SpawnFailed
    }
}

/// Checks without launching whether policy (or a missing `topbar.exe` when no task exists) blocks DirectShell startup.
/// Returns `(reason, persist_fallback)`: transient `Paused`/`Inaccessible` skips hand off without setting `ShellFallback=1`.
pub(crate) fn precheck_direct_shell_block() -> Option<(&'static str, bool)> {
    let paused = is_paused();
    let out = probe_topbar_policy(paused);
    let topbar_exists = find_exe("topbar.exe").is_file();
    log(&format!(
        "topbar precheck -> paused={paused} task={:?} hr={:?} exe={topbar_exists} action={:?}",
        out.task_state, out.query_hr, out.action
    ));
    if !precheck_blocks_direct_shell(out.action, topbar_exists) {
        return None;
    }
    match out.action {
        LaunchAction::Skip(SkipReason::Paused) => Some(("paused", false)),
        LaunchAction::Skip(SkipReason::Disabled) => Some(("disabled", true)),
        LaunchAction::Skip(SkipReason::Inaccessible) => Some(("inaccessible", false)),
        LaunchAction::DirectSpawn => Some(("topbar.exe missing", true)),
        LaunchAction::RunTask => None,
    }
}

/// Starts the elevated topbar via its registered scheduled task. `rs-shell` runs non-elevated (from HKCU Run), and a
/// non-elevated `rs-shell` can trigger the user's HighestAvailable task without a UAC prompt (verified on this system).
pub(crate) fn start_topbar_fast() -> TopbarStart {
    if bar_up() { return TopbarStart::StartedOrRunning; }
    let paused = is_paused();
    let out = try_start_topbar_task(paused);
    log(&format!("topbar policy -> paused={paused} task={:?} hr={:?} run_hr={:?} action={:?}", out.task_state, out.query_hr, out.run_hr, out.action));
    match out.action {
        LaunchAction::Skip(reason) => TopbarStart::Skipped(reason),
        LaunchAction::DirectSpawn => {
            if bar_up() {
                return TopbarStart::StartedOrRunning;
            }
            let label = if out.run_hr.is_some() { "topbar spawn" } else { "topbar spawn (no task)" };
            let r = quiet(find_exe("topbar.exe")).spawn().map(|_| ());
            let ok = r.is_ok();
            log(&format!("{label} -> {r:?}"));
            spawn_outcome(bar_up(), ok)
        }
        LaunchAction::RunTask => {
            log("topbar scheduled task run -> true");
            TopbarStart::StartedOrRunning
        }
    }
}

#[test]
fn shell_and_overlay_cannot_both_supervise_the_session() {
    use std::sync::OnceLock;
    let name = format!(r"Local\WinRustSupervisorTest-{}", std::process::id());
    let first = OnceLock::new();
    let second = OnceLock::new();
    assert!(claim_named(&name, &first));
    assert!(claim_named(&name, &first));
    assert!(!claim_named(&name, &second));
    unsafe { windows_sys::Win32::Foundation::CloseHandle(*first.get().unwrap() as _); }
}

#[cfg(test)]
mod tests {
    use super::Handoff;

    #[test]
    fn hidden_desktop_never_counts_and_is_not_probed() {
        let mut handoff = Handoff::default();
        for _ in 0..4 {
            assert!(!handoff.observe(1, false, || panic!("hidden desktop probed")));
        }
        assert!(!handoff.observe(1, true, || true));
        assert!(!handoff.observe(1, true, || true));
        assert!(handoff.observe(1, true, || true));
    }

    #[test]
    fn spawn_outcome_distinguishes_dispatch_failure_from_startup() {
        use super::{TopbarStart, spawn_outcome};
        assert_eq!(spawn_outcome(false, false), TopbarStart::SpawnFailed);
        assert_eq!(spawn_outcome(false, true), TopbarStart::StartedOrRunning);
        assert_eq!(spawn_outcome(true, false), TopbarStart::StartedOrRunning);
        assert_eq!(spawn_outcome(true, true), TopbarStart::StartedOrRunning);
    }

    #[test]
    fn timeout_lost_visibility_or_replacement_resets_the_streak() {
        for (window, visible, responds) in [(1, true, false), (1, false, true), (2, true, true)] {
            let mut handoff = Handoff::default();
            assert!(!handoff.observe(1, true, || true));
            assert!(!handoff.observe(1, true, || true));
            assert!(!handoff.observe(window, visible, || responds));
            // Only a new, ready window counts the third poll as its first success.
            if window == 1 { assert!(!handoff.observe(window, true, || true)); }
            assert!(!handoff.observe(window, true, || true));
            assert!(handoff.observe(window, true, || true));
        }
    }
}
