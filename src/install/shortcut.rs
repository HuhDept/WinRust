//! Native COM `.lnk` shortcut creation and inspection (`IShellLinkW` + `IPersistFile`).
//! Replaces hidden `powershell.exe` + `WScript.Shell.CreateShortcut` invocations (which antivirus heuristics
//! flag and which mishandle non-ANSI filenames). Also a standalone `[[test]]` target.
use std::{
    fs,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
    sync::atomic::{AtomicU64, Ordering::Relaxed},
};
use windows::{
    Win32::{
        Storage::FileSystem::{GetLongPathNameW, MOVE_FILE_FLAGS, MoveFileExW},
        System::Com::{
            CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx,
            CoUninitialize, IPersistFile, STGM_READ,
        },
        UI::Shell::{IShellLinkW, SLGP_RAWPATH, ShellLink},
    },
    core::{HSTRING, Interface},
};

const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;

struct ComGuard(bool);

impl Drop for ComGuard {
    fn drop(&mut self) {
        if self.0 {
            unsafe { CoUninitialize() };
        }
    }
}

fn with_com<T>(f: impl FnOnce() -> Result<T, String>) -> Result<T, String> {
    let _guard = ComGuard(unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) }.is_ok());
    f()
}

fn utf16_z(buf: &[u16]) -> String {
    let len = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
    String::from_utf16_lossy(&buf[..len])
}

fn expand_long_path(path: &Path) -> Option<PathBuf> {
    let wide = HSTRING::from(path.as_os_str());
    let needed = unsafe { GetLongPathNameW(&wide, None) };
    if needed == 0 {
        return None;
    }
    let mut buf = vec![0u16; needed as usize + 1];
    let len = unsafe { GetLongPathNameW(&wide, Some(&mut buf)) };
    if len == 0 || (len as usize) >= buf.len() {
        return None;
    }
    Some(PathBuf::from(String::from_utf16_lossy(&buf[..len as usize])))
}

/// Expands Windows 8.3 short path components (e.g. `RUNNER~1` -> `runneradmin`) even when the leaf
/// file has already been deleted, matching what `IShellLinkW::GetPath` returns.
fn normalize_target(path: &Path) -> String {
    if let Some(long) = expand_long_path(path) {
        return long.to_string_lossy().into_owned();
    }
    let mut tail = Vec::new();
    let mut cur = path;
    while let Some(name) = cur.file_name() {
        tail.push(name.to_os_string());
        let Some(parent) = cur.parent() else {
            break;
        };
        if parent.as_os_str().is_empty() {
            break;
        }
        if let Some(mut long) = expand_long_path(parent) {
            for part in tail.into_iter().rev() {
                long.push(part);
            }
            return long.to_string_lossy().into_owned();
        }
        cur = parent;
    }
    path.to_string_lossy().into_owned()
}

fn paths_match(actual: &str, expected: &Path) -> bool {
    normalize_target(Path::new(actual)).eq_ignore_ascii_case(&normalize_target(expected))
}

/// Creates or overwrites a Windows shortcut (`.lnk`) through `IShellLinkW` + `IPersistFile`.
pub(crate) fn create(lnk: &Path, target: &Path, args: &str, icon: Option<(&Path, i32)>) -> Result<(), String> {
    if fs::symlink_metadata(lnk).is_ok_and(|m| (m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0) {
        return Err(format!("refusing to overwrite reparse point: {}", lnk.display()));
    }
    with_com(|| unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)
            .map_err(|e| format!("ShellLink: {e}"))?;
        link.SetPath(&HSTRING::from(target.as_os_str()))
            .map_err(|e| format!("SetPath({}): {e}", target.display()))?;
        if !args.is_empty() {
            link.SetArguments(&HSTRING::from(args))
                .map_err(|e| format!("SetArguments: {e}"))?;
        }
        if let Some((icon_path, index)) = icon {
            link.SetIconLocation(&HSTRING::from(icon_path.as_os_str()), index)
                .map_err(|e| format!("SetIconLocation({}): {e}", icon_path.display()))?;
        }
        let persist: IPersistFile = link.cast().map_err(|e| format!("IPersistFile: {e}"))?;
        persist
            .Save(&HSTRING::from(lnk.as_os_str()), true)
            .map_err(|e| format!("Save({}): {e}", lnk.display()))
    })
}

