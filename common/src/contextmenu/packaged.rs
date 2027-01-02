//! Packaged app extensions registered through `windows.fileExplorerContextMenus`.
//! The Shell exposes them through the internal WinRT catalog `Windows.Internal.FileExplorerAppExtension`.

use std::{
    collections::{HashMap, HashSet},
    ptr,
    sync::Mutex,
    time::{Duration, Instant},
};
use windows::{
    core::{GUID, HSTRING, IInspectable, Interface},
    Foundation::{Collections::IPropertySet, IPropertyValue},
    Win32::System::WinRT::RoGetActivationFactory,
};

mod abi;
use abi::*;

const WAIT_FOR_STATE_REPOSITORY: u32 = 1;
const CACHE_TTL: Duration = Duration::from_secs(60);

/// One verb from a packaged app's manifest for the selected item type.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PackagedCommand {
    pub clsid: String,
    pub verb: String,
    pub display_name: String,
    pub package_full_name: String,
    pub logo: Option<String>,
    pub static_display_name: Option<String>,
    pub static_icon_path: Option<String>,
}

fn format_guid(guid: GUID) -> String {
    format!(
        "{{{:08X}-{:04X}-{:04X}-{:02X}{:02X}-{:02X}{:02X}{:02X}{:02X}{:02X}{:02X}}}",
        guid.data1, guid.data2, guid.data3,
        guid.data4[0], guid.data4[1], guid.data4[2], guid.data4[3],
        guid.data4[4], guid.data4[5], guid.data4[6], guid.data4[7],
    )
}

fn lookup(props: &IPropertySet, key: &str) -> Option<IInspectable> {
    props.Lookup(&HSTRING::from(key)).ok()
}

fn lookup_guid(props: &IPropertySet, key: &str) -> Option<GUID> {
    let pv: IPropertyValue = lookup(props, key)?.cast().ok()?;
    pv.GetGuid().ok()
}

fn lookup_string(props: &IPropertySet, key: &str) -> Option<String> {
    let pv: IPropertyValue = lookup(props, key)?.cast().ok()?;
    pv.GetString().ok().map(|s| s.to_string_lossy()).filter(|s| !s.is_empty())
}

enum Extension {
    V1(IFileExplorerAppExtension),
    V2(IFileExplorerAppExtension2),
}

impl Extension {
    fn display_name(&self) -> String {
        let mut raw = ptr::null_mut();
        let hr = unsafe {
            match self {
                Self::V1(e) => e.get_display_name(&mut raw),
                Self::V2(e) => e.get_display_name(&mut raw),
            }
        };
        if hr.is_ok() { unsafe { take_hstring(raw) }.map(|s| s.to_string_lossy()).unwrap_or_default() } else { String::new() }
    }

    fn package_full_name(&self) -> String {
        let mut raw = ptr::null_mut();
        let hr = unsafe {
            match self {
                Self::V1(e) => e.get_package_full_name(&mut raw),
                Self::V2(e) => e.get_package_full_name(&mut raw),
            }
        };
        if hr.is_ok() { unsafe { take_hstring(raw) }.map(|s| s.to_string_lossy()).unwrap_or_default() } else { String::new() }
    }

    fn logo(&self) -> Option<String> {
        let mut raw = ptr::null_mut();
        let hr = unsafe {
            match self {
                Self::V1(e) => e.get_logo(&mut raw),
                Self::V2(e) => e.get_logo(&mut raw),
            }
        };
        if hr.is_ok() { unsafe { take_hstring(raw) }.map(|s| s.to_string_lossy()).filter(|s| !s.is_empty()) } else { None }
    }

    fn verbs(&self) -> Option<IPropertySetVectorView> {
        let mut raw = ptr::null_mut();
        let hr = unsafe {
            match self {
                Self::V1(e) => e.get_verbs(WAIT_FOR_STATE_REPOSITORY, &mut raw),
                Self::V2(e) => e.get_verbs(WAIT_FOR_STATE_REPOSITORY, &mut raw),
            }
        };
        if hr.is_ok() { unsafe { from_raw(raw) } } else { None }
    }
}

