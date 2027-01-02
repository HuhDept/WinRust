//! Windows 10 NowPlayingSessionManager host.
//!
//! On Windows 10 without the shell broker started, `GlobalSystemMediaTransportControlsSessionManager::RequestAsync`
//! fails with `0x80040154` (REGDB_E_CLASSNOTREG): the `NowPlayingSessionManager` CLSID is a hosted class with no
//! LocalServer32, and nothing has called `CoRegisterClassObject` for it. An unelevated process that loads
//! `C:\Windows\System32\NPSM.dll` and registers the class stays alive and other processes can then create it.
//!
//! The registration must live in an unelevated helper: `topbar.exe` runs elevated, and a class object registered
//! from an elevated process is not reliably activatable by medium-integrity apps. So the bar spawns a long-lived
//! `topbar --npsm-host` copy with the desktop user's token (see `winrust_common::launch::session_user_args`),
//! exactly like the `--media-read` helper in `bridge.rs`, and the helper does the registration itself.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering::Relaxed};
use windows::core::{GUID, HRESULT, IUnknown, Interface};
use windows::Win32::System::Com::{
    CLSCTX_LOCAL_SERVER, COINIT_MULTITHREADED, CoCreateInstance, CoInitializeEx, CoRegisterClassObject, REGCLS_MULTIPLEUSE,
};
use windows_sys::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError};
use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LoadLibraryW};
use windows_sys::Win32::System::Threading::CreateMutexW;

const CLSID_NPSM: GUID = GUID::from_u128(0xBCBB9860_C012_4AD7_A938_6E337AE6ABA5);
const IID_I_CLASS_FACTORY: GUID = GUID::from_u128(0x00000001_0000_0000_C000_000000000046);
/// REGDB_E_CLASSNOTREG: the class is not registered (the only HRESULT that means "host it").
const CLASS_NOT_REG: i32 = 0x8004_0154u32 as i32;
const NPSM_DLL: &str = r"C:\Windows\System32\NPSM.dll";
const MUTEX_NAME: &str = r"Local\WinRust-NpsmHost";

type DllGetClassObject = unsafe extern "system" fn(*const GUID, *const GUID, *mut *mut c_void) -> HRESULT;

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// Windows 10 only: build 22000 and up is Windows 11 (which has the `NPSMSvc` service instead).
/// A build of 0 means the version probe failed, so do not host on an unknown OS.
const fn is_win10_build(build: u32) -> bool {
    build > 0 && build < 22000
}

/// Host only on Windows 10 when creating the class fails with REGDB_E_CLASSNOTREG.
/// Any other HRESULT (success, or a different failure) means the class is already reachable or unusable otherwise.
pub(crate) fn should_host(is_win10: bool, cocreate_hr: HRESULT) -> bool {
    is_win10 && cocreate_hr.0 == CLASS_NOT_REG
}

/// HRESULT of `CoCreateInstance(CLSID_NPSM, CLSCTX_LOCAL_SERVER)`, dropping the object when it succeeds.
fn probe_hr() -> HRESULT {
    unsafe {
        match CoCreateInstance::<_, IUnknown>(&CLSID_NPSM, None, CLSCTX_LOCAL_SERVER) {
            Ok(_unk) => HRESULT(0),
            Err(e) => e.code(),
        }
    }
}

/// Handles `topbar --npsm-host` without starting the bar: registers the class and stays alive for the session.
pub(crate) fn command_line(argv: &[String]) -> bool {
    if !argv.iter().skip(1).any(|a| a == "--npsm-host") {
        return false;
    }
    run_host();
    true
}

fn run_host() {
    unsafe {
        let mutex = CreateMutexW(std::ptr::null(), 0, wide(MUTEX_NAME).as_ptr());
        if mutex.is_null() || GetLastError() == ERROR_ALREADY_EXISTS {
            return; // a host is already running; a second launch is a no-op
        }
        let _mutex = mutex; // held until process exit; releasing it early would allow a duplicate host
        let _ = CoInitializeEx(None, COINIT_MULTITHREADED);
        // Re-check in the helper itself: another host (or the shell broker) may have registered the class
        // since the bar probed, and Windows 11 must never host.
        if !should_host(is_win10_build(winrust_common::windows_build()), probe_hr()) {
            return;
        }
        let dll = LoadLibraryW(wide(NPSM_DLL).as_ptr());
        if dll.is_null() {
            return;
        }
        let Some(proc_addr) = GetProcAddress(dll, b"DllGetClassObject\0".as_ptr()) else {
            return;
        };
        let get_class: DllGetClassObject = std::mem::transmute(proc_addr);
        let mut factory: *mut c_void = std::ptr::null_mut();
        if get_class(&CLSID_NPSM, &IID_I_CLASS_FACTORY, &mut factory).is_err() || factory.is_null() {
            return;
        }
        let unk = IUnknown::from_raw(factory);
        if CoRegisterClassObject(&CLSID_NPSM, &unk, CLSCTX_LOCAL_SERVER, REGCLS_MULTIPLEUSE).is_err() {
            return;
        }
        // Stay alive for the session: the registration dies with the process. `unk` and the cookie
        // must outlive the loop, so nothing is revoked or dropped here.
        loop {
            std::thread::sleep(std::time::Duration::from_secs(60));
        }
    }
}

static STARTED: AtomicBool = AtomicBool::new(false);

/// Starts the unelevated `--npsm-host` helper once, when on Windows 10 and the class is not yet registered.
/// No-op on Windows 11, when the class already creates, or when called again.
pub(crate) fn ensure_started() {
    if STARTED.swap(true, Relaxed) {
        return;
    }
    if !is_win10_build(winrust_common::windows_build()) {
        return;
    }
    if !should_host(true, probe_hr()) {
        return;
    }
    let Ok(exe) = std::env::current_exe() else { return };
    // From an elevated bar this uses the session user's non-elevated token (no `runas` fallback that
    // would keep the elevating account); from a non-elevated bar it is a plain spawn of the same binary.
    winrust_common::launch::session_user_args(&exe, &["--npsm-host"]);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn should_host_only_for_win10_class_not_reg() {
        assert!(should_host(true, HRESULT(CLASS_NOT_REG)));
        assert!(!should_host(false, HRESULT(CLASS_NOT_REG))); // Windows 11: NPSMSvc handles it
        assert!(!should_host(true, HRESULT(0))); // S_OK: already registered
        assert!(!should_host(true, HRESULT(0x8000_4005u32 as i32))); // E_FAIL: some other failure
        assert!(!should_host(true, HRESULT(0x8004_0100u32 as i32))); // CO_E_NOTINITIALIZED, not class-not-reg
        assert!(!should_host(false, HRESULT(0)));
    }

    #[test]
    fn is_win10_build_boundaries() {
        assert!(is_win10_build(10240));
        assert!(is_win10_build(19045)); // Windows 10 22H2
        assert!(!is_win10_build(22000)); // first Windows 11 build
        assert!(!is_win10_build(26100));
        assert!(!is_win10_build(0)); // version probe failed: do not host
    }
}