/// Reads `(TargetPath, Arguments)` from an existing `.lnk` via `IPersistFile` + `IShellLinkW`.
pub(crate) fn read(lnk: &Path) -> Result<(String, String), String> {
    with_com(|| unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER)
            .map_err(|e| format!("ShellLink: {e}"))?;
        let persist: IPersistFile = link.cast().map_err(|e| format!("IPersistFile: {e}"))?;
        persist
            .Load(&HSTRING::from(lnk.as_os_str()), STGM_READ)
            .map_err(|e| format!("Load({}): {e}", lnk.display()))?;
        let mut path_buf = vec![0u16; 4096];
        link.GetPath(&mut path_buf, std::ptr::null_mut(), 0)
            .map_err(|e| format!("GetPath: {e}"))?;
        let mut target = utf16_z(&path_buf);
        if target.is_empty() {
            path_buf.fill(0);
            let _ = link.GetPath(&mut path_buf, std::ptr::null_mut(), SLGP_RAWPATH.0 as u32);
            target = utf16_z(&path_buf);
        }
        let mut args_buf = vec![0u16; 4096];
        link.GetArguments(&mut args_buf)
            .map_err(|e| format!("GetArguments: {e}"))?;
        Ok((target, utf16_z(&args_buf)))
    })
}

/// True when `lnk` is a plain file whose target resolves to `expected` (case-insensitive).
pub(crate) fn target_matches(lnk: &Path, expected: &Path) -> bool {
    if is_reparse_or_missing(lnk) {
        return false;
    }
    read(lnk).is_ok_and(|(target, _)| paths_match(&target, expected))
}

