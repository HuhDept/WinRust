//! The service behind the bar's network panel (plugins/net-watch). It runs as LocalService, never as SYSTEM: that account may
//! listen to the network events and may do little else, and what it could do beyond that is taken away here.
use crate::*;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{ERROR_SERVICE_DOES_NOT_EXIST, GetLastError};
use windows_sys::Win32::System::Services::*;
use winrust_common::netwatch::SERVICE;

const EXE: &str = "net-watch.exe";

pub(super) fn exe() -> PathBuf {
    bar_dir().join(EXE)
}

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// What the service manager starts: quoted, or a program in `C:\Program.exe` would run in its place.
fn command(exe: &Path, sid: &str) -> String {
    format!("\"{}\" {sid}", exe.display())
}

fn failed(what: &str) -> String {
    format!("{SERVICE}: {what}: {}", std::io::Error::last_os_error())
}

/// Puts the exe in place, makes the service for the signed-in user and starts it.
pub(super) fn install(src: &Path) -> Result<(), String> {
    let sid = task_sid();
    if !i18n::reg::valid_sid(&sid) {
        return Err(format!("{SERVICE}: no user"));
    }
    remove()?;
    put(src, &exe())?;
    unsafe {
        let scm = OpenSCManagerW(null(), null(), SC_MANAGER_CREATE_SERVICE);
        if scm.is_null() {
            return Err(failed("service manager"));
        }
        let s = CreateServiceW(
            scm, wide(SERVICE).as_ptr(), wide("WinRust Network Watch").as_ptr(), SERVICE_ALL_ACCESS, SERVICE_WIN32_OWN_PROCESS, SERVICE_AUTO_START, SERVICE_ERROR_IGNORE,
            wide(&command(&exe(), &sid)).as_ptr(), null(), null_mut(), null(), wide(r"NT AUTHORITY\LocalService").as_ptr(), null(),
        );
        let made = if s.is_null() { Err(failed("create")) } else { Ok(()) };
        let r = made.and_then(|_| limit(s)).and_then(|_| if StartServiceW(s, 0, null()) != 0 { Ok(()) } else { Err(failed("start")) });
        if !s.is_null() {
            CloseServiceHandle(s);
        }
        CloseServiceHandle(scm);
        r
    }
}

/// No privilege but the one every program has.
unsafe fn limit(s: SC_HANDLE) -> Result<(), String> {
    let mut only: Vec<u16> = "SeChangeNotifyPrivilege\0\0".encode_utf16().collect();
    let p = SERVICE_REQUIRED_PRIVILEGES_INFOW { pmszRequiredPrivileges: only.as_mut_ptr() };
    let mut text = wide("Tells the WinRust bar which programs use the network. Sends numbers only, and only while the panel is open.");
    let d = SERVICE_DESCRIPTIONW { lpDescription: text.as_mut_ptr() };
    unsafe {
        ChangeServiceConfig2W(s, SERVICE_CONFIG_DESCRIPTION, (&raw const d).cast());
        let sid = SERVICE_SID_INFO { dwServiceSidType: SERVICE_SID_TYPE_UNRESTRICTED }; // a restricted one gets no network events
        ChangeServiceConfig2W(s, SERVICE_CONFIG_SERVICE_SID_INFO, (&raw const sid).cast());
        if ChangeServiceConfig2W(s, SERVICE_CONFIG_REQUIRED_PRIVILEGES_INFO, (&raw const p).cast()) == 0 { Err(failed("privileges")) } else { Ok(()) }
    }
}

/// Stops and deletes the service. A service that is not there is no error.
pub(super) fn remove() -> Result<(), String> {
    unsafe {
        let scm = OpenSCManagerW(null(), null(), SC_MANAGER_CONNECT);
        if scm.is_null() {
            return Err(failed("service manager"));
        }
        let s = OpenServiceW(scm, wide(SERVICE).as_ptr(), SERVICE_STOP | SERVICE_QUERY_STATUS | 0x0001_0000); // DELETE
        let r = if s.is_null() {
            if GetLastError() == ERROR_SERVICE_DOES_NOT_EXIST { Ok(()) } else { Err(failed("open")) }
        } else {
            let mut st: SERVICE_STATUS = std::mem::zeroed();
            ControlService(s, SERVICE_CONTROL_STOP, &mut st);
            for _ in 0..50 {
                if QueryServiceStatus(s, &mut st) == 0 || st.dwCurrentState == SERVICE_STOPPED {
                    break;
                }
                std::thread::sleep(std::time::Duration::from_millis(100));
            }
            let gone = DeleteService(s) != 0;
            let r = if gone { Ok(()) } else { Err(failed("delete")) };
            CloseServiceHandle(s);
            r
        };
        CloseServiceHandle(scm);
        r
    }
}
