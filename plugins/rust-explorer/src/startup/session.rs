//! Opt-in persistence of open tabs across launches (`%APPDATA%\rust-explorer\restore-tabs` + `last-tabs.txt`).
use crate::*;

const MAX_TABS: usize = 64;
const DRIVE_REMOTE: u32 = 4;

pub(crate) struct Restored {
    pub(crate) tabs: Vec<PathBuf>,
    pub(crate) active: usize,
}

fn marker() -> PathBuf { icons_marker().with_file_name("restore-tabs") }
fn file() -> PathBuf { icons_marker().with_file_name("last-tabs.txt") }

pub(crate) fn enabled() -> bool { marker().exists() }

pub(crate) fn toggle() {
    flip_marker(&marker());
    if !enabled() {
        let _ = fs::remove_file(file());
    }
}

fn encode_tab(path: &Path) -> Option<String> {
    if this_pc(path) { return Some(THIS_PC_NS.to_string()); }
    if is_home(path) { return Some(HOME.to_string()); }
    if is_network(path) { return Some(NETWORK.to_string()); }
    if is_bin(path) || sh::is_portable(&path.to_path_buf()) || !path.is_absolute() { return None; }
    let norm = normalize_launch_path(&path.to_string_lossy());
    let text = norm.to_string_lossy();
    if text.is_empty() || text.contains(['\r', '\n']) { return None; }
    Some(text.into_owned())
}

fn serialize(tabs: &[PathBuf], active: usize) -> Option<String> {
    let mut kept = Vec::new();
    let mut kept_active = active;
    for (idx, tab) in tabs.iter().enumerate() {
        if kept.len() >= MAX_TABS { break; }
        match encode_tab(tab) {
            Some(line) => kept.push(line),
            None => if idx < active { kept_active = kept_active.saturating_sub(1); }
        }
    }
    if kept.is_empty() { return None; }
    let kept_active = kept_active.min(kept.len() - 1);
    Some(format!("active={kept_active}\n{}\n", kept.join("\n")))
}

fn parse_with(raw: &str, is_dir: impl Fn(&Path) -> bool) -> Option<Restored> {
    let mut lines = raw.trim_start_matches('\u{feff}').lines().map(str::trim).filter(|l| !l.is_empty()).peekable();
    let saved_active = lines.peek()
        .and_then(|l| l.strip_prefix("active="))
        .and_then(|n| n.parse::<usize>().ok());
    if saved_active.is_some() { lines.next(); }
    let saved_active = saved_active.unwrap_or(0);

    let mut tabs = Vec::new();
    let mut active = saved_active;
    for (idx, line) in lines.enumerate() {
        if tabs.len() >= MAX_TABS { break; }
        let resolved = if is_this_pc_address(line) {
            Some(PathBuf::from(THIS_PC))
        } else if is_home_address(line) {
            Some(PathBuf::from(HOME))
        } else if is_network_address(line) {
            Some(PathBuf::from(NETWORK))
        } else {
            let p = normalize_launch_path(line);
            (!p.as_os_str().is_empty() && p.is_absolute() && is_dir(&p)).then_some(p)
        };
        match resolved {
            Some(dir) => tabs.push(dir),
            None => if idx < saved_active { active = active.saturating_sub(1); }
        }
    }
    if tabs.is_empty() { return None; }
    let active = active.min(tabs.len() - 1);
    Some(Restored { tabs, active })
}

/// Checks saved directories without stalling startup on offline UNC shares or disconnected mapped drives.
fn is_restorable_dir(path: &Path) -> bool {
    use windows_sys::Win32::Storage::FileSystem::{GetDriveTypeW, GetLogicalDrives};
    let Some(raw) = path.to_str() else { return false; };
    let trimmed = raw.strip_prefix(r"\\?\").unwrap_or(raw);
    if trimmed.starts_with(r"\\") {
        return true; // UNC path: restore lazily when the tab is opened instead of blocking startup on SMB
    }
    let b = trimmed.as_bytes();
    if let (Some(&ch), Some(&b':')) = (b.first(), b.get(1)) && ch.is_ascii_alphabetic() {
        let idx = (ch.to_ascii_uppercase() - b'A') as u32;
        if unsafe { GetLogicalDrives() } & (1u32 << idx) == 0 {
            return false; // unmounted drive: skip without disk I/O
        }
        let root = w(&format!("{}:\\", ch.to_ascii_uppercase() as char));
        if unsafe { GetDriveTypeW(root.as_ptr()) } == DRIVE_REMOTE {
            return true; // mapped network drive: restore lazily without blocking startup
        }
    }
    path.is_dir()
}

pub(crate) fn save_if_enabled() {
    if !enabled() || listing::loading() { return; }
    let (tabs, active) = ST.with_borrow(|st| (st.tabs.iter().map(|t| t.dir.clone()).collect::<Vec<_>>(), st.active));
    let path = file();
    match serialize(&tabs, active) {
        Some(text) => {
            if let Some(parent) = path.parent() { let _ = fs::create_dir_all(parent); }
            let _ = winrust_common::user_fs::write_atomic(&path, text);
        }
        None => { let _ = fs::remove_file(&path); }
    }
}

/// Runs on the startup worker thread so checking saved directories never blocks the UI thread.
pub(crate) fn startup_plan() -> (PathBuf, Option<String>, Option<Restored>) {
    if !has_explicit_target()
        && enabled()
        && let Ok(raw) = fs::read_to_string(file())
        && let Some(restored) = parse_with(&raw, is_restorable_dir)
    {
        let dir = restored.tabs[restored.active].clone();
        return (dir, None, Some(restored));
    }
    let (dir, pick) = window_target();
    (dir, pick, None)
}

/// Installs restored tabs into window state on the UI thread before showing the active folder.
pub(crate) fn apply(restored: Restored) {
    let tab = ST.with_borrow_mut(|st| {
        st.tabs = restored.tabs.into_iter().map(Tab::new).collect();
        st.active = restored.active;
        st.tab
    });
    tab_text(tab, 0, "", true);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trips_tabs_and_clamps_active_when_entries_drop() {
        let tabs = vec![
            PathBuf::from(THIS_PC),
            PathBuf::from(r"C:\Work"),
            PathBuf::from(HOME),
            PathBuf::from(r"Z:\Gone"),
        ];
        let raw = serialize(&tabs, 2).expect("non-empty session");
        let restored = parse_with(&raw, |p| p == Path::new(r"C:\Work")).expect("restored");
        assert_eq!(restored.tabs, vec![PathBuf::from(THIS_PC), PathBuf::from(r"C:\Work"), PathBuf::from(HOME)]);
        assert_eq!(restored.active, 2);

        // Dropping an entry before `active` shifts the active index down.
        let shifted = parse_with(&raw, |_| false).expect("special folders remain");
        assert_eq!(shifted.tabs, vec![PathBuf::from(THIS_PC), PathBuf::from(HOME)]);
        assert_eq!(shifted.active, 1);
    }

    #[test]
    fn handles_bom_missing_header_and_empty_result() {
        let parsed = parse_with("\u{feff}C:\\Docs\n", |p| p == Path::new(r"C:\Docs")).expect("parsed");
        assert_eq!(parsed.tabs, vec![PathBuf::from(r"C:\Docs")]);
        assert_eq!(parsed.active, 0);
        assert!(parse_with("active=0\nZ:\\Missing\n", |_| false).is_none());
    }
}
