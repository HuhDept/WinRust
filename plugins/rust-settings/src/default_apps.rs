//! rust-settings: the Default apps page. Windows lets only the user change a default, so this page reads the current
//! handlers (UserChoiceLatest/UserChoice for each extension, and the Image File Execution Options redirects of wintools)
//! and opens Windows Settings on the app's own page, where one click makes it the default.

use super::*;
use winrust_common::assoc::{PV_APP, PV_EXTS, PV_PROG, WT_REPLACES, WT_TYPES};

/// True when `rel` is a file under Program Files, where the installer puts our tools.
fn installed(rel: &str) -> bool {
    std::path::PathBuf::from(std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".into())).join(rel).is_file()
}

/// The ProgId the user picked for a type: UserChoiceLatest\ProgId on Windows 11 24H2+, else UserChoiceLatest or UserChoice.
fn choice(ext: &str) -> Option<String> {
    let base = format!(r"Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts\.{ext}");
    sys::string(HKEY_CURRENT_USER, &format!(r"{base}\UserChoiceLatest\ProgId"), "ProgId")
        .or_else(|| sys::string(HKEY_CURRENT_USER, &format!(r"{base}\UserChoiceLatest"), "ProgId"))
        .or_else(|| sys::string(HKEY_CURRENT_USER, &format!(r"{base}\UserChoice"), "ProgId"))
}

/// Resolves the effective executable path Windows uses for `.ext` via `AssocQueryStringW(ASSOCSTR_EXECUTABLE)`.
fn resolved_exe(ext: &str) -> Option<String> {
    use std::sync::OnceLock;
    use windows_sys::Win32::System::LibraryLoader::{GetProcAddress, LOAD_LIBRARY_SEARCH_SYSTEM32, LoadLibraryExW};
    type AssocQueryStringWFn = unsafe extern "system" fn(u32, i32, *const u16, *const u16, *mut u16, *mut u32) -> i32;
    const ASSOCF_NONE: u32 = 0;
    const ASSOCSTR_EXECUTABLE: i32 = 2;
    static QUERY: OnceLock<Option<AssocQueryStringWFn>> = OnceLock::new();
    let query = (*QUERY.get_or_init(|| {
        let dll = wide("shlwapi.dll");
        unsafe {
            let h = LoadLibraryExW(dll.as_ptr(), null_mut(), LOAD_LIBRARY_SEARCH_SYSTEM32);
            if h.is_null() {
                return None;
            }
            GetProcAddress(h, c"AssocQueryStringW".as_ptr().cast()).map(|p| std::mem::transmute::<_, AssocQueryStringWFn>(p))
        }
    }))?;
    let dot_ext = wide(&format!(".{ext}"));
    unsafe {
        let mut len = 0u32;
        let hr = query(ASSOCF_NONE, ASSOCSTR_EXECUTABLE, dot_ext.as_ptr(), null(), null_mut(), &mut len);
        if (hr != 0 && hr != 1) || len == 0 || len > 4096 {
            return None;
        }
        let mut buf = vec![0u16; len as usize];
        if query(ASSOCF_NONE, ASSOCSTR_EXECUTABLE, dot_ext.as_ptr(), null(), buf.as_mut_ptr(), &mut len) != 0 {
            return None;
        }
        let end = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        let s = String::from_utf16_lossy(&buf[..end]);
        (!s.is_empty()).then_some(s)
    }
}

/// The Debugger value of a program redirected through Image File Execution Options.
fn debugger(exe: &str) -> Option<String> {
    sys::string(HKEY_LOCAL_MACHINE, &format!(r"SOFTWARE\Microsoft\Windows NT\CurrentVersion\Image File Execution Options\{exe}"), "Debugger")
}

/// The user's handler for `ext` is our ProgID, `Applications\<exe>`, or resolves to `<exe>`.
fn is_ours_resolved(prog: &str, exe_name: &str, choice: Option<&str>, resolved: Option<&str>) -> bool {
    if let Some(p) = choice {
        if p.eq_ignore_ascii_case(prog) || p.eq_ignore_ascii_case(&format!(r"Applications\{exe_name}")) {
            return true;
        }
    }
    resolved.is_some_and(|path| {
        let trimmed = path.trim().trim_matches('"');
        std::path::Path::new(trimmed).file_name().and_then(|n| n.to_str()).is_some_and(|n| n.eq_ignore_ascii_case(exe_name))
    })
}

/// The Debugger sends `exe` to wintools.
fn redirected(dbg: Option<&str>) -> bool {
    dbg.is_some_and(|d| d.to_ascii_lowercase().contains("wintools.exe"))
}

fn not_installed() -> String {
    tr!("rust_settings.not_installed").into()
}

fn default_text() -> String {
    tr!("rust_settings.default_2").into()
}

fn other_app() -> String {
    tr!("rust_settings.other_app").into()
}

/// "Default", "Default for 4 of 6", "Other app" or "Not installed".
fn status_text(installed: bool, ours: usize, total: usize) -> String {
    if !installed {
        not_installed()
    } else if ours == total {
        default_text()
    } else if ours == 0 {
        other_app()
    } else {
        trf!("rust_settings.default_for_of", ours, total)
    }
}

/// The display name of a handler; its registered name stays the same in every language.
fn app_label(app: &str) -> String {
    match app {
        "WinRust Notepad" => tr!("rust_settings.winrust_notepad").into(),
        "WinRust Player" => tr!("rust_settings.winrust_player").into(),
        "WinRust Photo Viewer" => tr!("rust_settings.winrust_photo_viewer").into(),
        other => other.to_string(),
    }
}

/// Opens Windows Settings on the app's Default apps page. Direct: common::settings::open swaps rust-explorer's desktop
/// for Explorer, and security::open_uri only lets Defender links through.
pub(super) unsafe fn open(hwnd: HWND, app: &str) {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    let (op, uri) = (wide("open"), wide(&winrust_common::settings::default_apps_uri(app)));
    unsafe { ShellExecuteW(hwnd, op.as_ptr(), uri.as_ptr(), null(), null(), SW_SHOWNORMAL) };
}

/// Every handler goes to the group it needs: needing setup first, then not installed, then already done.
pub(super) fn rows() -> Vec<Row> {
    let wt = installed(r"wintools\wintools.exe"); // WinRust Notepad, WinRust Player and the redirects
    let pv = installed(r"photoview\photoview.exe");
    let (mut todo, mut missing, mut good): (Vec<Row>, Vec<Row>, Vec<Row>) = (vec![], vec![], vec![]);
    let item = |label: String, status: String, app: Option<&'static str>, done: bool| match app {
        Some(a) => Row::Item(label, status, Cmd::DefaultApps(a.to_string(), done)),
        None => Row::State(label, status, if done { Tone::Good } else { Tone::Todo }),
    };
    let mut add = |label: String, status: String, is_installed: bool, done: bool, app: Option<&'static str>| {
        if !is_installed {
            missing.push(Row::State(label, status, Tone::Off));
        } else if done {
            good.push(item(label, status, app, true));
        } else {
            todo.push(item(label, status, app, false));
        }
    };
    let handlers = WT_TYPES.iter().map(|&(prog, app, _, _, exts)| (prog, app, "wintools.exe", wt, exts)).chain([(PV_PROG, PV_APP, "photoview.exe", pv, &PV_EXTS[..])]);
    for (prog, app, exe_name, is_installed, exts) in handlers {
        let ours = exts.iter().filter(|e| is_ours_resolved(prog, exe_name, choice(e).as_deref(), resolved_exe(e).as_deref())).count();
        add(app_label(app), status_text(is_installed, ours, exts.len()), is_installed, ours == exts.len(), Some(app));
    }
    for exe in WT_REPLACES {
        let done = redirected(debugger(exe).as_deref());
        let status = if !wt { not_installed() } else if done { default_text() } else { other_app() };
        add(exe.to_string(), status, wt, done, None);
    }
    let mut rows = vec![
        Row::Header(tr!("rust_settings.click_a_winrust_app_row_to_open_it_in_wi").into()),
        Row::Header(tr!("rust_settings.in_the_app_list_choose").into()),
        Row::Info(app_label("WinRust Notepad"), "wintools.exe".into()),
        Row::Info(app_label("WinRust Player"), "wintools.exe".into()),
        Row::Info(app_label(PV_APP), "photoview.exe".into()),
    ];
    if !todo.is_empty() {
        rows.push(Row::Header(trf!("rust_settings.needs_setup", todo.len())));
        rows.extend(todo);
    }
    if !missing.is_empty() {
        rows.push(Row::Header(trf!("rust_settings.not_installed_2", missing.len())));
        rows.extend(missing);
    }
    if !good.is_empty() {
        rows.push(Row::Header(trf!("rust_settings.set_up", good.len())));
        rows.extend(good);
    }
    rows
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn choice_matches_our_progid_applications_or_resolved_exe() {
        assert!(is_ours_resolved("WinRustText", "wintools.exe", Some("WinRustText"), None));
        assert!(is_ours_resolved("WinRustText", "wintools.exe", Some("winrusttext"), None));
        assert!(is_ours_resolved("WinRustPhoto", "photoview.exe", Some(r"Applications\photoview.exe"), None));
        assert!(is_ours_resolved("WinRustPhoto", "photoview.exe", Some("AppXOther"), Some(r"C:\Program Files\photoview\photoview.exe")));
        assert!(!is_ours_resolved("WinRustText", "wintools.exe", Some("AppX4ztfk9wxr86nxmzzq47px0nh0e58b8fw"), Some(r"C:\Windows\System32\notepad.exe")));
        assert!(!is_ours_resolved("WinRustText", "wintools.exe", None, None));
    }

    #[test]
    fn debugger_counts_as_wintools_only_when_it_names_our_exe() {
        assert!(redirected(Some("\"C:\\Program Files\\wintools\\wintools.exe\"")));
        assert!(redirected(Some("\"C:\\Program Files\\wintools\\WINTOOLS.EXE\"")));
        assert!(!redirected(Some("\"C:\\Program Files\\other\\other.exe\"")));
        assert!(!redirected(None));
    }

    #[test]
    fn status_names_whether_our_app_is_the_default() {
        let partial = status_text(true, 4, 6);
        assert!(partial.contains('4') && partial.contains('6'));
        assert_eq!(status_text(true, 6, 6), default_text());
        assert_eq!(status_text(true, 0, 6), other_app());
        assert_eq!(status_text(false, 6, 6), not_installed()); // a missing tool is never "Default"
        assert_ne!(partial, default_text());
    }
}
