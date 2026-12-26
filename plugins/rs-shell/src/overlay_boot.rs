//! Shell and overlay share a single watchdog, topbar startup path, and desktop/wallpaper readiness helpers.

use crate::shell::{bar_up, find_exe, log, wide};
use crate::{NO_WINDOW, quiet};
use std::{
    os::windows::process::CommandExt,
    thread,
    time::{Duration, Instant},
};
use windows_sys::Win32::{
    Foundation::HWND,
    UI::WindowsAndMessaging::{IsWindowVisible, SMTO_ABORTIFHUNG, SMTO_ERRORONEXIT, SendMessageTimeoutW, WM_NULL},
};

/// Finds `rust-explorer`'s desktop `Progman` window (by `WinRustDesktop` property, title, or owning exe).
pub(crate) fn desktop_hwnd() -> HWND {
    winrust_common::desktop::find_winrust_desktop()
}

pub(crate) fn desktop_up() -> bool {
    !desktop_hwnd().is_null()
}

/// Keeps `ShellAppRuntime.exe`'s `Progman` below both our desktop `Progman` and its `WorkerW` wallpaper host.
pub(crate) fn sink_app_runtime_below_desktop() {
    let desktop = desktop_hwnd();
    if desktop.is_null() { return; }
    winrust_common::desktop::sink_shell_app_runtime_below(desktop);
    let host = winrust_common::desktop::find_wallpaper_host(desktop);
    if !host.is_null() {
        winrust_common::desktop::sink_shell_app_runtime_below(host);
    }
}

/// Pre-creates our `WorkerW` wallpaper host (`0x052C`) and sinks `ShellAppRuntime` below our desktop + host.
pub(crate) fn prepare_desktop_for_wallpapers() {
    let progman = desktop_hwnd();
    if progman.is_null() { return; }
    let mut res: usize = 0;
    unsafe { SendMessageTimeoutW(progman, 0x052C, 0xD, 1, SMTO_ABORTIFHUNG, 1000, &mut res) };
    winrust_common::desktop::sink_shell_app_runtime_below(progman);
    let host = winrust_common::desktop::find_wallpaper_host(progman);
    if !host.is_null() {
        winrust_common::desktop::sink_shell_app_runtime_below(host);
    }
}

/// After spawning `ShellAppRuntime.exe`, poll briefly until its `Progman` appears and sink it below our desktop.
pub(crate) fn sink_app_runtime_soon() {
    thread::spawn(|| {
        for _ in 0..20 {
            thread::sleep(Duration::from_millis(250));
            sink_app_runtime_below_desktop();
        }
    });
}

/// Posts `TaskbarCreated` to already-running live-wallpaper apps so they re-attach cleanly after shell handoff (#1232).
pub(crate) fn notify_running_wallpapers() {
    let n = winrust_common::desktop::notify_wallpaper_apps_shell_ready();
    if n > 0 {
        log(&format!("notified running live wallpaper windows: {n}"));
    }
}

/// Waits up to `max` for our desktop `Progman` to appear, then prepares its `WorkerW` and z-order for wallpapers.
pub(crate) fn wait_for_desktop_ready(max: Duration) {
    let deadline = Instant::now() + max;
    loop {
        if desktop_up() {
            prepare_desktop_for_wallpapers();
            return;
        }
        let left = deadline.saturating_duration_since(Instant::now());
        if left.is_zero() { return; }
        thread::sleep(left.min(Duration::from_millis(150)));
    }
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
        let h = desktop_hwnd();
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

/// Starts the elevated topbar via its registered scheduled task. `rs-shell` runs non-elevated (from HKCU Run), and a
/// non-elevated `rs-shell` can trigger the user's HighestAvailable task without a UAC prompt (verified on this system).
pub(crate) fn start_topbar_fast() {
    if bar_up() { return; }
    let task_ok = quiet("schtasks.exe").args(["/Run", "/TN", "topbar"]).creation_flags(NO_WINDOW).status().map(|s| s.success()).unwrap_or(false);
    log(&format!("topbar scheduled task run -> {task_ok}"));
    if !task_ok && !bar_up() {
        log(&format!("topbar spawn -> {:?}", quiet(find_exe("topbar.exe")).spawn().map(|_| ())));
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
