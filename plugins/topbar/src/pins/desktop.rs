//! An app's shortcut on the desktop, and the Properties window of a file.

use super::*;
use windows::Win32::UI::Shell::{FOLDERID_Desktop, KF_FLAG_DEFAULT, SHGetKnownFolderPath};

/// A name in `dir` no file has yet: "Notes.lnk", then "Notes (2).lnk".
fn free_name(dir: &std::path::Path, name: &str) -> PathBuf {
    (1..).map(|n| dir.join(if n == 1 { format!("{name}.lnk") } else { format!("{name} ({n}).lnk") })).find(|p| !p.exists()).unwrap_or_default()
}

/// Puts a shortcut to `path` (a shortcut, a program, or an app of the Apps folder) named `name` on the desktop.
pub(crate) unsafe fn put_on_desktop(path: &str, name: &str) -> bool {
    let Ok(p) = SHGetKnownFolderPath(&FOLDERID_Desktop, KF_FLAG_DEFAULT, None) else { return false };
    let dir = p.to_string().map(PathBuf::from).unwrap_or_default();
    windows::Win32::System::Com::CoTaskMemFree(Some(p.0 as *const _));
    dir.is_dir() && shortcut_in(&dir, path, name)
}

unsafe fn shortcut_in(dir: &std::path::Path, path: &str, name: &str) -> bool {
    let stem = std::path::Path::new(path).file_stem().unwrap_or_default().to_string_lossy();
    let file = free_name(dir, &store::file_name_of(if name.trim().is_empty() { &stem } else { name }));
    if let Some(id) = path.strip_prefix(r"shell:AppsFolder\") {
        return store::link_to(id, &file);
    }
    if path.to_lowercase().ends_with(".lnk") {
        return std::fs::copy(path, &file).is_ok();
    }
    (|| -> Option<()> {
        let sl: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        sl.SetPath(PCWSTR(wide(path).as_ptr())).ok()?;
        sl.cast::<IPersistFile>().ok()?.Save(PCWSTR(wide(&file.to_string_lossy()).as_ptr()), true).ok()
    })().is_some()
}

/// The Properties window of the file at `path`.
pub(crate) unsafe fn properties(path: &str) {
    use windows_sys::Win32::UI::Shell::{SEE_MASK_INVOKEIDLIST, SHELLEXECUTEINFOW, ShellExecuteExW};
    let (verb, file) = (wide("properties"), wide(path));
    let mut i: SHELLEXECUTEINFOW = zeroed();
    i.cbSize = size_of::<SHELLEXECUTEINFOW>() as u32;
    i.fMask = SEE_MASK_INVOKEIDLIST;
    (i.lpVerb, i.lpFile, i.nShow) = (verb.as_ptr(), file.as_ptr(), SW_SHOW);
    ShellExecuteExW(&mut i);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_shortcut_never_replaces_another() {
        let dir = std::env::temp_dir().join(format!("winrust-desktop-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        unsafe {
            let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED);
            let exe = r"C:\Windows\System32\notepad.exe";
            assert!(shortcut_in(&dir, exe, "Notes: mine"));
            let first = dir.join("Notes_ mine.lnk");
            assert_eq!(lnk_target(&wide(&first.to_string_lossy())), exe.to_lowercase());
            let copy = first.to_string_lossy().to_string();
            assert!(shortcut_in(&dir, &copy, "Notes: mine"));
            assert!(dir.join("Notes_ mine (2).lnk").exists());
            assert!(shortcut_in(&dir, exe, "")); // no name: the file's
            assert!(dir.join("notepad.lnk").exists());
        }
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
