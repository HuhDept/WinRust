//! Closes the WinRust Tools before a restart after an update, and tells folder windows that one ends them.
use windows_sys::{Win32::{Foundation::{HWND, LPARAM}, UI::WindowsAndMessaging::{EnumWindows, GetClassNameW, GetWindowThreadProcessId, IsWindowVisible, PostMessageW, SMTO_ABORTIFHUNG, SendMessageTimeoutW, WM_CLOSE, WM_ENDSESSION}}, core::BOOL};

/// The visible top windows of these processes, with the process of each.
pub(super) fn windows_of(pids: &[u32]) -> Vec<(isize, u32)> {
    unsafe extern "system" fn collect(h: HWND, lp: LPARAM) -> BOOL {
        let mut pid = 0;
        unsafe {
            GetWindowThreadProcessId(h, &mut pid);
            if IsWindowVisible(h) != 0 {
                (*(lp as *mut Vec<(isize, u32)>)).push((h as isize, pid));
            }
        }
        1
    }
    let mut v: Vec<(isize, u32)> = vec![];
    unsafe { EnumWindows(Some(collect), &mut v as *mut _ as LPARAM) };
    v.retain(|(_, pid)| pids.contains(pid));
    v
}

/// Asks `windows` to close and waits up to 3 s for their processes to end: Notepad may hold unsaved text. Processes without
/// a window are ended. None is started again: which of the tools were open is not known.
pub(super) fn close(pids: &[u32], windows: &[(isize, u32)]) {
    for &(w, _) in windows {
        unsafe { PostMessageW(w as HWND, WM_CLOSE, 0, 0) };
    }
    for pid in pids.iter().filter(|pid| !windows.iter().any(|(_, p)| p == *pid)) {
        crate::proc::kill(*pid);
    }
    for _ in 0..15 {
        std::thread::sleep(std::time::Duration::from_millis(200));
        if !super::stale::running_exe_snapshot().iter().any(|(pid, ..)| pids.contains(pid)) {
            break;
        }
    }
}

/// Tells the folder windows of these processes that an update is about to end them, in the way the Restart Manager does: each
/// writes down its tabs. Returns how many answered; the first `rust-explorer` started without a folder opens them all again.
pub fn keep_folder_windows(pids: &[u32]) -> usize {
    const ENDSESSION_CLOSEAPP: LPARAM = 1;
    let folder_window = |h: HWND| {
        let mut class = [0u16; 16];
        let n = unsafe { GetClassNameW(h, class.as_mut_ptr(), class.len() as i32) };
        String::from_utf16_lossy(&class[..n.max(0) as usize]) == "RustExplorer"
    };
    let told = |h: HWND| unsafe {
        let mut r = 0;
        SendMessageTimeoutW(h, WM_ENDSESSION, 1, ENDSESSION_CLOSEAPP, SMTO_ABORTIFHUNG, 3000, &mut r) != 0
    };
    windows_of(pids).into_iter().map(|(h, _)| h as HWND).filter(|&h| folder_window(h) && told(h)).count()
}
