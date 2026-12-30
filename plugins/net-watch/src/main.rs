//! net-watch: a small Windows service that tells the bar which processes use the network. Windows gives these events only to
//! administrators and to services, so that the bar itself needs no administrator rights.
//!
//! It runs as LocalService without any privilege, listens to Windows only while the bar is connected, and never reads from
//! its pipe: there is nothing it could be asked to do. It tells numbers (common/src/netwatch.rs), no address, no name.
//! `net-watch.exe <SID>`: started by Windows' service manager; only this user may read the pipe.
#![windows_subsystem = "windows"]

mod events;
mod pipe;

use std::ptr::null_mut;
use std::sync::atomic::{AtomicPtr, Ordering::Relaxed};
use windows_sys::Win32::System::Services::*;
use winrust_common::netwatch::SERVICE;

static STATUS: AtomicPtr<core::ffi::c_void> = AtomicPtr::new(null_mut());

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn tell(state: u32, error: u32) {
    let s = SERVICE_STATUS {
        dwServiceType: SERVICE_WIN32_OWN_PROCESS,
        dwCurrentState: state,
        dwControlsAccepted: if state == SERVICE_RUNNING { SERVICE_ACCEPT_STOP | SERVICE_ACCEPT_SHUTDOWN } else { 0 },
        dwWin32ExitCode: error,
        dwServiceSpecificExitCode: 0,
        dwCheckPoint: 0,
        dwWaitHint: 3000,
    };
    unsafe { SetServiceStatus(STATUS.load(Relaxed), &s) };
}

unsafe extern "system" fn control(code: u32, _: u32, _: *mut core::ffi::c_void, _: *mut core::ffi::c_void) -> u32 {
    match code {
        SERVICE_CONTROL_STOP | SERVICE_CONTROL_SHUTDOWN => {
            tell(SERVICE_STOP_PENDING, 0);
            events::stop();
            tell(SERVICE_STOPPED, 0);
            std::process::exit(0) // the pipe waits for a client, and may do so for days
        }
        SERVICE_CONTROL_INTERROGATE => 0,
        _ => 120, // ERROR_CALL_NOT_IMPLEMENTED
    }
}

unsafe extern "system" fn run(_: u32, _: *mut *mut u16) {
    let h = unsafe { RegisterServiceCtrlHandlerExW(wide(SERVICE).as_ptr(), Some(control), std::ptr::null()) };
    if h.is_null() {
        return;
    }
    STATUS.store(h, Relaxed);
    events::stop(); // what a service that was killed left behind
    let sid = std::env::args().nth(1).unwrap_or_default();
    let error = match pipe::Pipe::new(&sid) {
        Ok(p) => {
            tell(SERVICE_RUNNING, 0);
            p.serve()
        }
        Err(e) => e,
    };
    tell(SERVICE_STOPPED, error);
}

fn main() {
    let mut name = wide(SERVICE);
    let table = [SERVICE_TABLE_ENTRYW { lpServiceName: name.as_mut_ptr(), lpServiceProc: Some(run) }, SERVICE_TABLE_ENTRYW { lpServiceName: null_mut(), lpServiceProc: None }];
    // started by hand it fails at once: there is nothing to see
    unsafe { StartServiceCtrlDispatcherW(table.as_ptr()) };
}
