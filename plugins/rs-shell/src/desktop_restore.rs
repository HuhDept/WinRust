//! Safe native taskbar restoration and handle-verified `rs-desktop` shutdown during Explorer fallback (#5233).

use crate::desktop_identity::{ProcessIdentity, expected_rust_explorer_paths, read_process_identity, should_terminate_desktop};
use crate::overlay::start_shell_explorer;
use crate::overlay_boot::desktop_window;
use crate::shell::{log, wide};
use std::path::PathBuf;
use std::thread;
use std::time::{Duration, Instant};
use windows_sys::Win32::Foundation::{CloseHandle, HWND, LPARAM, RECT, WAIT_OBJECT_0};
use windows_sys::Win32::Graphics::Gdi::{EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO};
use windows_sys::Win32::System::Threading::{
    GetCurrentProcess, OpenProcess, PROCESS_QUERY_LIMITED_INFORMATION, PROCESS_TERMINATE,
    SYNCHRONIZATION_SYNCHRONIZE, TerminateProcess, WaitForSingleObject,
};
use windows_sys::Win32::UI::Shell::{ABM_GETSTATE, ABM_SETSTATE, ABS_ALWAYSONTOP, ABS_AUTOHIDE, APPBARDATA, SHAppBarMessage};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    EnumWindows, FindWindowW, GetClassNameW, HWND_BROADCAST, IsWindowVisible, PostMessageW,
    SPI_SETWORKAREA, SW_SHOWNA, ShowWindow, SystemParametersInfoW, WM_SETTINGCHANGE,
};

const TASKBAR_STATE_FILE: &str = "topbar-taskbar-state.txt";
const MODE_MASK: usize = ABS_ALWAYSONTOP as usize | ABS_AUTOHIDE as usize;
const SECONDARY_TRAY_CLASS: [u16; 22] = [
    b'S' as u16, b'h' as u16, b'e' as u16, b'l' as u16, b'l' as u16, b'_' as u16,
    b'S' as u16, b'e' as u16, b'c' as u16, b'o' as u16, b'n' as u16, b'd' as u16,
    b'a' as u16, b'r' as u16, b'y' as u16, b'T' as u16, b'r' as u16, b'a' as u16,
    b'y' as u16, b'W' as u16, b'n' as u16, b'd' as u16,
];

/// Parses `%APPDATA%\topbar-taskbar-state.txt`, accepting only valid `ABM_GETSTATE` mode bits (`0..=3`).
pub(crate) fn parse_saved_taskbar_state(raw: &str) -> Option<usize> {
    let v = raw.trim().parse::<usize>().ok()?;
    (v & !MODE_MASK == 0).then_some(v)
}

fn mode_bits(state: usize) -> usize {
    state & MODE_MASK
}

fn taskbar_state_path() -> Option<PathBuf> {
    let appdata = std::env::var_os("APPDATA")?;
    (!appdata.is_empty()).then(|| PathBuf::from(appdata).join(TASKBAR_STATE_FILE))
}

fn native_trays() -> Vec<HWND> {
    unsafe extern "system" fn collect_secondary(h: HWND, lp: LPARAM) -> windows_sys::core::BOOL {
        let mut buf = [0u16; 32];
        let n = unsafe { GetClassNameW(h, buf.as_mut_ptr(), buf.len() as i32) };
        if n as usize == SECONDARY_TRAY_CLASS.len() && buf[..n as usize] == SECONDARY_TRAY_CLASS {
            unsafe { (&mut *(lp as *mut Vec<HWND>)).push(h) };
        }
        1
    }
    let mut out = Vec::new();
    unsafe {
        let primary = FindWindowW(wide("Shell_TrayWnd").as_ptr(), std::ptr::null());
        if !primary.is_null() {
            out.push(primary);
        }
        EnumWindows(Some(collect_secondary), &mut out as *mut Vec<HWND> as LPARAM);
    }
    out
}

fn taskbar_appbar_msg(hwnd: HWND, msg: u32, lparam: isize) -> usize {
    let mut ab: APPBARDATA = unsafe { std::mem::zeroed() };
    ab.cbSize = size_of::<APPBARDATA>() as u32;
    ab.hWnd = hwnd;
    ab.lParam = lparam;
    unsafe { SHAppBarMessage(msg, &mut ab) as usize }
}

