//! ITaskbarList sends synchronous messages to TaskbandHWND. Keep its receiver off
//! the painting thread so a busy bar cannot stall another app's UI in DeleteTab.
use super::*;
use crate::thumbs::thumbbar::Update;
use std::{sync::{Arc, mpsc::sync_channel}, time::Duration};

const PROP: *const u16 = windows_sys::core::w!("TaskbandHWND");
pub(super) const BORROWED: [u32; 4] = [SET_OVERLAY, THUMBBAR_ADD, THUMBBAR_UPDATE, THUMBBAR_SET_IMAGELIST];
pub(super) const DRAIN: u32 = WM_APP + 246;
type Inbox = Arc<Mutex<Vec<Update>>>;

thread_local! {
    static BAND: Cell<HWND> = const { Cell::new(null_mut()) }; // UI thread
    static TARGET: Cell<HWND> = const { Cell::new(null_mut()) }; // receiver thread
    // One shared inbox per host generation. Recreating Explorer must not
    // deliver a previous receiver's icons to the replacement UI.
    static INBOX: RefCell<Option<Inbox>> = const { RefCell::new(None) };
}

unsafe fn queue(host: HWND, band: HWND, update: Update) {
    INBOX.with_borrow(|slot| {
        let Some(inbox) = slot else { return };
        let mut pending = inbox.lock().unwrap_or_else(|e| e.into_inner());
        let wake = pending.is_empty();
        update.enqueue(&mut pending);
        // Post only a wakeup. No pointer or borrowed handle in the message.
        if wake && PostMessageW(host, DRAIN, band as WPARAM, 0) == 0 { pending.clear(); }
    });
}

pub(super) unsafe fn drain(host: HWND, band: HWND) {
    if band.is_null() || BAND.get() != band || GetPropW(host, PROP) != band { return; }
    let pending = INBOX.with_borrow(|slot| {
        let inbox = slot.as_ref()?;
        let mut queue = inbox.lock().unwrap_or_else(|e| e.into_inner());
        Some(std::mem::take(&mut *queue))
    });
    // Do not hold the queue lock while applying changes or repainting.
    if let Some(updates) = pending {
        for update in updates { update.apply(); }
    }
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
            if matches!(wp, 1 | 2) && IsWindow(lp as HWND) != 0 { PostMessageW(host, msg, wp, lp); }
            return 0;
        }
        if matches!(msg, progress::SET_VALUE | progress::SET_STATE) {
            if IsWindow(wp as HWND) != 0 { PostMessageW(host, msg, wp, lp); }
            return 0;
        }
        if BORROWED.contains(&msg) {
            if let Some(update) = Update::capture(wp as HWND, msg, lp) { queue(host, hwnd, update); }
            return 0;
        }
    }
    DefWindowProcW(hwnd, msg, wp, lp)
}

unsafe fn start(host: HWND, inbox: Inbox) -> Option<HWND> {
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
        INBOX.set(Some(inbox));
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
    let inbox = Inbox::default();
    if let Some(band) = start(host, inbox.clone()) {
        if SetPropW(host, PROP, band) != 0 {
            INBOX.set(Some(inbox));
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
        INBOX.set(None);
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
