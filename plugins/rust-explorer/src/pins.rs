//! Rust Explorer's ordered Quick access list, independent of the Windows Shell's pins.
use std::{fs, io::{self, Write}, path::{Path, PathBuf}, ptr, sync::OnceLock};
use windows_sys::Win32::{Foundation::*, System::Threading::{CreateMutexW, ReleaseMutex, WaitForSingleObject}, UI::WindowsAndMessaging::RegisterWindowMessageW};
use winrust_common::{quick_access::{HEADER, file, read}, tr};
pub use winrust_common::quick_access::{KnownFolder, heading, known_folders, load, normalize, same_path, title};

/// Fills a missing Quick access list from Windows Explorer's own pinned folders (#1109): Explorer's
/// pins first, in Explorer's order, then the built-in folders not among them. Runs only while there
/// is no list file yet, so a list the user already has (and every later edit) stays untouched.
pub fn import_explorer_once() {
    let Ok(file) = file() else { return; };
    if file.exists() { return; }
    let folders = known_folders();
    let _ = import_explorer(&file, &folders);
}

fn import_explorer(file: &Path, folders: &[KnownFolder]) -> io::Result<()> {
    // Another window may have started at the same time; only one of us writes the first list.
    let _guard = EditLock::acquire()?;
    if file.exists() { return Ok(()); }
    let imported = crate::explorer_pins::pinned_folders();
    let mut paths = Vec::<PathBuf>::new();
    for path in imported {
        let Some(path) = normalize(&path) else { continue };
        if !paths.iter().any(|p| same_path(p, &path)) { paths.push(path); }
    }
    if paths.is_empty() { return Ok(()); } // nothing pinned in Explorer: keep the usual defaults
    for folder in folders {
        if !paths.iter().any(|p| same_path(p, &folder.path)) { paths.push(folder.path.clone()); }
    }
    write_list(file, &paths)
}

#[derive(Clone, Copy, PartialEq)]
pub enum Action { Pin, Unpin }

impl Action {
    pub fn for_path(path: &Path, pins: &[PathBuf]) -> Option<Self> {
        let path = normalize(path)?;
        if pins.iter().any(|p| same_path(p, &path)) { Some(Self::Unpin) }
        else { path.is_dir().then_some(Self::Pin) }
    }

    pub fn label(self) -> &'static str {
        match self {
            Self::Pin => tr!("rust_explorer.pin_to_quick_access"),
            Self::Unpin => tr!("rust_explorer.unpin_from_quick_access"),
        }
    }
}

pub(crate) struct EditLock(HANDLE);

impl EditLock {
    pub(crate) fn acquire() -> io::Result<Self> { Self::named(r"Local\WinRust.RustExplorer.QuickAccessEdit") }

    pub(crate) fn named(name: &str) -> io::Result<Self> {
        let name = crate::w(name);
        let handle = unsafe { CreateMutexW(ptr::null(), 0, name.as_ptr()) };
        if handle.is_null() { return Err(io::Error::last_os_error()); }
        match unsafe { WaitForSingleObject(handle, 2_000) } {
            WAIT_OBJECT_0 | WAIT_ABANDONED => Ok(Self(handle)),
            result => {
                let error = if result == WAIT_TIMEOUT { io::ErrorKind::TimedOut.into() } else { io::Error::last_os_error() };
                unsafe { CloseHandle(handle) };
                Err(error)
            }
        }
    }
}

impl Drop for EditLock {
    fn drop(&mut self) { unsafe { ReleaseMutex(self.0); CloseHandle(self.0); } }
}

pub fn edit(path: &Path, action: Action, folders: &[KnownFolder]) -> io::Result<()> {
    let path = normalize(path).ok_or(io::ErrorKind::InvalidInput)?;
    update(folders, |paths| match (action, paths.iter().position(|p| same_path(p, &path))) {
        (Action::Pin, None) => { paths.push(path); true }
        (Action::Unpin, Some(i)) => { paths.remove(i); true }
        _ => false, // another window has already made this edit
    })
}

/// Moves the pinned folder `path` to place `to` of the list without it (dragged in the left pane).
pub fn move_to(path: &Path, to: usize, folders: &[KnownFolder]) -> io::Result<()> {
    let path = normalize(path).ok_or(io::ErrorKind::InvalidInput)?;
    update(folders, |paths| match paths.iter().position(|p| same_path(p, &path)) {
        Some(from) => reorder(paths, from, to),
        None => false, // another window has unpinned it meanwhile
    })
}

/// `paths` with the entry at `from` moved to place `to` of the list without it; false when nothing moved.
fn reorder(paths: &mut Vec<PathBuf>, from: usize, to: usize) -> bool {
    if from >= paths.len() { return false; }
    let p = paths.remove(from);
    let to = to.min(paths.len());
    paths.insert(to, p);
    to != from
}

/// Where a pin dragged from place `from` lands when dropped at gap `gap` (0 = above the first pin, n = below the last):
/// its place in the list without it.
pub fn drop_place(from: usize, gap: usize) -> usize {
    if gap > from { gap - 1 } else { gap }
}

fn write_list(file: &Path, paths: &[PathBuf]) -> io::Result<()> {
    fs::create_dir_all(file.parent().expect("settings directory"))?;
    let temp = file.with_extension(format!("{}.tmp", std::process::id()));
    let result = (|| {
        let mut out = fs::File::create(&temp)?;
        writeln!(out, "{HEADER}")?;
        for path in paths { writeln!(out, "{}", path.display())?; }
        drop(out);
        fs::rename(&temp, file) // readers see either the complete old list or the complete new one
    })();
    if result.is_err() { let _ = fs::remove_file(temp); }
    result
}

/// Reads the list, lets `change` edit it and writes it back when it says it changed.
fn update(folders: &[KnownFolder], change: impl FnOnce(&mut Vec<PathBuf>) -> bool) -> io::Result<()> {
    let file = file()?;
    // Two windows must not read the same old list and each overwrite the other's edit.
    let _guard = EditLock::acquire()?;
    let mut paths = read(&file, folders)?;
    if !change(&mut paths) { return Ok(()); }
    write_list(&file, &paths)
}

pub fn changed_msg() -> u32 {
    static MSG: OnceLock<u32> = OnceLock::new();
    *MSG.get_or_init(|| unsafe { RegisterWindowMessageW(crate::w("WinRustQuickAccessChanged").as_ptr()) })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_dragged_pin_lands_in_the_gap_it_was_dropped_in() {
        let list = || -> Vec<PathBuf> { ["a", "b", "c", "d"].map(PathBuf::from).into() };
        let dropped = |from: usize, gap: usize| {
            let mut v = list();
            let moved = reorder(&mut v, from, drop_place(from, gap));
            (v.iter().map(|p| p.to_string_lossy().into_owned()).collect::<String>(), moved)
        };
        assert_eq!(dropped(0, 4), ("bcda".into(), true)); // the first one below the last
        assert_eq!(dropped(3, 0), ("dabc".into(), true)); // the last one above the first
        assert_eq!(dropped(1, 3), ("acbd".into(), true)); // down past one
        assert_eq!(dropped(2, 1), ("acbd".into(), true)); // up past one
        assert_eq!(dropped(1, 1), ("abcd".into(), false)); // the gap above itself
        assert_eq!(dropped(1, 2), ("abcd".into(), false)); // the gap below itself
        let mut v = list();
        assert!(!reorder(&mut v, 9, 0)); // gone meanwhile
        assert!(reorder(&mut v, 0, 99) && v.last() == Some(&PathBuf::from("a"))); // past the end: last
    }
}
