//! Event-driven Win32 process/registry wait primitives with RAII handles.
//!
//! Trade-off (UIPI / elevation): `rs-shell` runs non-elevated while `topbar.exe` may run elevated (`HighestAvailable`).
//! `OpenProcess(SYNCHRONIZE)` on an elevated process returns `ERROR_ACCESS_DENIED`; in that case we fall back to bounded
//! polling (1 s in shell mode, 3 s in overlay mode) while still waiting instantaneously on every accessible handle
//! (such as `rust-explorer --desktop`, which always runs with the user token).

pub(crate) mod overlay;
pub(crate) mod plan;
pub(crate) use overlay::{OverlayWake, OverlayWatch};

use crate::shell::{log, wide};
use plan::{TargetState, WaitOutcome, decode_wait, failed_wait_sleep_ms};
use std::{ffi::c_void, ptr, thread, time::Duration};
use windows_sys::Win32::{
    Foundation::{CloseHandle, GetLastError, HANDLE, HWND, INVALID_HANDLE_VALUE},
    System::{
        Registry::{
            HKEY, HKEY_CURRENT_USER, KEY_NOTIFY, REG_NOTIFY_CHANGE_LAST_SET, REG_NOTIFY_CHANGE_NAME,
            REG_NOTIFY_THREAD_AGNOSTIC, RegCloseKey, RegNotifyChangeKeyValue, RegOpenKeyExW,
        },
        Threading::{CreateEventW, OpenProcess, PROCESS_SYNCHRONIZE, ResetEvent, WaitForMultipleObjects},
    },
    UI::{
        Accessibility::{HWINEVENTHOOK, SetWinEventHook, UnhookWinEvent, WINEVENTPROC},
        WindowsAndMessaging::{GetWindowThreadProcessId, IsWindow, WINEVENT_OUTOFCONTEXT},
    },
};

/// Owned Win32 kernel `HANDLE` closed automatically on `Drop`.
pub(crate) struct OwnedHandle(HANDLE);

impl OwnedHandle {
    pub(crate) fn new(h: HANDLE) -> Option<Self> {
        (!h.is_null() && h != INVALID_HANDLE_VALUE).then_some(Self(h))
    }

    pub(crate) fn raw(&self) -> HANDLE {
        self.0
    }
}

impl Drop for OwnedHandle {
    fn drop(&mut self) {
        if !self.0.is_null() && self.0 != INVALID_HANDLE_VALUE {
            unsafe { CloseHandle(self.0) };
        }
    }
}

/// Owned `HWINEVENTHOOK` released with `UnhookWinEvent` on `Drop`.
pub(crate) struct WinEventHook(HWINEVENTHOOK);

impl WinEventHook {
    pub(crate) fn install(min: u32, max: u32, cb: WINEVENTPROC) -> Option<Self> {
        let h = unsafe { SetWinEventHook(min, max, ptr::null_mut(), cb, 0, 0, WINEVENT_OUTOFCONTEXT) };
        (!h.is_null()).then_some(Self(h))
    }
}

impl Drop for WinEventHook {
    fn drop(&mut self) {
        if !self.0.is_null() {
            unsafe { UnhookWinEvent(self.0) };
        }
    }
}

/// Manual-reset event always placed at index 0 of `WaitForMultipleObjects` so `nCount` is never 0.
pub(crate) struct StopEvent(OwnedHandle);

impl StopEvent {
    pub(crate) fn new() -> Option<Self> {
        let h = unsafe { CreateEventW(ptr::null(), 1, 0, ptr::null()) };
        OwnedHandle::new(h).map(Self)
    }

    pub(crate) fn raw(&self) -> HANDLE {
        self.0.raw()
    }
}

/// Watched process handle keyed by PID.
pub(crate) struct ProcHandle {
    pub(crate) pid: u32,
    handle: OwnedHandle,
}

impl ProcHandle {
    pub(crate) fn raw(&self) -> HANDLE {
        self.handle.raw()
    }
}

/// Opens a `SYNCHRONIZE` handle for the process owning `hwnd`, revalidating `GetWindowThreadProcessId` after
/// `OpenProcess` to guard against PID reuse between lookup and open.
pub(crate) fn open_window_process(hwnd: HWND) -> Option<ProcHandle> {
    if hwnd.is_null() {
        return None;
    }
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    if pid == 0 {
        return None;
    }
    let handle = OwnedHandle::new(unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, pid) })?;
    // Revalidate that `hwnd` still belongs to the same PID (protects against PID reuse).
    let mut pid2 = 0u32;
    let alive = unsafe { IsWindow(hwnd) != 0 };
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid2) };
    if !alive || pid2 != pid {
        return None;
    }
    Some(ProcHandle { pid, handle })
}

/// Opens a `SYNCHRONIZE` handle for a known PID (e.g. `ShellAppRuntime.exe`).
pub(crate) fn open_pid(pid: u32) -> Option<ProcHandle> {
    if pid == 0 {
        return None;
    }
    let handle = OwnedHandle::new(unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, pid) })?;
    Some(ProcHandle { pid, handle })
}