fn is_reparse_or_missing(path: &Path) -> bool {
    match fs::symlink_metadata(path) {
        Ok(m) => !m.is_file() || (m.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0,
        Err(_) => true,
    }
}

/// Preserves existing owned shortcuts across reinstalls/language switches, removes all owned
/// translations on uninstall, and never overwrites an unrelated shortcut at `preferred`.
pub(crate) fn sync_wintools_link(
    exe: &Path,
    tool: &str,
    icon: i32,
    preferred: &Path,
    candidates: &[PathBuf],
    remove: bool,
) -> Result<(), String> {
    let want_exe = normalize_target(exe);
    let mut seen = Vec::new();
    for path in candidates {
        if seen.iter().any(|p: &PathBuf| p.as_os_str().eq_ignore_ascii_case(path.as_os_str())) {
            continue;
        }
        seen.push(path.clone());
        if is_reparse_or_missing(path) {
            continue;
        }
        let Ok((target, args)) = read(path) else {
            continue;
        };
        if !normalize_target(Path::new(&target)).eq_ignore_ascii_case(&want_exe) || args != tool {
            continue;
        }
        if !remove {
            // Existing pins refer to the full path. Keep the file and any custom icon.
            return Ok(());
        }
        fs::remove_file(path).map_err(|e| format!("{}: {e}", path.display()))?;
    }
    if remove {
        return Ok(());
    }
    // Never save over an unrelated shortcut, even if it appeared after the check.
    let dir = preferred
        .parent()
        .ok_or_else(|| format!("invalid shortcut path: {}", preferred.display()))?;
    static SEQ: AtomicU64 = AtomicU64::new(0);
    let tmp = dir.join(format!(".winrust-lnk-{}-{}.lnk", std::process::id(), SEQ.fetch_add(1, Relaxed)));
    let res = create(&tmp, exe, tool, Some((exe, icon))).and_then(|()| {
        let ok = unsafe {
            MoveFileExW(
                &HSTRING::from(tmp.as_os_str()),
                &HSTRING::from(preferred.as_os_str()),
                MOVE_FILE_FLAGS(0),
            )
        };
        ok.map_err(|e| format!("{}: {e}", preferred.display()))
    });
    if res.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    res
}

#[cfg(test)]
mod tests {
    use super::*;

    struct TempDir(PathBuf);
    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    fn temp_dir(tag: &str) -> TempDir {
        static N: AtomicU64 = AtomicU64::new(0);
        let dir = std::env::temp_dir().join(format!(
            "winrust-shortcut-{tag}-{}-{}",
            std::process::id(),
            N.fetch_add(1, Relaxed)
        ));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        TempDir(dir)
    }

    #[test]
    fn round_trips_shortcuts_with_quotes_spaces_and_unicode() {
        let tmp = temp_dir("unicode");
        let exe = tmp.0.join("O'Brien's App").join("tool.exe");
        fs::create_dir_all(exe.parent().unwrap()).unwrap();
        fs::write(&exe, b"stub").unwrap();
        for name in [
            "WinRust Notepad.lnk",
            "Блокнот WinRust.lnk",
            "WinRust メモ帳.lnk",
            "WinRust 記事本.lnk",
            "WinRust 메모장.lnk",
        ] {
            let lnk = tmp.0.join(name);
            create(&lnk, &exe, "--mode 'fast'", Some((&exe, 2))).unwrap();
            let (target, args) = read(&lnk).unwrap();
            assert!(paths_match(&target, &exe), "{name}: {target}");
            assert_eq!(args, "--mode 'fast'");
            assert!(target_matches(&lnk, &exe));
            assert!(!target_matches(&lnk, &tmp.0.join("other.exe")));
        }
    }

    #[test]
    fn sync_wintools_preserves_pins_removes_all_translations_and_never_clobbers_unrelated() {
        let tmp = temp_dir("wintools");
        let exe = tmp.0.join("wintools.exe");
        let custom = tmp.0.join("custom.exe");
        fs::write(&exe, b"stub").unwrap();
        fs::write(&custom, b"stub").unwrap();
        let names: Vec<PathBuf> = [
            "WinRust Notepad",
            "WinRust 記事本",
            "Блокнот WinRust",
            "WinRust メモ帳",
            "WinRust Bloco de Notas",
            "WinRust 记事本",
            "WinRust Poznámkový blok",
            "WinRust Bloc de notas",
            "WinRust Editor",
            "WinRust Bloc-notes",
            "WinRust Not Defteri",
            "WinRust 메모장",
            "WinRust Блокнот",
        ]
        .into_iter()
        .map(|n| tmp.0.join(format!("{n}.lnk")))
        .collect();

        for path in &names {
            sync_wintools_link(&exe, "notepad", 0, path, &names, false).unwrap();
            let (target, args) = read(path).unwrap();
            assert!(paths_match(&target, &exe));
            assert_eq!(args, "notepad");
            let bytes = fs::read(path).unwrap();
            for other in &names {
                sync_wintools_link(&exe, "notepad", 0, other, &names, false).unwrap();
            }
            assert_eq!(fs::read(path).unwrap(), bytes, "pin must stay unchanged across reinstall/language switch");
            let lnk_count = fs::read_dir(&tmp.0).unwrap().filter_map(Result::ok).filter(|e| e.path().extension().is_some_and(|x| x == "lnk")).count();
            assert_eq!(lnk_count, 1);
            sync_wintools_link(&exe, "notepad", 0, &names[0], &names, true).unwrap();
            assert!(!path.exists());
        }

        // Unrelated shortcut and another tool's shortcut must stay untouched while all owned translations go.
        create(&names[0], &custom, "notepad", None).unwrap();
        create(&names[1], &exe, "calc", None).unwrap();
        for p in &names[2..] {
            create(p, &exe, "notepad", None).unwrap();
        }
        let keep0 = fs::read(&names[0]).unwrap();
        let keep1 = fs::read(&names[1]).unwrap();
        sync_wintools_link(&exe, "notepad", 0, &names[0], &names, true).unwrap();
        assert!(names[0].is_file() && names[1].is_file());
        for p in &names[2..] {
            assert!(!p.exists(), "owned link left behind: {}", p.display());
        }
        // Name conflict must fail without altering the unrelated shortcut.
        assert!(sync_wintools_link(&exe, "notepad", 0, &names[1], &names, false).is_err());
        assert_eq!(fs::read(&names[0]).unwrap(), keep0);
        assert_eq!(fs::read(&names[1]).unwrap(), keep1);
    }

    #[test]
    fn create_and_read_work_on_mta_thread() {
        use windows::Win32::System::Com::COINIT_MULTITHREADED;
        let tmp = temp_dir("mta");
        let exe = tmp.0.join("app.exe");
        let lnk = tmp.0.join("App.lnk");
        fs::write(&exe, b"stub").unwrap();
        let (exe_t, lnk_t) = (exe.clone(), lnk.clone());
        std::thread::spawn(move || {
            let init = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
            create(&lnk_t, &exe_t, "--mta", Some((&exe_t, 1))).unwrap();
            let (target, args) = read(&lnk_t).unwrap();
            assert!(paths_match(&target, &exe_t));
            assert_eq!(args, "--mta");
            assert!(target_matches(&lnk_t, &exe_t));
            if init.is_ok() {
                unsafe { CoUninitialize() };
            }
        })
        .join()
        .unwrap();
    }

    #[test]
    fn read_matches_and_uninstall_work_after_target_exe_is_deleted() {
        let tmp = temp_dir("deleted-target");
        let exe = tmp.0.join("wintools.exe");
        let lnk = tmp.0.join("WinRust Notepad.lnk");
        fs::write(&exe, b"stub").unwrap();
        sync_wintools_link(&exe, "notepad", 0, &lnk, std::slice::from_ref(&lnk), false).unwrap();
        fs::remove_file(&exe).unwrap();
        assert!(!exe.exists());
        let (target, args) = read(&lnk).unwrap();
        assert!(paths_match(&target, &exe), "got {target}");
        assert_eq!(args, "notepad");
        assert!(target_matches(&lnk, &exe));
        sync_wintools_link(&exe, "notepad", 0, &lnk, std::slice::from_ref(&lnk), true).unwrap();
        assert!(!lnk.exists());
    }

    #[test]
    fn matches_short_8_3_paths_before_and_after_target_deletion() {
        use windows::Win32::Storage::FileSystem::GetShortPathNameW;
        let tmp = temp_dir("short-path-long-name");
        let dir = tmp.0.join("Long Directory Name");
        fs::create_dir_all(&dir).unwrap();
        let exe = dir.join("wintools.exe");
        fs::write(&exe, b"stub").unwrap();
        let wide = HSTRING::from(exe.as_os_str());
        let needed = unsafe { GetShortPathNameW(&wide, None) };
        let short_exe = if needed > 0 {
            let mut buf = vec![0u16; needed as usize + 1];
            let len = unsafe { GetShortPathNameW(&wide, Some(&mut buf)) };
            if len > 0 && (len as usize) < buf.len() {
                PathBuf::from(String::from_utf16_lossy(&buf[..len as usize]))
            } else {
                exe.clone()
            }
        } else {
            exe.clone()
        };
        let lnk = tmp.0.join("WinRust Notepad.lnk");
        create(&lnk, &short_exe, "notepad", None).unwrap();
        assert!(target_matches(&lnk, &short_exe));
        assert!(target_matches(&lnk, &exe));
        fs::remove_file(&exe).unwrap();
        assert!(target_matches(&lnk, &short_exe));
        assert!(target_matches(&lnk, &exe));
        sync_wintools_link(&short_exe, "notepad", 0, &lnk, std::slice::from_ref(&lnk), true).unwrap();
        assert!(!lnk.exists());
    }
}
