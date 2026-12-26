//! Shell and overlay share a single watchdog and the same topbar startup path.

use crate::shell::{bar_up, find_exe, log, wide};
use crate::{NO_WINDOW, quiet};
use std::os::windows::process::CommandExt;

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