/// Resets monitor work areas to full monitor bounds before revealing native taskbars so any stale
/// strip left by a crashed `topbar.exe` is cleared (Explorer re-reserves its own strip on show).
fn restore_monitor_work_areas() {
    unsafe extern "system" fn collect_mon(h: HMONITOR, _: HDC, _: *mut RECT, lp: LPARAM) -> windows_sys::core::BOOL {
        let mut mi: MONITORINFO = unsafe { std::mem::zeroed() };
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        if unsafe { GetMonitorInfoW(h, &mut mi) } != 0 {
            let cur = mi.rcWork;
            let full = mi.rcMonitor;
            if (cur.left, cur.top, cur.right, cur.bottom) != (full.left, full.top, full.right, full.bottom) {
                unsafe { (&mut *(lp as *mut Vec<RECT>)).push(full) };
            }
        }
        1
    }
    let mut rects = Vec::new();
    unsafe {
        EnumDisplayMonitors(std::ptr::null_mut(), std::ptr::null(), Some(collect_mon), &mut rects as *mut Vec<RECT> as LPARAM);
        if !rects.is_empty() {
            for mut r in rects {
                SystemParametersInfoW(SPI_SETWORKAREA, 0, (&mut r as *mut RECT).cast(), 0);
            }
            PostMessageW(HWND_BROADCAST, WM_SETTINGCHANGE, SPI_SETWORKAREA as usize, 0);
        }
    }
}

/// Pure conditional restore used in `replace=false` and fallback modes: applies work-area/state restore,
/// reveals taskbars, and deletes the backup only when a valid `topbar` backup exists and verification succeeds.
pub(crate) fn restore_from_backup_with(
    raw: Option<&str>,
    apply_and_verify: impl FnOnce(usize) -> bool,
    show: impl FnOnce(),
    remove_backup: impl FnOnce(),
) -> bool {
    let Some(saved) = raw.and_then(parse_saved_taskbar_state) else { return false };
    if apply_and_verify(saved) {
        show();
        remove_backup();
        true
    } else {
        false
    }
}

fn restore_backup_on_trays(trays: &[HWND]) -> bool {
    let Some(path) = taskbar_state_path() else { return false };
    let Ok(raw) = winrust_common::user_fs::run(|| std::fs::read_to_string(&path)) else { return false };
    if parse_saved_taskbar_state(&raw).is_none() {
        log(&format!("taskbar state backup invalid (ignored): {}", raw.trim()));
        return false;
    }
    let Some(&primary) = trays.first() else { return false };
    restore_from_backup_with(
        Some(&raw),
        |saved| {
            restore_monitor_work_areas();
            for &hwnd in trays {
                taskbar_appbar_msg(hwnd, ABM_SETSTATE, saved as isize);
            }
            let after = taskbar_appbar_msg(primary, ABM_GETSTATE, 0);
            let ok = mode_bits(after) == mode_bits(saved);
            log(&format!("taskbar state restore from backup: saved={saved} actual={after} ok={ok}"));
            ok
        },
        || {
            for &hwnd in trays {
                unsafe { ShowWindow(hwnd, SW_SHOWNA) };
            }
        },
        || {
            if let Err(e) = winrust_common::user_fs::remove_file(&path) {
                log(&format!("taskbar state backup remove failed: {e}"));
            }
        },
    )
}

/// Restores and reveals native taskbars in `replace=false` mode ONLY if `topbar` left a valid
/// `%APPDATA%\topbar-taskbar-state.txt` backup (preserves third-party taskbars and intentional auto-hide).
pub(crate) fn restore_native_taskbars_if_topbar_backup() -> bool {
    let trays = native_trays();
    restore_backup_on_trays(&trays)
}

/// Reveals native Windows taskbars and restores `topbar`'s saved auto-hide mode when a valid backup exists.
pub(crate) fn show_native_taskbars() {
    let trays = native_trays();
    if !restore_backup_on_trays(&trays) {
        for hwnd in trays {
            unsafe { ShowWindow(hwnd, SW_SHOWNA) };
        }
    }
}