/// Refreshes a cached process handle for `hwnd` and reports the resulting `TargetState`.
pub(crate) fn sync_window_handle(slot: &mut Option<ProcHandle>, hwnd: HWND) -> TargetState {
    if hwnd.is_null() {
        *slot = None;
        return TargetState::Missing;
    }
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    if pid == 0 {
        *slot = None;
        return TargetState::Missing;
    }
    if slot.as_ref().is_some_and(|p| p.pid == pid) {
        return TargetState::Handle;
    }
    *slot = open_window_process(hwnd);
    if slot.is_some() { TargetState::Handle } else { TargetState::Fallback }
}

/// Refreshes a cached `SYNCHRONIZE` handle for `ShellAppRuntime.exe` in the current session.
pub(crate) fn sync_runtime_handle(slot: &mut Option<ProcHandle>) -> TargetState {
    if slot.is_some() {
        return TargetState::Handle;
    }
    let Some(pid) = winrust_common::proc::pids(crate::runtime::RUNTIME_EXE)
        .into_iter()
        .find(|&p| crate::autostart::same_session(p))
    else {
        return TargetState::Missing;
    };
    *slot = open_pid(pid);
    if slot.is_some() { TargetState::Handle } else { TargetState::Fallback }
}

/// Watches `HKCU\Software\WinRust\NightLight` (or falls back to `HKCU\Software\WinRust` with subtree if the
/// NightLight subkey does not exist yet). Never creates any registry key.
pub(crate) struct RegWatch {
    key: HKEY,
    event: OwnedHandle,
    subtree: bool,
}

impl RegWatch {
    pub(crate) fn open_night_light() -> Option<Self> {
        let (key, subtree) = open_key_notify(r"Software\WinRust\NightLight")
            .map(|k| (k, false))
            .or_else(|| open_key_notify(r"Software\WinRust").map(|k| (k, true)))?;
        let event = match OwnedHandle::new(unsafe { CreateEventW(ptr::null(), 1, 0, ptr::null()) }) {
            Some(e) => e,
            None => {
                unsafe { RegCloseKey(key) };
                return None;
            }
        };
        let w = Self { key, event, subtree };
        if !w.arm() {
            return None;
        }
        Some(w)
    }

    pub(crate) fn raw(&self) -> HANDLE {
        self.event.raw()
    }

    /// Rearms the one-shot notification after a signal.
    pub(crate) fn arm(&self) -> bool {
        unsafe {
            let _ = ResetEvent(self.event.raw());
            let flags = REG_NOTIFY_CHANGE_LAST_SET | REG_NOTIFY_CHANGE_NAME | REG_NOTIFY_THREAD_AGNOSTIC;
            RegNotifyChangeKeyValue(self.key, i32::from(self.subtree), flags, self.event.raw(), 1) == 0
        }
    }
}

impl Drop for RegWatch {
    fn drop(&mut self) {
        if !self.key.is_null() {
            unsafe { RegCloseKey(self.key) };
        }
    }
}

fn open_key_notify(subkey: &str) -> Option<HKEY> {
    let mut h: HKEY = ptr::null_mut();
    let rc = unsafe { RegOpenKeyExW(HKEY_CURRENT_USER, wide(subkey).as_ptr(), 0, KEY_NOTIFY, &mut h) };
    (rc == 0 && !h.is_null()).then_some(h)
}

/// Waits on `stop` (index 0) plus up to 7 `extra` handles (indices 1..).
/// On `WAIT_FAILED` (or missing `stop`), logs the error and sleeps a bounded fallback so it never busy-loops.
pub(crate) fn wait_handles(stop: Option<&StopEvent>, extra: &[HANDLE], timeout_ms: u32) -> WaitOutcome {
    let Some(stop) = stop else {
        thread::sleep(Duration::from_millis(u64::from(failed_wait_sleep_ms(timeout_ms))));
        return WaitOutcome::Failed;
    };
    let mut handles: [*mut c_void; 8] = [ptr::null_mut(); 8];
    handles[0] = stop.raw();
    let mut count = 1usize;
    for &h in extra {
        if !h.is_null() && h != INVALID_HANDLE_VALUE && count < handles.len() {
            handles[count] = h;
            count += 1;
        }
    }
    let raw = unsafe { WaitForMultipleObjects(count as u32, handles.as_ptr(), 0, timeout_ms) };
    let outcome = decode_wait(raw, count);
    if outcome == WaitOutcome::Failed {
        let err = unsafe { GetLastError() };
        log(&format!("watch: WaitForMultipleObjects failed (err={err}, count={count})"));
        thread::sleep(Duration::from_millis(u64::from(failed_wait_sleep_ms(timeout_ms))));
    }
    outcome
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::System::Threading::SetEvent;

    #[test]
    fn wait_with_no_process_handles_times_out_cleanly_without_busy_loop() {
        let stop = StopEvent::new().expect("CreateEventW");
        assert_eq!(wait_handles(Some(&stop), &[], 15), WaitOutcome::Timeout);
    }

    #[test]
    fn wait_wakes_immediately_when_event_signals() {
        let stop = StopEvent::new().expect("CreateEventW");
        unsafe { SetEvent(stop.raw()) };
        assert_eq!(wait_handles(Some(&stop), &[], 5_000), WaitOutcome::Signaled(0));
    }

    #[test]
    fn wait_without_stop_event_backs_off_instead_of_spinning() {
        let t = std::time::Instant::now();
        assert_eq!(wait_handles(None, &[], 100), WaitOutcome::Failed);
        assert!(t.elapsed() >= Duration::from_millis(80));
    }
}
