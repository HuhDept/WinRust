//! The old File Explorer shortcut and the default Rust shortcut are aliases only while
//! Rust Explorer handles folders. Native shell windows keep their own taskbar behavior.
use super::*;
use i18n::files::{Target, windows_explorer};

pub(super) const NAME: &str = "Rust Explorer";
pub(super) const UNPINNED: &str = "winrust:file-manager|";
const EXPLORER_AUMID: &str = "microsoft.windows.explorer";

// Process-wide: the low-level keyboard hook runs on its own thread and decides there whether default Win+E is ours (#1084).
static INSTALLED: std::sync::RwLock<Option<PathBuf>> = std::sync::RwLock::new(None);

pub(super) fn replacement() -> Option<PathBuf> {
    INSTALLED.read().unwrap_or_else(|e| e.into_inner()).clone()
}

pub(super) fn set_replacement(exe: Option<PathBuf>) {
    *INSTALLED.write().unwrap_or_else(|e| e.into_inner()) = exe;
}

fn default_rust_link(exe: &str, installed: &std::path::Path) -> bool {
    let key = |p: &str| p.replace('/', "\\").to_lowercase();
    let exe = key(exe);
    if key(&installed.to_string_lossy()) == exe {
        return true;
    }
    [("LOCALAPPDATA", r"plugin-launcher\bin\rust-explorer.exe"), ("ProgramFiles", r"topbar\rust-explorer.exe")]
        .iter().any(|(base, path)| std::env::var_os(base).is_some_and(|base| key(&PathBuf::from(base).join(path).to_string_lossy()) == exe))
}

/// The pin's icon can point at Explorer even for an unrelated namespace target. Read the actual
/// target for explicit executable links; the stock namespace shortcut has a known AUMID.
pub(super) unsafe fn is_alias(link: Option<&[u16]>, exe: &str, args: &str, id: &str, installed: &std::path::Path) -> bool {
    args.trim().is_empty() && (default_rust_link(exe, installed)
        || (id.eq_ignore_ascii_case(EXPLORER_AUMID) && (exe.is_empty() || windows_explorer(exe)))
        || (windows_explorer(exe) && link.is_none_or(|lnk| link_path(lnk).is_some_and(|p| windows_explorer(&p)))))
}

pub(super) unsafe fn link_path(lnk: &[u16]) -> Option<String> {
    let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
    link.cast::<IPersistFile>().ok()?.Load(PCWSTR(lnk.as_ptr()), STGM(0)).ok()?;
    let mut b = [0u16; 520];
    link.GetPath(&mut b, null_mut(), 0).ok()?;
    Some(expand_env(&wstr_of(&b)))
}

pub(super) unsafe fn target(path: &str, installed: &std::path::Path) -> Option<Target> {
    if path.to_lowercase().ends_with(".lnk") {
        let lnk = wide(path);
        let direct = link_path(&lnk)?;
        let args = lnk_args(&lnk);
        if windows_explorer(&direct) || default_rust_link(&direct, installed) {
            return Target::explorer_args(&expand_env(&args));
        }
        if direct.is_empty() && args.is_empty() && lnk_aumid(&lnk).eq_ignore_ascii_case(EXPLORER_AUMID) {
            return Some(Target::Default);
        }
        return Target::directory(&direct);
    }
    if path.get(..8).is_some_and(|p| p.eq_ignore_ascii_case("/select,")) {
        return Target::explorer_args(&expand_env(path));
    }
    Target::directory(&expand_env(path))
}

pub(super) unsafe fn window(w: HWND, exe: &str) -> bool {
    if !std::path::Path::new(exe).file_name().is_some_and(|name| name.eq_ignore_ascii_case("rust-explorer.exe")) {
        return false;
    }
    let mut class = [0; 32];
    let n = GetClassNameW(w, class.as_mut_ptr(), class.len() as i32).max(0) as usize;
    String::from_utf16_lossy(&class[..n]) == "RustExplorer"
}

