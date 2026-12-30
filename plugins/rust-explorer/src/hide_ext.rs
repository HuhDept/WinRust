//! rust-explorer: "Hide extensions for known file types" (#4257). Reads Windows' `HideFileExt`
//! with an optional per-user override, and never writes the Windows setting. Rename boxes keep the full name.

use super::*;
use std::{collections::HashMap, sync::{Mutex, OnceLock, atomic::{AtomicBool, AtomicU8, Ordering::Relaxed}}};

const ADVANCED_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Advanced";
const FILE_EXTS_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\FileExts";
const CACHE_LIMIT: usize = 512;
static MODE: AtomicU8 = AtomicU8::new(0); // ExtMode as u8
static SYSTEM_HIDE: AtomicBool = AtomicBool::new(true);
static EXT_INFO: OnceLock<Mutex<HashMap<String, ExtInfo>>> = OnceLock::new();

/// Which rule decides whether extensions are hidden in the file list and on desktop icons.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ExtMode { FollowSystem, Show, Hide }

/// What Windows HKCR says about one extension; injected into the pure decision in tests.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct ExtInfo { pub(crate) known: bool, pub(crate) never_show: bool, pub(crate) always_show: bool }

/// Pure rule: which override the two `%APPDATA%\rust-explorer` markers stand for.
pub(crate) fn mode_of_markers(show: bool, hide: bool) -> ExtMode {
    match (show, hide) {
        (true, _) => ExtMode::Show,
        (_, true) => ExtMode::Hide,
        _ => ExtMode::FollowSystem,
    }
}

/// The final ".ext" suffix of a file name, when there is both a stem and an extension.
pub(crate) fn split_ext(name: &str) -> Option<(&str, &str)> {
    let i = name.rfind('.')?;
    (i > 0 && i + 1 < name.len()).then(|| name.split_at(i))
}

/// Pure: registry facts → extension info. A registered `.ext` key is known even with no default ProgID
/// (many types use OpenWithProgids / UserChoice); per-type flags can sit on the `.ext` key or a ProgID.
pub(crate) fn ext_info_of(key_exists: bool, never_show: bool, always_show: bool) -> ExtInfo {
    ExtInfo { known: key_exists, never_show, always_show }
}

/// Pure rule: whether a file's final extension is hidden. `NeverShowExt` hides even when Windows shows extensions,
/// `AlwaysShowExt` (e.g. `dllfile`) forces showing even when Windows hides them, and the explicit Always-hide
/// override strips any suffix. When both shell flags coexist, showing wins defensively.
pub(crate) fn should_strip(mode: ExtMode, system_hide: bool, info: ExtInfo) -> bool {
    match mode {
        ExtMode::Show => false,
        ExtMode::Hide => true,
        ExtMode::FollowSystem => {
            if info.always_show { false }
            else if info.never_show { true }
            else { system_hide && info.known }
        }
    }
}

/// Pure: the displayed file name for the effective mode, system setting and extension facts. Folders never lose dots.
pub(crate) fn visible_label(name: &str, is_dir: bool, mode: ExtMode, system_hide: bool, info: ExtInfo) -> &str {
    if is_dir || !should_strip(mode, system_hide, info) { return name; }
    split_ext(name).map_or(name, |(stem, _)| stem)
}

/// Pure: a `WM_SETTINGCHANGE` string section that signals shell / file-association changes.
/// `Some("")` is a null-lParam shell broadcast; `None` means a non-string change (e.g. font metrics).
pub(crate) fn association_setting_change(section: Option<&str>) -> bool {
    match section {
        Some("") => true,
        Some(s) => ["shellstate", "associations", "software\\microsoft\\windows\\currentversion\\explorer\\fileexts"]
            .contains(&s.to_ascii_lowercase().as_str()),
        None => false,
    }
}

/// Pure: a cleared extension cache needs a repaint only if labels had been cached or the effective mode changed.
pub(crate) fn should_reapply(effective_changed: bool, cache_had_entries: bool) -> bool {
    effective_changed || cache_had_entries
}