enum ExtensionVector {
    V1(IFileExplorerAppExtensionVectorView),
    V2(IFileExplorerAppExtensionVectorView2),
}

impl ExtensionVector {
    fn len(&self) -> u32 {
        let mut size = 0u32;
        let hr = unsafe {
            match self {
                Self::V1(v) => v.get_size(&mut size),
                Self::V2(v) => v.get_size(&mut size),
            }
        };
        if hr.is_ok() { size } else { 0 }
    }

    fn get(&self, index: u32) -> Option<Extension> {
        let mut raw = ptr::null_mut();
        match self {
            Self::V1(v) => {
                if unsafe { v.get_at(index, &mut raw) }.is_err() { return None; }
                unsafe { from_raw(raw) }.map(Extension::V1)
            }
            Self::V2(v) => {
                if unsafe { v.get_at(index, &mut raw) }.is_err() { return None; }
                unsafe { from_raw(raw) }.map(Extension::V2)
            }
        }
    }
}

fn commands_from_vector(vector: ExtensionVector) -> Vec<PackagedCommand> {
    let mut out = Vec::new();
    let mut seen: HashSet<(String, String)> = HashSet::new();
    for index in 0..vector.len().min(64) {
        let Some(ext) = vector.get(index) else { continue };
        let display_name = ext.display_name();
        let package_full_name = ext.package_full_name();
        let logo = ext.logo();
        let Some(verbs) = ext.verbs() else { continue };
        let mut count = 0u32;
        if unsafe { verbs.get_size(&mut count) }.is_err() { continue; }
        for verb_index in 0..count.min(64) {
            let mut raw = ptr::null_mut();
            if unsafe { verbs.get_at(verb_index, &mut raw) }.is_err() { continue; }
            let Some(props) = (unsafe { from_raw::<IPropertySet>(raw) }) else { continue };
            let Some(guid) = lookup_guid(&props, "Verb") else { continue };
            if guid == GUID::zeroed() { continue; }
            let clsid = format_guid(guid);
            let verb = lookup_string(&props, "Id").unwrap_or_default();
            if !seen.insert((clsid.clone(), verb.clone())) { continue; }
            out.push(PackagedCommand {
                clsid,
                verb,
                display_name: display_name.clone(),
                package_full_name: package_full_name.clone(),
                logo: logo.clone(),
                static_display_name: lookup_string(&props, "StaticDisplayName"),
                static_icon_path: lookup_string(&props, "StaticIconPath"),
            });
        }
    }
    out
}

fn query_catalog(item_type: Option<&str>) -> Vec<PackagedCommand> {
    let factory = unsafe {
        RoGetActivationFactory::<IFileExplorerAppExtensionStatics>(&HSTRING::from("Windows.Internal.FileExplorerAppExtension"))
    };
    let Ok(factory) = factory else { return Vec::new() };
    let mut raw = ptr::null_mut();
    let hr = unsafe {
        match item_type {
            Some(item_type) => {
                let input = HSTRING::from(item_type);
                factory.get_extensions(hstring_raw(&input), WAIT_FOR_STATE_REPOSITORY, &mut raw)
            }
            None => factory.get_all_extensions(WAIT_FOR_STATE_REPOSITORY, &mut raw),
        }
    };
    if hr.is_err() { return Vec::new(); }
    let Some(object) = (unsafe { from_raw::<IInspectable>(raw) }) else { return Vec::new() };
    if let Ok(v2) = object.cast::<IFileExplorerAppExtensionVectorView2>() {
        commands_from_vector(ExtensionVector::V2(v2))
    } else if let Ok(v1) = object.cast::<IFileExplorerAppExtensionVectorView>() {
        commands_from_vector(ExtensionVector::V1(v1))
    } else {
        Vec::new()
    }
}

