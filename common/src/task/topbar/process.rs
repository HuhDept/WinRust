//! A successful Task Scheduler call can mean IgnoreNew kept an instance that was still exiting.
use super::{executable, text};
use crate::proc::{exe_path, pids, session_id};
use std::os::windows::io::{AsRawHandle, FromRawHandle, OwnedHandle};
use std::path::Path;
use std::time::{Duration, Instant};
use windows_sys::Win32::{
    Foundation::{WAIT_OBJECT_0, WAIT_TIMEOUT},
    System::Threading::{OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_SYNCHRONIZE, PROCESS_TERMINATE, TerminateProcess, WaitForSingleObject},
};

fn open(pid: u32, rights: u32) -> Option<OwnedHandle> {
    let h = unsafe { OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_SYNCHRONIZE | rights, 0, pid) };
    (!h.is_null()).then(|| unsafe { OwnedHandle::from_raw_handle(h) })
}

/// Keep the process object alive while verifying its image and waiting for its exit.
pub fn stop_and_wait(pid: u32, path: &Path, session: Option<u32>) -> Result<(), String> {
    let failed = || format!("{} ({pid}): {}", path.display(), text::failed());
    let process = open(pid, PROCESS_TERMINATE).ok_or_else(failed)?;
    let image = exe_path(pid).ok_or_else(failed)?.to_lowercase();
    if !crate::install::matches_exe_or_old(&image, &path.to_string_lossy().to_lowercase())
        || session.is_some_and(|s| session_id(pid) != Some(s)) {
        return Err(failed());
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

/// Require a live instance of the current binary past the singleton check, in the selected desktop.
pub fn wait_for_bar(target: u32) -> bool {
    let exe = executable();
    let deadline = Instant::now() + Duration::from_secs(8);
    while Instant::now() < deadline {
        for pid in pids("topbar.exe") {
            let Some(process) = open(pid, 0) else { continue };
            let Some(path) = exe_path(pid) else { continue };
            if is_bar(&path, &exe.to_string_lossy(), session_id(pid), target)
                && unsafe { WaitForSingleObject(process.as_raw_handle(), 500) } == WAIT_TIMEOUT {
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
    fn only_the_installed_image_on_the_target_desktop_counts() {
        let exe = r"C:\topbar\topbar.exe";
        assert!(is_bar(&exe.to_uppercase(), exe, Some(3), 3));
        assert!(!is_bar(exe, exe, Some(2), 3));
        assert!(!is_bar(exe, exe, None, 3));
        assert!(!is_bar(&format!("{exe}.old"), exe, Some(3), 3));
        assert!(!is_bar(r"C:\trial\topbar.exe", exe, Some(3), 3));
    }
}
