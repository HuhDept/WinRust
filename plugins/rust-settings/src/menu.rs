//! The right-click menu (#300): the COM extensions programs add to it, each of which Windows skips when its CLSID is listed
//! under "Shell Extensions\Blocked". Only the HKCU list is written, so turning a row back on undoes it completely.
//! Our entries carry the data "WinRust": uninstalling rust-settings removes exactly those (src/install/tools.rs).
//! shortcut: only COM handlers (7-Zip, antivirus, cloud drives...), not the plain "shell\verb" entries; add them if asked.

pub(crate) const QUICK_PILL_RIGHT: i32 = 80;
pub(crate) const QUICK_PILL_W: i32 = 116;

mod detail;
mod installed;
mod groups;
mod labels;
pub(crate) use groups::{Group, rows};
mod known;
pub(crate) mod custom_ui;
mod ui;

use crate::sys;
use std::{cell::RefCell, collections::{HashMap, HashSet}};
use windows_sys::Win32::{Foundation::ERROR_SUCCESS, System::Registry::*};
use winrust_common::contextmenu as cm;

pub use detail::Detail;
pub(crate) use ui::{activate, click, click_detail, keyboard, refocus};

const BLOCKED: &str = r"Software\Microsoft\Windows\CurrentVersion\Shell Extensions\Blocked";
const ROOTS: [&str; 6] = ["*", "AllFilesystemObjects", "Directory", r"Directory\Background", "Folder", "Drive"];

thread_local! {
    /// What is known about each handler (module, program, company, function...), kept between page rebuilds.
    static FACTS: RefCell<HashMap<String, detail::Facts>> = RefCell::new(HashMap::new());
    /// The CLSID of the handler whose details are open on the Right-click menu page.
    static OPEN: RefCell<Option<String>> = const { RefCell::new(None) };
}

/// Whether the details of `clsid` are open.
pub fn is_open(clsid: &str) -> bool {
    OPEN.with_borrow(|o| o.as_deref() == Some(clsid))
}

/// Opens or closes the details of `clsid`.
pub fn toggle_open(clsid: &str) {
    OPEN.with_borrow_mut(|o| *o = if o.as_deref() == Some(clsid) { None } else { Some(clsid.to_string()) });
}

pub(super) fn bare_clsid(clsid: &str) -> &str { clsid.trim_end_matches('-') }

/// `%SystemRoot%\...` DLL paths as the registry stores them.
pub(super) fn expand_env(s: &str) -> String {
    let (mut out, mut rest) = (String::new(), s);
    while let Some(a) = rest.find('%') {
        out.push_str(&rest[..a]);
        let tail = &rest[a + 1..];
        let Some(b) = tail.find('%') else { out.push_str(&rest[a..]); return out; };
        out.push_str(&std::env::var(&tail[..b]).unwrap_or_else(|_| format!("%{}%", &tail[..b])));
        rest = &tail[b + 1..];
    }
    out.push_str(rest);
    out
}

/// The readable title the page shows: the handler's own key name ("7-Zip"), a bare CLSID's class name, or a third-party
/// module's FileDescription/ProductName. An installed program's name or the module's file stem are the last resorts.
fn display_name(key: &str, clsid: &str, module_path: &str, label: Option<&str>, program: &str) -> String {
    let id = bare_clsid(clsid);
    let base = if key.starts_with('{') {
        sys::string(HKEY_CLASSES_ROOT, &format!(r"CLSID\{}", id), "").filter(|s| !s.is_empty()).unwrap_or_else(|| key.to_string())
    } else { key.to_string() };
    // a third-party module's own description reads better than "HRShell" / "AABdzCtx"; Windows' modules keep the key name
    if !module_path.is_empty() && !detail::is_system_path(module_path)
        && let Some(name) = label { return name.to_string(); }
    if !base.is_empty() && !base.starts_with('{') { return base; }
    if !program.is_empty() { return program.to_string(); }
    if !module_path.is_empty()
        && let Some(stem) = std::path::Path::new(module_path).file_stem().and_then(|s| s.to_str()).filter(|s| !s.is_empty()) {
            return stem.to_string();
        }
    if base.is_empty() { clsid.to_string() } else { base }
}

