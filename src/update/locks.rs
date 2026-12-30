// Also a test target of its own (Cargo.toml), so nothing from the crate here.
use windows_sys::Win32::Foundation::{CloseHandle, HANDLE, WAIT_ABANDONED, WAIT_OBJECT_0};

/// Process-wide lock so overlapping manual, scheduled and stage-2 apply runs never race on staging files or plugins.txt.
pub(crate) struct UpdateLock(HANDLE);

impl UpdateLock {
    #[cfg_attr(test, allow(dead_code))]
    pub(crate) fn acquire() -> Option<Self> { Self::named(r"Global\WinRust-AutoUpdate") }

    /// None: another process holds `name`. The thread that holds it may take it again.
    pub(crate) fn named(name: &str) -> Option<Self> {
        use windows_sys::Win32::System::Threading::{CreateMutexW, WaitForSingleObject};
        let name: Vec<u16> = name.encode_utf16().chain([0]).collect();
        let handle = unsafe { CreateMutexW(std::ptr::null(), 0, name.as_ptr()) };
        if handle.is_null() {
            return None;
        }
        match unsafe { WaitForSingleObject(handle, 0) } {
            WAIT_OBJECT_0 | WAIT_ABANDONED => Some(Self(handle)),
            _ => {
                unsafe { CloseHandle(handle) };
                None
            }
        }
    }
}

impl Drop for UpdateLock {
    fn drop(&mut self) {
        use windows_sys::Win32::System::Threading::ReleaseMutex;
        unsafe {
            ReleaseMutex(self.0);
            CloseHandle(self.0);
        }
    }
}

/// The commands that install or remove programs, also without --yes: `update all` does not ask for it.
pub(crate) fn changes_programs(words: &[&str]) -> bool {
    matches!(words, ["install" | "update" | "uninstall" | "rollback", ..])
}

#[test]
fn update_all_is_locked_without_yes() {
    for w in [&["update", "all"][..], &["install", "topbar"], &["uninstall", "topbar"], &["rollback"]] { assert!(changes_programs(w), "{w:?}"); }
    for w in [&["list"][..], &["autoupdate", "apply"], &["try"], &[]] { assert!(!changes_programs(w), "{w:?}"); }
}

#[test]
fn a_named_lock_is_one_threads_at_a_time() {
    let name = format!("WinRust-lock-test-{}", std::process::id());
    let other = |n: String| std::thread::spawn(move || UpdateLock::named(&n).is_some()).join().unwrap();
    let held = UpdateLock::named(&name).unwrap();
    assert!(UpdateLock::named(&name).is_some());
    assert!(!other(name.clone()));
    drop(held);
    assert!(other(name));
}