fn terminate_verified_desktop(pid: u32, expected: &[PathBuf], mine: &ProcessIdentity) -> Option<bool> {
    let rights = PROCESS_QUERY_LIMITED_INFORMATION | PROCESS_TERMINATE | SYNCHRONIZATION_SYNCHRONIZE;
    let h = unsafe { OpenProcess(rights, 0, pid) };
    if h.is_null() {
        return None;
    }
    let res = (|| {
        let target = read_process_identity(h, true);
        if !should_terminate_desktop(mine, &target, expected) {
            return None;
        }
        if unsafe { TerminateProcess(h, 1) } == 0 {
            log(&format!("rs-desktop pid={pid} TerminateProcess failed"));
            return Some(false);
        }
        let waited = unsafe { WaitForSingleObject(h, 2_000) };
        let exited = waited == WAIT_OBJECT_0;
        if !exited {
            log(&format!("rs-desktop pid={pid} termination unconfirmed (wait={waited:#x})"));
        }
        Some(exited)
    })();
    unsafe { CloseHandle(h) };
    res
}

/// Ends only WinRust's `rust-explorer.exe --desktop` in the current session and user SID, verifying
/// all identity metadata on the exact termination handle and confirming process exit.
pub(crate) fn stop_rs_desktop() -> bool {
    let mine = read_process_identity(unsafe { GetCurrentProcess() }, false);
    if mine.session_id.is_none() || mine.user_sid.is_none() {
        log("rs-desktop stop skipped: current session/SID unavailable");
        return false;
    }
    let expected = expected_rust_explorer_paths();
    let (mut matched, mut confirmed) = (0usize, 0usize);
    for pid in winrust_common::proc::pids("rust-explorer.exe") {
        if let Some(exited) = terminate_verified_desktop(pid, &expected, &mine) {
            matched += 1;
            if exited { confirmed += 1; }
        }
    }
    let mut window_gone = true;
    if matched > 0 {
        let dl = Instant::now() + Duration::from_secs(2);
        while !desktop_window().is_null() && Instant::now() < dl {
            thread::sleep(Duration::from_millis(50));
        }
        window_gone = desktop_window().is_null();
        log(&format!("rs-desktop stop -> matched={matched} terminated={confirmed} window_gone={window_gone}"));
    }
    confirmed == matched && window_gone && desktop_window().is_null()
}

pub(crate) fn native_tray_visible() -> bool {
    unsafe {
        let tray = FindWindowW(wide("Shell_TrayWnd").as_ptr(), std::ptr::null());
        !tray.is_null() && IsWindowVisible(tray) != 0
    }
}

/// Waits up to `timeout` for Explorer to own `GetShellWindow()` and expose a visible native taskbar.
pub(crate) fn wait_for_explorer_shell_and_tray(timeout: Duration) -> bool {
    let dl = Instant::now() + timeout;
    loop {
        if winrust_common::settings::explorer_shell() {
            show_native_taskbars();
            if native_tray_visible() { return true; }
        }
        if Instant::now() >= dl { return false; }
        thread::sleep(Duration::from_millis(150));
    }
}

/// Starts Explorer as the shell when needed, stopping the verified `rust-explorer.exe --desktop` first
/// so its `Progman` window does not make Explorer launch as a plain folder host.
pub(crate) fn recover_explorer_shell() -> bool {
    if winrust_common::settings::explorer_shell() {
        show_native_taskbars();
        return native_tray_visible();
    }
    let desk_ok = stop_rs_desktop();
    if !desk_ok {
        log("explorer fallback proceeding after unconfirmed rs-desktop termination");
    }
    start_shell_explorer();
    let shell_ready = wait_for_explorer_shell_and_tray(Duration::from_secs(10));
    log(&format!("explorer shell recovery desktop_stopped={desk_ok} shell_ready={shell_ready}"));
    shell_ready
}

pub(crate) fn recovery_label(confirmed: bool) -> &'static str {
    if confirmed { "explorer shell restored" } else { "explorer shell recovery unconfirmed" }
}

#[cfg(test)]
#[path = "desktop_restore_tests.rs"]
mod tests;