/// A handler CLSID in canonical form. Some installers write an extra dash ("{...-}") and Windows still loads them,
/// so any 32 hex digits in a braced GUID are accepted and written in the one spelling the Blocked list expects.
pub(super) fn canonical_clsid(raw: &str) -> Option<String> {
    let raw = raw.trim();
    if !raw.starts_with('{') || !raw.ends_with('}') { return None; }
    let inner = &raw[1..raw.len() - 1];
    if !inner.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-') { return None; }
    let hex: String = inner.chars().filter(|c| *c != '-').collect();
    if hex.len() != 32 { return None; }
    let up = hex.to_ascii_uppercase();
    Some(format!("{{{}-{}-{}-{}-{}}}", &up[0..8], &up[8..12], &up[12..16], &up[16..20], &up[20..32]))
}

/// A handler's CLSID: the key's default value, or the key's own name.
fn clsid_of(key: &str, value: Option<&str>) -> Option<String> {
    [value.unwrap_or(""), key].into_iter().find_map(canonical_clsid)
}

fn blocked(root: HKEY, clsid: &str) -> bool {
    sys::string(root, BLOCKED, clsid).is_some()
}

/// One right-click menu extension: the title and subtitle of its row, its switch state, and the lines shown when the row
/// is expanded (program, company, function, file with its folder button, version, description, registry key).
pub struct Entry {
    pub name: String,
    /// Only show a second line when it explains the command.
    pub subtitle: String,
    pub registered: String,
    pub clsid: String,
    pub on: bool,
    pub cloud: bool,
    pub builtin: bool,
    pub placement: Option<cm::ExtensionPlacement>,
    pub details: Vec<Detail>,
}

/// Cycles where an app extension appears in the quick menu (Off, In menu, Submenu).
pub(crate) fn cycle_placement(clsid: &str, cloud: bool) {
    if let Err(e) = cm::cycle_extension_placement(clsid, cloud) {
        crate::input::note(e.to_string());
    }
}

/// Every handler once, by name. The ones blocked for all users (HKLM) are left out: they can't be turned on from here.
pub fn entries() -> Vec<(Option<Group>, Entry)> {
    let mut seen: HashMap<String, String> = HashMap::new();
    let mut order: Vec<String> = vec![];
    let placements: HashMap<String, cm::ExtensionPlacement> = cm::load_extensions()
        .into_iter().map(|c| (c.clsid.to_ascii_lowercase(), c.placement)).collect();
    for r in ROOTS {
        let base = format!(r"{r}\shellex\ContextMenuHandlers");
        for key in sys::subkeys(HKEY_CLASSES_ROOT, &base) {
            let value = sys::string(HKEY_CLASSES_ROOT, &format!(r"{base}\{key}"), "");
            let Some(clsid) = clsid_of(&key, value.as_deref()) else { continue };
            if seen.contains_key(&clsid) { continue; }
            if blocked(HKEY_LOCAL_MACHINE, &clsid) { continue; }
            seen.insert(clsid.clone(), key);
            order.push(clsid);
        }
    }
    let mut out: Vec<(Option<Group>, Entry)> = order.into_iter().map(|clsid| {
        let key = &seen[&clsid];
        let facts = FACTS.with_borrow_mut(|cache| {
            if let Some(f) = cache.get(&clsid) { return f.clone(); }
            let f = detail::facts(key, &clsid);
            cache.insert(clsid.clone(), f.clone());
            f
        });
        let (group, name, subtitle) = labels::present(&facts);
        (group, Entry {
            details: detail::details(&facts, &name, &subtitle),
            name, subtitle, registered: facts.name.clone(),
            clsid: clsid.clone(),
            on: !blocked(HKEY_CURRENT_USER, &clsid),
            cloud: known::is_cloud_storage(&clsid, &facts.name, &facts.program, &facts.path, &facts.package),
            builtin: !facts.path.is_empty() && detail::is_system_path(&facts.path),
            placement: placements.get(&clsid.to_ascii_lowercase()).copied(),
        })
    }).collect();
    let mut packaged_seen: HashSet<String> = HashSet::new();
    for command in cm::all_packaged_commands() {
        let clsid = command.clsid.clone();
        if seen.contains_key(&clsid) || !packaged_seen.insert(clsid.clone()) { continue; }
        if blocked(HKEY_LOCAL_MACHINE, &clsid) { continue; }
        let name = [command.display_name.as_str(), command.static_display_name.as_deref().unwrap_or(""), command.package_full_name.as_str(), clsid.as_str()]
            .into_iter()
            .find(|s| !s.is_empty())
            .unwrap_or(&clsid)
            .to_string();
        let mut details = Vec::new();
        if let Some(feature) = known::describe(&clsid) {
            details.push(Detail::Info(tr!("rust_settings.function").into(), feature.to_string()));
        }
        if !command.package_full_name.is_empty() {
            details.push(Detail::Info(tr!("rust_settings.server_package").into(), command.package_full_name.clone()));
        }
        details.push(Detail::Info(tr!("rust_settings.registry_key").into(), format!(r"HKCR\PackagedCom\ClassIndex\{clsid}")));
        out.push((None, Entry {
            registered: command.package_full_name.clone(),
            name: name.clone(),
            subtitle: tr!("rust_settings.packaged_app").to_string(),
            details,
            clsid: clsid.clone(),
            on: !blocked(HKEY_CURRENT_USER, &clsid),
            cloud: known::is_cloud_storage(&clsid, &name, "", "", &command.package_full_name),
            builtin: false,
            placement: placements.get(&clsid.to_ascii_lowercase()).copied(),
        }));
    }
    out.sort_by_key(|(_, e)| e.name.to_lowercase());
    out
}

