//! ITaskbarList sends synchronous messages to TaskbandHWND. Keep its receiver off
//! the painting thread so a busy bar cannot stall another app's UI in DeleteTab.
use super::*;
use std::{sync::mpsc::sync_channel, time::Duration};

const PROP: *const u16 = windows_sys::core::w!("TaskbandHWND");
const BORROWED: [u32; 4] = [SET_OVERLAY, THUMBBAR_ADD, THUMBBAR_UPDATE, THUMBBAR_SET_IMAGELIST];

thread_local! {
    static BAND: Cell<HWND> = const { Cell::new(null_mut()) }; // UI thread
    static TARGET: Cell<HWND> = const { Cell::new(null_mut()) }; // receiver thread
}

unsafe extern "system" fn band_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let host = TARGET.get();
    if msg == WM_DESTROY {
        PostQuitMessage(0);
        return 0;
    }
    if !host.is_null() && GetPropW(host, PROP) == hwnd {
        if msg == WM_CLOSE { return 0; } // only retire when the host detaches
        if msg == delivery::SHARED_DELIVERY && delivery::release(lp) { return 0; }
        if msg != 0 && msg == SH_MSG.get() {
            if matches!(wp, 1 | 2) { PostMessageW(host, msg, wp, lp); }
            return 0;
        }
        if matches!(msg, progress::SET_VALUE | progress::SET_STATE) {
            PostMessageW(host, msg, wp, lp);
            return 0;
        }
        if BORROWED.contains(&msg) {
            // Icons and shared blocks must be consumed before the caller releases
            // them. Never queue their handles. Allow incoming sends during the wait.
            let mut result = 0;
            SendMessageTimeoutW(host, msg, wp, lp, SMTO_ABORTIFHUNG | SMTO_ERRORONEXIT, 150, &mut result);
            return result as LRESULT;
        }
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}

unsafe fn start(host: HWND) -> Option<HWND> {
    let (tx, rx) = sync_channel(0);
    let (target, shell) = (host as usize, SH_MSG.get());
    #[cfg(test)]
    let desktop = windows_sys::Win32::System::StationsAndDesktops::GetThreadDesktop(
        windows_sys::Win32::System::Threading::GetCurrentThreadId()) as usize;
    if !crate::shared::spawn(move || unsafe {
        // The regression test runs on a private desktop, never the interactive one.
        #[cfg(test)]
        if windows_sys::Win32::System::StationsAndDesktops::SetThreadDesktop(desktop as _) == 0 { return; }
        let hi = GetModuleHandleW(null());
        let class = wide("WinRustTaskband");
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(band_proc), hInstance: hi, lpszClassName: class.as_ptr(), ..zeroed() });
        let band = CreateWindowExW(0, class.as_ptr(), null(), 0, 0, 0, 0, 0, HWND_MESSAGE, null_mut(), hi, null());
        if band.is_null() { return; }
        TARGET.set(target as HWND);
        SH_MSG.set(shell);
        for msg in BORROWED.into_iter().chain([shell, progress::SET_VALUE, progress::SET_STATE]) {
            if msg != 0 { ChangeWindowMessageFilterEx(band, msg, MSGFLT_ALLOW, null_mut()); }
        }
        if tx.send(band as usize).is_ok() {
            let mut m = zeroed();
            while winrust_common::msg::next(&mut m) { DispatchMessageW(&m); }
        }
        DestroyWindow(band);
    }) { return None; }
    // A late worker sees a disconnected channel and destroys its unpublished window.
    rx.recv_timeout(Duration::from_millis(500)).ok().map(|h| h as HWND)
}

pub(crate) unsafe fn install(host: HWND) {
    if host.is_null() { return; }
    if let Some(band) = start(host) {
        if SetPropW(host, PROP, band) != 0 {
            BAND.set(band);
            return;
        }
        PostMessageW(band, WM_CLOSE, 0, 0);
    }
    // Resource exhaustion: retain the old receiver instead of breaking HrInit.
    SetPropW(host, PROP, host);
}

pub(super) unsafe fn uninstall(host: HWND) {
    let band = BAND.get();
    if !band.is_null() && GetPropW(host, PROP) == band {
        BAND.set(null_mut());
        RemovePropW(host, PROP);
        PostMessageW(band, WM_CLOSE, 0, 0);
    }
}

// The two COM tests use different desktops but share the process-wide Shell_TrayWnd class.
#[cfg(test)]
pub(crate) static TRAY_TEST_LOCK: Mutex<()> = Mutex::new(());

#[cfg(test)]
#[path = "taskband_tests.rs"]
mod tests;
