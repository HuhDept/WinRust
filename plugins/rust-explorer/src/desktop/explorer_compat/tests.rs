use super::*;
use std::{os::windows::io::AsRawHandle, time::{Duration, Instant}};
use windows_sys::Win32::{
    Foundation::{CloseHandle, HWND, LPARAM, WAIT_OBJECT_0},
    System::Threading::{OpenProcess, WaitForSingleObject, PROCESS_SYNCHRONIZE},
    UI::WindowsAndMessaging::{EnumWindows, GetWindowThreadProcessId},
};

struct Folder(PathBuf);
impl Folder {
    fn new(name: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("wr-explorer-compat-{name}-{}", std::process::id()));
        std::fs::create_dir_all(&folder).unwrap();
        Self(folder)
    }
}
impl Drop for Folder {
    fn drop(&mut self) { let _ = std::fs::remove_dir_all(&self.0); }
}

#[test]
fn explorer_compat_only_starts_for_desktop_mode() {
    assert!(start_with(false, || panic!("folder and Recycle Bin modes must not start a helper")).unwrap().is_none());
    assert!(start_with(true, || Err(io::Error::other("attempted desktop start"))).is_err());
}

#[test]
fn explorer_compat_refuses_a_modified_cached_image() {
    let folder = Folder::new("image");
    let path = folder.0.join("compat-test.exe");
    std::fs::write(&path, b"not our helper").unwrap();
    assert!(image_at(&folder.0, "compat-test.exe").is_err());
    assert_eq!(std::fs::read(path).unwrap(), b"not our helper");
}

#[test]
fn explorer_compat_child_is_windowless_and_exits_when_the_pipe_closes() {
    let folder = Folder::new("lifetime");
    // Do not use explorer.exe in tests: even a short-lived marker could release MSI Center's live startup wait.
    let mut child = spawn_at(&folder.0, "compat-test.exe").unwrap();
    std::thread::sleep(Duration::from_millis(150));
    assert!(child.child.try_wait().unwrap().is_none());
    let pid = child.child.id();
    assert!(winrust_common::proc::pids("compat-test.exe").contains(&pid));
    unsafe extern "system" fn no_window(window: HWND, param: LPARAM) -> i32 {
        let data = unsafe { &mut *(param as *mut (u32, bool)) };
        let mut owner = 0;
        unsafe { GetWindowThreadProcessId(window, &mut owner); }
        if owner == data.0 { data.1 = false; }
        1
    }
    let mut data = (pid, true);
    unsafe { EnumWindows(Some(no_window), (&raw mut data) as LPARAM); }
    assert!(data.1, "the compatibility child must create no top-level windows");
    assert!(OpenOptions::new().write(true).open(folder.0.join("compat-test.exe")).is_err());
    drop(child.child.stdin.take());
    assert_eq!(unsafe { WaitForSingleObject(child.child.as_raw_handle() as _, 5000) }, WAIT_OBJECT_0);
    assert!(child.child.wait().unwrap().success());
}

const PARENT: &str = "WINRUST_COMPAT_TEST_PARENT";

#[test]
fn explorer_compat_test_parent() {
    let Some(folder) = std::env::var_os(PARENT) else { return };
    let folder = PathBuf::from(folder);
    let child = spawn_at(&folder, "compat-test.exe").unwrap();
    std::fs::write(folder.join("pid.txt"), child.child.id().to_string()).unwrap();
    let _ = std::io::copy(&mut std::io::stdin().lock(), &mut std::io::sink());
    drop(child);
}

#[test]
fn explorer_compat_child_also_exits_when_its_parent_is_terminated() {
    let folder = Folder::new("parent-death");
    let mut parent = Command::new(std::env::current_exe().unwrap())
        .args(["--exact", "desktop::explorer_compat::tests::explorer_compat_test_parent", "--nocapture"])
        .env(PARENT, &folder.0).stdin(Stdio::piped()).stdout(Stdio::piped()).stderr(Stdio::piped())
        .creation_flags(0x0800_0000).spawn().unwrap();
    let deadline = Instant::now() + Duration::from_secs(30);
    let pid = loop {
        if let Some(status) = parent.try_wait().unwrap() {
            let output = parent.wait_with_output().unwrap();
            panic!("test parent exited {status}: {}\n{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
        }
        if let Ok(text) = std::fs::read_to_string(folder.0.join("pid.txt"))
            && let Ok(pid) = text.parse::<u32>() { break pid; }
        if Instant::now() >= deadline {
            let _ = parent.kill();
            let output = parent.wait_with_output().unwrap();
            panic!("test parent did not report its child: {}\n{}", String::from_utf8_lossy(&output.stdout), String::from_utf8_lossy(&output.stderr));
        }
        std::thread::sleep(Duration::from_millis(20));
    };
    let process = unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, pid) };
    let _ = parent.kill(); let _ = parent.wait();
    assert!(!process.is_null());
    let result = unsafe { WaitForSingleObject(process, 5000) };
    unsafe { CloseHandle(process); }
    assert_eq!(result, WAIT_OBJECT_0, "parent termination must close the pipe and release the idle child");
}
