//! Which folders are synced: those the installed cloud programs have registered, and only while the program runs. Without it the
//! states stand still, so there is no column, no mark and nothing to ask for.
use std::{ffi::c_void, path::Path, sync::OnceLock};
use windows_sys::{Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW}, w};
use winrust_common::reg;

/// Whether `dir` is synced now. The disk is only asked about registered folders: a network drive may take seconds to answer.
pub(super) fn synced(dir: &Path) -> bool { inside(&registered(), &super::key(&dir.join("x"))) && status(dir).is_some_and(runs) }

/// In lower case and with a backslash at the end.
fn registered() -> Vec<String> {
    const KEY: &str = r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Explorer\SyncRootManager";
    reg::subkeys(KEY).iter().flat_map(|k| reg::values(&format!(r"{KEY}\{k}\UserSyncRoots"))).filter_map(|(_, ty, v)| reg::text(ty, &v)).map(|p| root(&p)).collect()
}

fn root(path: &str) -> String { format!(r"{}\", path.trim_end_matches('\\').to_lowercase()) }

/// Whether the file `key` is in one of the folders `roots`.
fn inside(roots: &[String], key: &str) -> bool { roots.iter().any(|r| key.len() > r.len() && key.starts_with(r.as_str())) }

/// CF_SYNC_PROVIDER_STATUS: neither DISCONNECTED (it was closed) nor TERMINATED (it was killed).
fn runs(status: u32) -> bool { !matches!(status, 0 | 0xC000_0001) }

/// What Windows knows of the program that syncs `dir`; None = none does.
fn status(dir: &Path) -> Option<u32> {
    type Info = unsafe extern "system" fn(*const u16, i32, *mut c_void, u32, *mut u32) -> i32; // CfGetSyncRootInfoByPath
    static INFO: OnceLock<Option<Info>> = OnceLock::new();
    let info = (*INFO.get_or_init(|| unsafe {
        let dll = LoadLibraryExW(w!("cldapi.dll"), std::ptr::null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32); // not in every Windows 10
        if dll.is_null() { return None; }
        GetProcAddress(dll, c"CfGetSyncRootInfoByPath".as_ptr().cast()).map(|f| std::mem::transmute::<unsafe extern "system" fn() -> isize, Info>(f))
    }))?;
    let mut provider = [0u32; 257]; // CF_SYNC_ROOT_PROVIDER_INFO: the status, then its name and version, 256 characters each
    let ok = unsafe { info(crate::w(&dir.to_string_lossy()).as_ptr(), 2 /* CF_SYNC_ROOT_INFO_PROVIDER */, provider.as_mut_ptr().cast(), size_of_val(&provider) as u32, &mut 0) } >= 0;
    ok.then_some(provider[0])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_is_inside_a_synced_folder_has_a_state() {
        let roots = [root(r"C:\Users\Me\OneDrive"), root(r"D:\Dropbox\")];
        let inside = |roots: &[String], p: &str| inside(roots, &super::super::key(Path::new(p)));
        assert!(inside(&roots, r"c:\users\me\onedrive\a.txt") && inside(&roots, r"D:\Dropbox\b\c"));
        for p in [r"C:\Users\Me\OneDrive", r"C:\Users\Me\OneDrive - Work\a.txt", r"C:\Users\Me", r"D:\Dropbox"] { assert!(!inside(&roots, p), "{p}"); }
        assert!(!inside(&[], r"C:\a"));
    }

    #[test]
    fn a_folder_is_synced_only_while_its_program_runs() {
        assert!(!runs(0) && !runs(0xC000_0001)); // closed, killed
        assert!(runs(1) && runs(2) && runs(8)); // idle, busy, without a connection
        assert_eq!(status(&std::env::temp_dir()), None);
    }
}