/// The full file name for a rename box (search hits carry whole paths); never hides an extension.
pub(crate) fn rename_label(name: &str) -> String {
    Path::new(name).file_name().and_then(|n| n.to_str()).unwrap_or(name).to_string()
}

fn marker(name: &str) -> PathBuf { mixed_marker().with_file_name(name) }

/// Absent means hidden, matching Windows' own default when `HideFileExt` is not set.
fn system_hide() -> bool { winrust_common::reg::get_dword(ADVANCED_KEY, "HideFileExt").unwrap_or(1) != 0 }

/// ProgIDs that may carry `AlwaysShowExt` / `NeverShowExt` for `.ext`: the default value, UserChoice and OpenWithProgids.
fn progids(ext_key: &str, ext: &str) -> Vec<String> {
    let mut out = vec![];
    let push = |out: &mut Vec<String>, s: String| {
        let s = s.trim().to_string();
        if !s.is_empty() && !out.contains(&s) { out.push(s); }
    };
    if let Some(p) = winrust_common::reg::get_text(ext_key, "") { push(&mut out, p); }
    if let Some(p) = winrust_common::reg::get_text(&format!(r"{FILE_EXTS_KEY}\.{ext}\UserChoice"), "ProgId") {
        push(&mut out, p);
    }
    for (name, _, _) in winrust_common::reg::values(&format!(r"{ext_key}\OpenWithProgids")) {
        if !name.is_empty() { push(&mut out, name); }
    }
    out
}

/// HKCR extension registration and per-type flags; unregistered suffixes stay visible.
fn query_ext_info(ext: &str) -> ExtInfo {
    let ext_key = format!(r"HKCR\.{ext}");
    let key_exists = winrust_common::reg::exists(&ext_key, None);
    let mut never_show = winrust_common::reg::exists(&ext_key, Some("NeverShowExt"));
    let mut always_show = winrust_common::reg::exists(&ext_key, Some("AlwaysShowExt"));
    for progid in progids(&ext_key, ext) {
        let pk = format!(r"HKCR\{progid}");
        never_show |= winrust_common::reg::exists(&pk, Some("NeverShowExt"));
        always_show |= winrust_common::reg::exists(&pk, Some("AlwaysShowExt"));
    }
    ext_info_of(key_exists, never_show, always_show)
}

/// Bounded cache: `display_label` runs once per visible row per paint, so HKCR is queried once per distinct extension.
fn ext_info(ext: &str) -> ExtInfo {
    let mut map = EXT_INFO.get_or_init(|| Mutex::new(HashMap::new())).lock().unwrap_or_else(|e| e.into_inner());
    if map.len() > CACHE_LIMIT { map.clear(); }
    let key = ext.to_ascii_lowercase();
    *map.entry(key.clone()).or_insert_with(|| query_ext_info(&key))
}

fn current_mode() -> ExtMode {
    match MODE.load(Relaxed) {
        1 => ExtMode::Show,
        2 => ExtMode::Hide,
        _ => ExtMode::FollowSystem,
    }
}

/// The display name of a row under the current mode; only consults HKCR in FollowSystem mode.
pub(crate) fn visible(name: &str, is_dir: bool) -> &str {
    let mode = current_mode();
    let info = if !is_dir && mode == ExtMode::FollowSystem {
        split_ext(name).map_or(ExtInfo::default(), |(_, ext)| ext_info(ext.trim_start_matches('.')))
    } else {
        ExtInfo::default()
    };
    visible_label(name, is_dir, mode, SYSTEM_HIDE.load(Relaxed), info)
}

/// Re-reads Windows' `HideFileExt` and the override; returns whether the effective mode changed. Folder loads use
/// this; the HKCR extension cache survives navigation and is cleared on association/setting changes.
pub(crate) fn reload() -> bool { reload_state() }

/// Like `reload`, for a shell/association `WM_SETTINGCHANGE`: reports whether already-rendered labels need a repaint.
pub(crate) fn reload_for_setting_change() -> bool {
    let changed = reload_state();
    let had_cache = clear_ext_cache();
    should_reapply(changed, had_cache)
}