pub fn set(clsid: &str, on: bool) -> bool {
    unsafe {
        if on {
            RegDeleteKeyValueW(HKEY_CURRENT_USER, sys::wide(BLOCKED).as_ptr(), sys::wide(clsid).as_ptr()) == ERROR_SUCCESS
        } else {
            let data = sys::wide("WinRust");
            let rc = RegSetKeyValueW(HKEY_CURRENT_USER, sys::wide(BLOCKED).as_ptr(), sys::wide(clsid).as_ptr(), REG_SZ, data.as_ptr() as _, (data.len() * 2) as u32);
            rc == ERROR_SUCCESS
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{clsid_of, canonical_clsid, display_name};

    #[test]
    fn the_clsid_is_the_value_or_the_key_name() {
        let id = "{23170F69-40C1-278A-1000-000100020000}";
        assert_eq!(clsid_of("7-Zip", Some(id)).as_deref(), Some(id));
        assert_eq!(clsid_of(&id.to_lowercase(), None).as_deref(), Some(id));
        assert_eq!(clsid_of("Broken", Some("not a clsid")), None);
    }

    #[test]
    fn a_trailing_dash_inside_the_braces_is_still_the_same_clsid() {
        let id = "{23170F69-40C1-278A-1000-000100020000}";
        assert_eq!(canonical_clsid("{23170F69-40C1-278A-1000-000100020000-}").as_deref(), Some(id));
        assert_eq!(canonical_clsid(id.to_lowercase().as_str()).as_deref(), Some(id));
        assert_eq!(canonical_clsid("{23170F69-40C1-278A-1000-00010002000}"), None);
    }

    #[test]
    fn display_names_fall_back_from_key_to_program_to_file_stem() {
        let id = "{11111111-2222-3333-4444-555555555555}";
        assert_eq!(display_name("7-Zip", id, r"C:\Program Files\7-Zip\7-zip.dll", Some("7-Zip Shell Extension"), "7-Zip"), "7-Zip Shell Extension");
        assert_eq!(display_name(id, id, r"C:\Windows\System32\shell32.dll", Some("Windows Shell"), "Microsoft Windows"), "Microsoft Windows");
        assert_eq!(display_name("HRShell", id, r"C:\Windows\System32\shell32.dll", Some("Windows Shell"), ""), "HRShell");
        assert_eq!(display_name(id, id, "", None, "Some Program"), "Some Program");
        assert_eq!(display_name(id, id, r"C:\Apps\foo\bar.dll", None, ""), "bar");
    }
}