fn cache() -> &'static Mutex<HashMap<String, (Instant, Vec<PackagedCommand>)>> {
    static CACHE: std::sync::LazyLock<Mutex<HashMap<String, (Instant, Vec<PackagedCommand>)>>> =
        std::sync::LazyLock::new(|| Mutex::new(HashMap::new()));
    &CACHE
}

fn cached(key: &str, load: impl FnOnce() -> Vec<PackagedCommand>) -> Vec<PackagedCommand> {
    if let Ok(map) = cache().lock()
        && let Some((at, list)) = map.get(key)
        && at.elapsed() < CACHE_TTL
    {
        return list.clone();
    }
    let list = load();
    if let Ok(mut map) = cache().lock() {
        map.insert(key.to_string(), (Instant::now(), list.clone()));
    }
    list
}

/// Packaged app commands registered for one Explorer item type (`*`, `.jpg`, `Directory`, `Drive`, ...).
pub fn commands_for_item_type(item_type: &str) -> Vec<PackagedCommand> {
    let key = format!("item:{}", item_type.to_ascii_lowercase());
    cached(&key, || query_catalog(Some(item_type)))
}

/// Every registered packaged app command, deduplicated by class and verb.
pub fn all_packaged_commands() -> Vec<PackagedCommand> {
    cached("all", || {
        let mut list = query_catalog(None);
        let mut seen: HashSet<(String, String)> = list.iter().map(|c| (c.clsid.clone(), c.verb.clone())).collect();
        // GetAllExtensions covers file associations; folder and background registrations come from the item types.
        for item_type in ["*", "Directory", "Directory\\Background", "Drive", "Folder", "AllFilesystemObjects"] {
            for command in query_catalog(Some(item_type)) {
                if seen.insert((command.clsid.clone(), command.verb.clone())) { list.push(command); }
            }
        }
        list.sort_by(|a, b| {
            a.display_name.to_lowercase().cmp(&b.display_name.to_lowercase())
                .then_with(|| a.clsid.cmp(&b.clsid))
                .then_with(|| a.verb.cmp(&b.verb))
        });
        list
    })
}

/// Commands that apply to every selected item. Each inner vector holds the item types to query for one item.
pub fn commands_for_selection(item_types_per_item: &[Vec<String>]) -> Vec<PackagedCommand> {
    let mut common: Option<Vec<PackagedCommand>> = None;
    for item_types in item_types_per_item {
        let mut by_key: HashMap<(String, String), PackagedCommand> = HashMap::new();
        for item_type in item_types {
            for command in commands_for_item_type(item_type) {
                by_key.entry((command.clsid.clone(), command.verb.clone())).or_insert(command);
            }
        }
        match &mut common {
            None => common = Some(by_key.into_values().collect()),
            Some(list) => list.retain(|c| by_key.contains_key(&(c.clsid.clone(), c.verb.clone()))),
        }
        if common.as_ref().is_some_and(Vec::is_empty) { break; }
    }
    let mut list = common.unwrap_or_default();
    list.sort_by(|a, b| {
        a.display_name.to_lowercase().cmp(&b.display_name.to_lowercase())
            .then_with(|| a.clsid.cmp(&b.clsid))
            .then_with(|| a.verb.cmp(&b.verb))
    });
    list
}

/// True when Windows registers `clsid` as a packaged COM class.
pub fn is_packaged_extension(clsid: &str) -> bool {
    let Some(clsid) = super::canonical_clsid(clsid) else { return false };
    crate::reg::exists(&format!(r"HKCR\PackagedCom\ClassIndex\{clsid}"), None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn guid_formatting_is_canonical_uppercase() {
        let guid = GUID::from_u128(0xca6cc9f1_867a_481e_951e_a28c5e4f01ea);
        assert_eq!(format_guid(guid), "{CA6CC9F1-867A-481E-951E-A28C5E4F01EA}");
        assert_eq!(super::super::canonical_clsid(&format_guid(guid)).as_deref(), Some("{CA6CC9F1-867A-481E-951E-A28C5E4F01EA}"));
    }
}