fn is_sep(c: char) -> bool { c == '\\' || c == '/' }
fn is_sep_byte(b: u8) -> bool { b == b'\\' || b == b'/' }

fn last_or_root(full: &str, root_end: usize, min_segments: usize) -> &str {
    let rest = full[root_end..].trim_end_matches(is_sep);
    if rest.is_empty() {
        return &full[..root_end];
    }
    if min_segments > 0 && rest.split(is_sep).filter(|s| !s.is_empty()).count() <= min_segments {
        return &full[..root_end + rest.len()];
    }
    rest.rsplit(is_sep).next().unwrap_or(full)
}

/// Shortens a `rust-explorer` folder path title to its final segment for taskbar buttons and hover previews,
/// leaving roots (`C:\`, `\\server\share`), non-path labels (`This PC`, `Recycle Bin`), and search titles intact.
pub(crate) fn folder_label(title: &str) -> &str {
    const PORTABLE: &str = "Portable devices";
    let b = title.as_bytes();
    if let Some(rest) = title.get(4..).filter(|_| b.len() >= 4 && is_sep_byte(b[0]) && is_sep_byte(b[1]) && b[2] == b'?' && is_sep_byte(b[3])) {
        let rb = rest.as_bytes();
        if rb.len() >= 4 && rb[..3].eq_ignore_ascii_case(b"UNC") && is_sep_byte(rb[3]) {
            return last_or_root(title, 8, 2);
        }
        if rb.len() >= 2 && rb[0].is_ascii_alphabetic() && rb[1] == b':' {
            return if rb.len() == 2 { title } else if is_sep_byte(rb[2]) { last_or_root(title, 7, 0) } else { title };
        }
        return title;
    }
    if b.len() >= 2 && is_sep_byte(b[0]) && is_sep_byte(b[1]) {
        if b.get(2).is_some_and(|&c| c == b'?' || c == b'.') {
            return title;
        }
        return last_or_root(title, 2, 2);
    }
    if b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':' {
        return if b.len() == 2 { title } else if is_sep_byte(b[2]) { last_or_root(title, 3, 0) } else { title };
    }
    if let Some(after) = title.strip_prefix(PORTABLE)
        && after.as_bytes().first().is_some_and(|&c| is_sep_byte(c))
    {
        return last_or_root(title, PORTABLE.len(), 0);
    }
    title
}

/// Applies [`folder_label`] only to `rust-explorer` main windows (`RustExplorer`).
pub(crate) fn window_label(is_explorer: bool, title: &str) -> &str {
    if is_explorer { folder_label(title) } else { title }
}