fn reload_state() -> bool {
    let mode = mode_of_markers(marker("ext-show").exists(), marker("ext-hide").exists());
    let sys = system_hide();
    MODE.swap(mode as u8, Relaxed) != mode as u8 || SYSTEM_HIDE.swap(sys, Relaxed) != sys
}

fn clear_ext_cache() -> bool {
    match EXT_INFO.get_or_init(|| Mutex::new(HashMap::new())).lock() {
        Ok(mut m) => { let had = !m.is_empty(); m.clear(); had }
        Err(e) => { let mut m = e.into_inner(); let had = !m.is_empty(); m.clear(); had }
    }
}

/// Applies a changed state to this window: fresh labels in the list, grouped icons, details pane, desktop and fences.
pub(crate) unsafe fn apply(h: HWND) {
    unsafe {
        ui::dismiss_tip();
        if desk() {
            desk_alpha::clear_label_cache();
            fences::refresh_look(h);
            let list = ST.with_borrow(|st| st.list);
            if !list.is_null() { desk_alpha::request_render(list); }
        } else {
            reload_kept(h);
        }
        details::refresh();
    }
}

/// Forces the cached mode and system setting for a test and restores them on drop.
#[cfg(test)]
pub(crate) fn force_for_test(mode: ExtMode, system_hide: bool) -> impl Drop {
    use std::sync::{Mutex, MutexGuard};
    static LOCK: Mutex<()> = Mutex::new(());
    struct Guard { _lock: MutexGuard<'static, ()>, mode: u8, sys: bool }
    impl Drop for Guard {
        fn drop(&mut self) {
            MODE.store(self.mode, Relaxed);
            SYSTEM_HIDE.store(self.sys, Relaxed);
        }
    }
    let lock = LOCK.lock().unwrap_or_else(|e| e.into_inner());
    let prev = (MODE.swap(mode as u8, Relaxed), SYSTEM_HIDE.swap(system_hide, Relaxed));
    Guard { _lock: lock, mode: prev.0, sys: prev.1 }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn info(known: bool, never_show: bool, always_show: bool) -> ExtInfo {
        ext_info_of(known, never_show, always_show)
    }

    #[test]
    fn override_decides_or_follows_windows() {
        assert_eq!(mode_of_markers(false, false), ExtMode::FollowSystem);
        assert_eq!(mode_of_markers(true, false), ExtMode::Show);
        assert_eq!(mode_of_markers(false, true), ExtMode::Hide);
        assert_eq!(mode_of_markers(true, true), ExtMode::Show);
    }

    #[test]
    fn defaultless_hkcr_registration_still_counts_as_known() {
        // .pdf/.docx/.json/.md/.csv/.xml commonly have no default ProgID, only OpenWithProgids.
        let defaultless = ext_info_of(true, false, false);
        assert!(defaultless.known);
        assert_eq!(visible_label("report.pdf", false, ExtMode::FollowSystem, true, defaultless), "report");
        assert_eq!(visible_label("notes.md", false, ExtMode::FollowSystem, true, defaultless), "notes");
        let unregistered = ext_info_of(false, false, false);
        assert!(!unregistered.known);
        assert_eq!(visible_label("data.xyz123", false, ExtMode::FollowSystem, true, unregistered), "data.xyz123");
    }

    #[test]
    fn follow_system_hides_only_registered_extensions_and_honors_shell_flags() {
        let fs = ExtMode::FollowSystem;
        // Windows hides extensions: known types lose only their final extension, unknown ones stay intact.
        assert_eq!(visible_label("report.txt", false, fs, true, info(true, false, false)), "report");
        assert_eq!(visible_label("archive.tar.gz", false, fs, true, info(true, false, false)), "archive.tar");
        assert_eq!(visible_label("data.xyz123", false, fs, true, info(false, false, false)), "data.xyz123");
        assert_eq!(visible_label("setup-1.2.3", false, fs, true, info(false, false, false)), "setup-1.2.3");
        assert_eq!(visible_label("v1.0", false, fs, true, info(false, false, false)), "v1.0");
        assert_eq!(visible_label(".gitignore", false, fs, true, info(false, false, false)), ".gitignore");
        assert_eq!(visible_label("foo.", false, fs, true, info(false, false, false)), "foo.");
        assert_eq!(visible_label("README", false, fs, true, info(false, false, false)), "README");
        // NeverShowExt hides even when Windows shows extensions; AlwaysShowExt (dllfile) keeps .dll visible when hidden.
        assert_eq!(visible_label("report.txt", false, fs, false, info(true, false, false)), "report.txt");
        assert_eq!(visible_label("Steam.lnk", false, fs, false, info(true, true, false)), "Steam");
        assert_eq!(visible_label("Steam.lnk", false, fs, true, info(true, true, false)), "Steam");
        assert_eq!(visible_label("app.dll", false, fs, true, info(true, false, true)), "app.dll");
        assert_eq!(visible_label("app.dll", false, fs, false, info(true, false, true)), "app.dll");
        // Defensive precedence when both shell flags are present: showing wins.
        assert_eq!(visible_label("both.abc", false, fs, true, info(true, true, true)), "both.abc");
        assert_eq!(visible_label("data.xyz123", false, fs, false, info(false, false, false)), "data.xyz123");
        // Folders never lose a dotted suffix, whatever the flags.
        assert_eq!(visible_label("photos.2024", true, fs, true, info(true, false, false)), "photos.2024");
        assert_eq!(visible_label("photos.2024", true, fs, true, info(true, true, false)), "photos.2024");
    }

    #[test]
    fn explicit_modes_override_windows_and_known_type_lookup() {
        assert_eq!(visible_label("report.txt", false, ExtMode::Show, true, info(true, true, false)), "report.txt");
        assert_eq!(visible_label("report.txt", false, ExtMode::Hide, false, info(false, false, false)), "report");
        assert_eq!(visible_label("data.xyz123", false, ExtMode::Hide, false, info(false, false, false)), "data");
        assert_eq!(visible_label("setup-1.2.3", false, ExtMode::Hide, true, info(false, false, false)), "setup-1.2");
        assert_eq!(visible_label("archive.tar.gz", false, ExtMode::Hide, true, info(true, false, false)), "archive.tar");
        assert_eq!(visible_label("app.dll", false, ExtMode::Hide, true, info(true, false, true)), "app");
        assert_eq!(visible_label("photos.2024", true, ExtMode::Hide, true, info(false, false, false)), "photos.2024");
        assert_eq!(visible_label(".gitignore", false, ExtMode::Hide, true, info(false, false, false)), ".gitignore");
        assert_eq!(visible_label("foo.", false, ExtMode::Hide, true, info(false, false, false)), "foo.");
        assert_eq!(split_ext("report.txt"), Some(("report", ".txt")));
        assert_eq!(split_ext(".gitignore"), None);
        assert_eq!(split_ext("foo."), None);
    }

    #[test]
    fn association_invalidation_only_reapplies_when_labels_were_cached() {
        assert!(!should_reapply(false, false));
        assert!(should_reapply(false, true));
        assert!(should_reapply(true, false));
        assert!(association_setting_change(Some("")));
        assert!(association_setting_change(Some("ShellState")));
        assert!(association_setting_change(Some("Associations")));
        assert!(!association_setting_change(None));
        assert!(!association_setting_change(Some("SPI_SETNONCLIENTMETRICS")));
        assert!(!association_setting_change(Some("WindowsThemeElement")));
    }

    #[test]
    fn rename_label_keeps_the_extension_and_takes_the_file_name_of_a_path() {
        assert_eq!(rename_label("report.txt"), "report.txt");
        assert_eq!(rename_label("Steam.lnk"), "Steam.lnk");
        assert_eq!(rename_label(r"C:\Users\me\Documents\report.txt"), "report.txt");
    }
}
