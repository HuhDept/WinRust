//! A successful Task Scheduler call can mean IgnoreNew kept an instance that was still exiting.
use super::{executable, text};
use crate::proc::{exe_path, pids, session_id};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::Path;
use std::time::{Duration, Instant};
use windows_sys::Win32::{
    Foundation::{ERROR_INVALID_PARAMETER, GetLastError, WAIT_OBJECT_0, WAIT_TIMEOUT},
    System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE, TerminateProcess, WaitForSingleObject},
};

fn open(pid: u32, rights: u32) -> Result<OwnedHandle, u32> {
    let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE | rights, 0, pid) };
    if h.is_null() { Err(unsafe { GetLastError() }) } else { Ok(unsafe { OwnedHandle::from_raw_handle(h) }) }
}

/// Keep the process object alive while verifying its image and waiting for its exit.
pub fn stop_and_wait(pid: u32, path: &Path, session: u32) -> Result<(), String> {
    let failed = || format!("{} ({pid}): {}", path.display(), text::failed());
    // A hook client can exit between the snapshot and opening its handle.
    let process = match open(pid, PROCESS_TERMINATE) {
        Ok(process) => process,
        Err(ERROR_INVALID_PARAMETER) if pid != 0 && !crate::proc::list().iter().any(|&(p, _)| p == pid) => return Ok(()),
        Err(_) => return Err(failed()),
    };
    let exited = || unsafe { WaitForSingleObject(process.as_raw_handle(), 0) == WAIT_OBJECT_0 };
    if exited() { return Ok(()); }
    let matches = exe_path(pid).is_some_and(|image| crate::install::matches_exe_or_old(&image.to_lowercase(), &path.to_string_lossy().to_lowercase()));
    if !matches || session_id(pid) != Some(session) {
        return if exited() { Ok(()) } else { Err(failed()) };
    }
    unsafe {
        let h = process.as_raw_handle();
        TerminateProcess(h, 1);
        if WaitForSingleObject(h, 5000) != WAIT_OBJECT_0 { return Err(failed()); }
    }
    Ok(())
}

fn is_bar(path: &str, expected: &str, actual: Option<u32>, target: u32) -> bool {
    actual == Some(target) && path.eq_ignore_ascii_case(expected)
}

fn ready_name(pid: u32) -> windows::core::HSTRING {
    windows::core::HSTRING::from(format!(r"Global\WinRust.Topbar.Ready.{pid}"))
}

/// Session zero cannot inspect the target desktop's windows. Helpers never create this marker.
pub fn mark_ready() -> Option<OwnedHandle> {
    super::lock(ready_name(std::process::id()).as_ptr())
}

fn ready(pid: u32, local: bool) -> bool {
    use windows_sys::Win32::{System::Threading::OpenMutexW, UI::WindowsAndMessaging::{FindWindowW, GetWindowThreadProcessId}};
    unsafe {
        if local {
            let hwnd = FindWindowW(windows_sys::w!("topbar"), std::ptr::null());
            let mut owner = 0;
            return !hwnd.is_null() && GetWindowThreadProcessId(hwnd, &mut owner) != 0 && owner == pid;
        }
        let h = OpenMutexW(0x0010_0000 /* SYNCHRONIZE */, 0, ready_name(pid).as_ptr());
        if h.is_null() { return false }
        drop(OwnedHandle::from_raw_handle(h));
        true
    }
}

/// Require a live instance of the current binary past the singleton check, in the selected desktop.
pub fn wait_for_bar(target: u32) -> bool {
    wait_for_image(&executable(), target)
}

pub(super) fn wait_for_image(exe: &Path, target: u32) -> bool {
    let Some(name) = exe.file_name().and_then(|n| n.to_str()) else { return false };
    let bar = name == "topbar.exe";
    let local = session_id(std::process::id()) == Some(target);
    let started = Instant::now();
    let mut deadline = started + Duration::from_secs(8);
    while Instant::now() < deadline {
        for pid in pids(name) {
            let Ok(process) = open(pid, 0) else { continue };
            let Some(path) = exe_path(pid) else { continue };
            if !is_bar(&path, &exe.to_string_lossy(), session_id(pid), target) { continue; }
            // At sign-in the bar itself can wait 45 seconds for Explorer.
            deadline = started + Duration::from_secs(50);
            if (!bar || ready(pid, local)) && unsafe { WaitForSingleObject(process.as_raw_handle(), 500) } == WAIT_TIMEOUT && (!bar || ready(pid, local)) {
                return true;
            }
        }
        std::thread::sleep(Duration::from_millis(100));
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_helper_that_already_exited_does_not_abort_recovery() {
        let mut child = std::process::Command::new(crate::launch::system_program("cmd.exe")).args(["/d", "/c", "exit"]).spawn().unwrap();
        let pid = child.id();
        child.wait().unwrap();
        drop(child);
        assert!(stop_and_wait(pid, &executable(), 1).is_ok());
        assert!(stop_and_wait(0, &executable(), 1).is_err());
    }

    #[test]
    fn a_helper_without_the_bar_window_or_marker_is_not_ready() {
        let pid = std::process::id();
        assert!(!ready(pid, true));
        assert!(!ready(pid, false));
        let marker = mark_ready().unwrap();
        assert!(ready(pid, false));
        drop(marker);
        assert!(!ready(pid, false));
    }

    #[test]
    fn only_the_installed_image_on_the_target_desktop_counts() {
        let exe = r"C:\topbar\topbar.exe";
        assert!(is_bar(&exe.to_uppercase(), exe, Some(3), 3));
        assert!(!is_bar(exe, exe, Some(2), 3));
        assert!(!is_bar(exe, exe, None, 3));
        assert!(!is_bar(&format!("{exe}.old"), exe, Some(3), 3));
        assert!(!is_bar(r"C:\trial\topbar.exe", exe, Some(3), 3));
    }
}