/// Title for taskbar buttons and hover thumbnail previews. `rust-explorer` main windows read the full title
/// (avoiding `win_title`'s 255-char buffer on deep paths) and show only the active folder name (#5126).
pub(crate) unsafe fn display_title(w: HWND) -> String {
    let exe = exe_of(w);
    if window(w, &exe) {
        let len = GetWindowTextLengthW(w);
        if len > 0 {
            let cap = (len as usize).saturating_add(1).min(32_768);
            let mut buf = vec![0u16; cap];
            let n = GetWindowTextW(w, buf.as_mut_ptr(), cap as i32).max(0) as usize;
            let raw = String::from_utf16_lossy(&buf[..n.min(buf.len())]);
            if !raw.trim().is_empty() {
                return window_label(true, &raw).to_string();
            }
        }
    }
    win_title(w)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn folder_label_handles_folders_roots_unc_archives_and_non_paths() {
        let cases = [
            // Normal folders, trailing slashes, forward slashes, unicode, dots in folder names.
            (r"Z:\Games\foo\mods", "mods"),
            (r"Z:\Games\mods\", "mods"),
            (r"Z:\Games\mods\\\", "mods"),
            ("Z:/Games/foo/mods/", "mods"),
            (r"C:\single", "single"),
            (r"C:\my.folder", "my.folder"),
            (r"Z:\Games\日本語", "日本語"),
            // Drive roots stay intact.
            (r"C:\", r"C:\"),
            (r"C:\\\", r"C:\"),
            ("C:", "C:"),
            // UNC server, share root, and subfolders.
            (r"\\server", r"\\server"),
            (r"\\server\", r"\\server"),
            (r"\\server\share", r"\\server\share"),
            (r"\\server\share\", r"\\server\share"),
            (r"\\server\share\dir\sub", "sub"),
            (r"\\server\share\dir\sub\", "sub"),
            ("//server/share/dir/sub/", "sub"),
            // Verbatim drive and UNC prefixes.
            (r"\\?\C:\Games\mods", "mods"),
            (r"\\?\C:\", r"\\?\C:\"),
            (r"\\?\C:", r"\\?\C:"),
            (r"\\?\UNC\server\share", r"\\?\UNC\server\share"),
            (r"\\?\UNC\server\share\", r"\\?\UNC\server\share"),
            (r"\\?\UNC\server\share\dir\sub\", "sub"),
            (r"\\?\日本語", r"\\?\日本語"),
            (r"\\.\pipe\winrust", r"\\.\pipe\winrust"),
            (r"\\", r"\\"),
            // Archive paths and portable devices match rust-explorer's final segment.
            (r"C:\Games\pack.zip", "pack.zip"),
            (r"C:\Games\pack.zip\sub\textures", "textures"),
            (r"C:\Games\pack.zip\sub\", "sub"),
            (r"Portable devices", "Portable devices"),
            (r"Portable devices\", "Portable devices"),
            (r"Portable devices\Pixel 8\Internal storage", "Internal storage"),
            // Non-path labels, search titles, and non-Windows paths pass through unchanged.
            ("This PC", "This PC"),
            ("Home", "Home"),
            ("Network", "Network"),
            ("Recycle Bin", "Recycle Bin"),
            ("Fixture Alpha", "Fixture Alpha"),
            (r"search: mods - 12 hits in Z:\Games\mods", r"search: mods - 12 hits in Z:\Games\mods"),
            ("search: a/b - 3 hits", "search: a/b - 3 hits"),
            ("http://example.com/a/b", "http://example.com/a/b"),
            ("C:relative", "C:relative"),
            ("", ""),
        ];
        for (input, want) in cases {
            assert_eq!(folder_label(input), want, "input: {input:?}");
        }
        assert_eq!(window_label(true, r"Z:\Games\foo\mods"), "mods");
        assert_eq!(window_label(false, r"Z:\Games\foo\mods"), r"Z:\Games\foo\mods");
    }

    #[test]
    fn display_title_shortens_only_rust_explorer_main_windows_even_past_255_chars() {
        unsafe {
            let hi = GetModuleHandleW(null());
            let rx_real = wide("RustExplorer");
            // Reuse the registered class if present; clean up windows and cache entries.
            let registered = RegisterClassW(&WNDCLASSW {
                lpfnWndProc: Some(DefWindowProcW), hInstance: hi, lpszClassName: rx_real.as_ptr(), ..zeroed()
            }) != 0;
            let deep = format!(r"Z:\{}\mods", "nested".repeat(50));
            assert!(deep.len() > 260);
            let rx = CreateWindowExW(0, rx_real.as_ptr(), wide(&deep).as_ptr(), WS_OVERLAPPEDWINDOW, 0, 0, 100, 100, null_mut(), null_mut(), hi, null());
            let bin = CreateWindowExW(0, wide("STATIC").as_ptr(), wide(r"Z:\Games\foo\mods").as_ptr(), WS_POPUP, 0, 0, 100, 100, null_mut(), null_mut(), hi, null());
            let other = CreateWindowExW(0, rx_real.as_ptr(), wide(r"Z:\Games\foo\mods").as_ptr(), WS_OVERLAPPEDWINDOW, 0, 0, 100, 100, null_mut(), null_mut(), hi, null());
            assert!(!rx.is_null() && !bin.is_null() && !other.is_null());
            let mut pid = 0;
            GetWindowThreadProcessId(rx, &mut pid);
            EXE_CACHE.with_borrow_mut(|c| {
                c.insert(rx as usize, (pid, r"c:\bin\rust-explorer.exe".into()));
                c.insert(bin as usize, (pid, r"c:\bin\rust-explorer.exe".into()));
                c.insert(other as usize, (pid, r"c:\windows\notepad.exe".into()));
            });
            assert_eq!(display_title(rx), "mods");
            assert_eq!(display_title(bin), r"Z:\Games\foo\mods", "non-RustExplorer class under rust-explorer.exe stays untouched");
            assert_eq!(display_title(other), r"Z:\Games\foo\mods", "non-rust-explorer exe stays untouched");
            EXE_CACHE.with_borrow_mut(|c| {
                c.remove(&(rx as usize));
                c.remove(&(bin as usize));
                c.remove(&(other as usize));
            });
            DestroyWindow(other);
            DestroyWindow(bin);
            DestroyWindow(rx);
            if registered { UnregisterClassW(rx_real.as_ptr(), hi); }
        }
    }

    unsafe fn shortcut(dir: &std::path::Path, name: &str, target: &str, args: &str) -> PathBuf {
        let file = dir.join(name);
        let sl: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).unwrap();
        sl.SetPath(PCWSTR(wide(target).as_ptr())).unwrap();
        sl.SetArguments(PCWSTR(wide(args).as_ptr())).unwrap();
        sl.cast::<IPersistFile>().unwrap().Save(PCWSTR(wide(&file.to_string_lossy()).as_ptr()), true).unwrap();
        file
    }

    #[test]
    fn replacement_is_visible_from_the_hook_thread() {
        // kb_hook (WH_KEYBOARD_LL) runs on its own thread: what load_pins sets on the UI thread must be process-wide
        let prev = replacement();
        let exe = Some(PathBuf::from(r"C:\Program Files\rust-explorer\rust-explorer.exe"));
        set_replacement(exe.clone());
        let seen = std::thread::spawn(replacement).join().unwrap();
        set_replacement(prev);
        assert_eq!(seen, exe);
    }

    #[test]
    fn original_and_rust_shortcuts_share_the_first_slot_only_when_replacing_explorer() {
        let dir = std::env::temp_dir().join(format!("winrust-explorer-pins-{}", std::process::id()));
        std::fs::create_dir(&dir).unwrap();
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
            let rx = std::env::current_exe().unwrap();
            let windows = expand_env(r"%windir%\explorer.exe");
            let folder = format!("/e,\"{}\"", dir.display());
            let old = shortcut(&dir, "File Explorer.lnk", &windows, "");
            let rust = shortcut(&dir, "Rust Explorer.lnk", &rx.to_string_lossy(), "");
            let custom = shortcut(&dir, "My Folder.lnk", &windows, &folder);
            let files = vec![old.clone(), custom.clone(), rust];
            assert!(is_alias(None, "", "", EXPLORER_AUMID, &rx)); // stock Win11 PIDL-only link
            let enabled = load_pin_files(files.clone(), Some(&rx), false);
            assert_eq!(enabled.len(), 2);
            assert_eq!(wstr_of(&enabled[0].lnk), old.to_string_lossy());
            assert!(enabled[0].file_manager && enabled[0].target.eq_ignore_ascii_case(&rx.to_string_lossy()));
            assert!(!enabled[1].file_manager);
            assert_eq!(enabled[1].args, folder);
            assert_eq!(target(&custom.to_string_lossy(), &rx), Target::directory(&dir.to_string_lossy()));
            let unpinned = load_pin_files(files.clone(), Some(&rx), true);
            assert_eq!(unpinned.len(), 1);
            let disabled = load_pin_files(files.clone(), None, false);
            assert_eq!(disabled.len(), 3);
            assert!(disabled.iter().all(|p| !p.file_manager));
            for p in enabled.into_iter().chain(unpinned).chain(disabled) { DestroyIcon(p.icon); }
            windows::Win32::System::Com::CoUninitialize();
            for f in files { std::fs::remove_file(f).unwrap(); }
        }
        std::fs::remove_dir(dir).unwrap();
    }
}
