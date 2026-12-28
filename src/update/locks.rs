use crate::*;


/// Process-wide lock so overlapping manual, scheduled and stage-2 apply runs never race on staging files or plugins.txt.
pub(crate) struct UpdateLock(HANDLE);

impl UpdateLock {
    pub(super) fn acquire() -> Option<Self> { Self::named(r"Global\WinRust-AutoUpdate") }

    /// None: another process holds `name`. The thread that holds it may take it again.
    pub(crate) fn named(name: &str) -> Option<Self> {
        use windows_sys::Win32::System::Threading::{CreateMutexW, WaitForSingleObject};
        let name = wide(name);
        let handle = unsafe { CreateMutexW(null(), 0, name.as_ptr()) };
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
