//! Lightweight installed-program inventory stamps. Read-only, with no registry values or icon I/O.

use crate::sys::wide;
use std::ptr::null_mut;
use windows_sys::Win32::{
    Foundation::*,
    System::Registry::{HKEY, HKEY_CURRENT_USER, HKEY_LOCAL_MACHINE},
};

pub(super) const UNINSTALL_ROOTS: [(HKEY, &str); 3] = [
    (HKEY_LOCAL_MACHINE, r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall"),
    (HKEY_LOCAL_MACHINE, r"SOFTWARE\WOW6432Node\Microsoft\Windows\CurrentVersion\Uninstall"),
    (HKEY_CURRENT_USER, r"SOFTWARE\Microsoft\Windows\CurrentVersion\Uninstall"),
];

/// An inventory stamp reads only the entry names and registry last-write times, not their values or icons.
/// This also catches a changed UninstallString in an existing key. Missing roots are valid; other errors
/// must not erase the previous list.
pub(super) type Stamp = [Vec<(String, u64)>; 3];

pub(super) fn inventory_stamp() -> Option<Stamp> {
    use windows_sys::Win32::System::Registry::{KEY_READ, RegCloseKey, RegEnumKeyExW, RegOpenKeyExW};
    let mut stamp: Stamp = Default::default();
    for (i, (root, path)) in UNINSTALL_ROOTS.into_iter().enumerate() {
        let mut key = null_mut();
        match unsafe { RegOpenKeyExW(root, wide(path).as_ptr(), 0, KEY_READ, &mut key) } {
            ERROR_SUCCESS => {},
            ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => continue,
            _ => return None,
        }
        // Close on every exit, including an enumeration error or a disappearing key.
        struct Key(HKEY);
        impl Drop for Key { fn drop(&mut self) { unsafe { RegCloseKey(self.0) }; } }
        let key = Key(key);
        for index in 0.. {
            let mut buf = [0u16; 256];
            let (mut len, mut time) = (buf.len() as u32, FILETIME::default());
            match unsafe { RegEnumKeyExW(key.0, index, buf.as_mut_ptr(), &mut len, null_mut(),
                null_mut(), null_mut(), &mut time) } {
                ERROR_NO_MORE_ITEMS => break,
                ERROR_SUCCESS => stamp[i].push((String::from_utf16_lossy(&buf[..len as usize]),
                    (u64::from(time.dwHighDateTime) << 32) | u64::from(time.dwLowDateTime))),
                _ => return None,
            }
        }
        stamp[i].sort_unstable();
    }
    Some(stamp)
}
