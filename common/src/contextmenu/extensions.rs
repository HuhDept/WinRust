//! Placement of registered shell extensions in the quick context menu (`%APPDATA%\WinRust\context-menu-extensions.txt`).
//! Settings writes it; rust-explorer reads it to build the App extensions and Cloud storage submenus.

use crate::user_fs;
use std::{collections::BTreeMap, path::PathBuf};

/// Where a selected shell extension appears in the quick menu.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ExtensionPlacement {
    InMenu,
    Submenu,
    CloudSubmenu,
}

impl ExtensionPlacement {
    pub fn key(self) -> &'static str {
        match self { Self::InMenu => "menu", Self::Submenu => "submenu", Self::CloudSubmenu => "cloud" }
    }

    pub fn from_key(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "menu" | "direct" | "inline" => Some(Self::InMenu),
            "submenu" => Some(Self::Submenu),
            "cloud" | "cloud_submenu" => Some(Self::CloudSubmenu),
            _ => None,
        }
    }

    pub fn is_submenu(self) -> bool { matches!(self, Self::Submenu | Self::CloudSubmenu) }
}

#[derive(Clone, PartialEq, Eq, Debug)]
pub struct ExtensionChoice {
    pub clsid: String,
    pub placement: ExtensionPlacement,
}

/// `{xxxxxxxx-xxxx-xxxx-xxxx-xxxxxxxxxxxx}` in the spelling used by the Shell Extensions Blocked list.
pub fn canonical_clsid(raw: &str) -> Option<String> {
    let raw = raw.trim();
    let inner = raw.strip_prefix('{')?.strip_suffix('}')?;
    if !inner.bytes().all(|b| b.is_ascii_hexdigit() || b == b'-') { return None; }
    let hex: String = inner.chars().filter(|c| *c != '-').collect();
    if hex.len() != 32 { return None; }
    let up = hex.to_ascii_uppercase();
    Some(format!("{{{}-{}-{}-{}-{}}}", &up[0..8], &up[8..12], &up[12..16], &up[16..20], &up[20..32]))
}

/// Parses the placement file. Unknown keys, bad CLSIDs, and blank lines are ignored.
pub fn parse_extensions(text: &str) -> Vec<ExtensionChoice> {
    let mut map = BTreeMap::new();
    for raw in text.lines() {
        let line = raw.trim();
        if line.is_empty() || line.starts_with('#') { continue; }
        let Some((clsid, value)) = line.split_once('=').or_else(|| line.split_once('|')) else { continue };
        let (Some(clsid), Some(placement)) = (canonical_clsid(clsid), ExtensionPlacement::from_key(value)) else { continue };
        map.insert(clsid, placement);
    }
    map.into_iter().map(|(clsid, placement)| ExtensionChoice { clsid, placement }).collect()
}

pub fn serialize_extensions(choices: &[ExtensionChoice]) -> String {
    let mut out = String::from(
        "# WinRust quick context menu app extensions\n\
         # {CLSID} = menu | submenu | cloud\n",
    );
    for choice in choices {
        if let Some(clsid) = canonical_clsid(&choice.clsid) {
            out.push_str(&format!("{clsid} = {}\n", choice.placement.key()));
        }
    }
    out
}

/// Path to `%APPDATA%\WinRust\context-menu-extensions.txt`.
pub fn extensions_path() -> Option<PathBuf> {
    std::env::var_os("APPDATA").filter(|v| !v.is_empty()).map(|a| PathBuf::from(a).join("WinRust").join("context-menu-extensions.txt"))
}

pub fn load_extensions() -> Vec<ExtensionChoice> {
    parse_extensions(&extensions_path().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default())
}

pub fn save_extensions(choices: &[ExtensionChoice]) -> std::io::Result<()> {
    let Some(path) = extensions_path() else { return Err(std::io::Error::new(std::io::ErrorKind::NotFound, "APPDATA is not set")); };
    if let Some(parent) = path.parent() { user_fs::create_dir_all(parent)?; }
    user_fs::write_atomic(&path, serialize_extensions(choices))
}

pub fn extension_placement(clsid: &str) -> Option<ExtensionPlacement> {
    let key = canonical_clsid(clsid)?;
    load_extensions().into_iter().find(|c| c.clsid == key).map(|c| c.placement)
}

/// Stores or clears one extension's placement. Other entries stay in place.
pub fn set_extension_placement(clsid: &str, placement: Option<ExtensionPlacement>) -> std::io::Result<()> {
    let key = canonical_clsid(clsid).ok_or_else(|| std::io::Error::new(std::io::ErrorKind::InvalidInput, "invalid CLSID"))?;
    let mut choices = load_extensions();
    match placement {
        Some(p) => {
            if let Some(c) = choices.iter_mut().find(|c| c.clsid == key) { c.placement = p; }
            else { choices.push(ExtensionChoice { clsid: key, placement: p }); }
        }
        None => choices.retain(|c| c.clsid != key),
    }
    save_extensions(&choices)
}

/// Cycles Off -> Submenu -> In menu -> Off. Cloud extensions use the Cloud storage submenu.
pub fn cycle_extension_placement(clsid: &str, cloud: bool) -> std::io::Result<Option<ExtensionPlacement>> {
    let next = next_placement(extension_placement(clsid), cloud);
    set_extension_placement(clsid, next)?;
    Ok(next)
}

fn next_placement(current: Option<ExtensionPlacement>, cloud: bool) -> Option<ExtensionPlacement> {
    match current {
        None => Some(if cloud { ExtensionPlacement::CloudSubmenu } else { ExtensionPlacement::Submenu }),
        Some(ExtensionPlacement::Submenu | ExtensionPlacement::CloudSubmenu) => Some(ExtensionPlacement::InMenu),
        Some(ExtensionPlacement::InMenu) => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const ID: &str = "{23170F69-40C1-278A-1000-000100020000}";

    #[test]
    fn canonical_clsid_normalizes_case_and_dashes() {
        assert_eq!(canonical_clsid("{23170f69-40c1-278a-1000-000100020000}").as_deref(), Some(ID));
        assert_eq!(canonical_clsid(" 23170F6940C1278A1000000100020000 ".trim()), None);
        assert_eq!(canonical_clsid("{not-a-guid}"), None);
    }

    #[test]
    fn parse_and_serialize_roundtrip_placements() {
        let text = format!("# comment\n{ID} = menu\n{{11111111-2222-3333-4444-555555555555}} = cloud\nbroken = submenu\n");
        let choices = parse_extensions(&text);
        assert_eq!(choices.len(), 2);
        assert_eq!(choices[0], ExtensionChoice { clsid: "{11111111-2222-3333-4444-555555555555}".into(), placement: ExtensionPlacement::CloudSubmenu });
        assert_eq!(choices[1], ExtensionChoice { clsid: ID.into(), placement: ExtensionPlacement::InMenu });
        assert_eq!(parse_extensions(&serialize_extensions(&choices)), choices);
    }

    #[test]
    fn placement_cycles_off_submenu_menu_off() {
        assert_eq!(next_placement(None, false), Some(ExtensionPlacement::Submenu));
        assert_eq!(next_placement(Some(ExtensionPlacement::Submenu), false), Some(ExtensionPlacement::InMenu));
        assert_eq!(next_placement(Some(ExtensionPlacement::InMenu), false), None);
        assert_eq!(next_placement(None, true), Some(ExtensionPlacement::CloudSubmenu));
        assert_eq!(next_placement(Some(ExtensionPlacement::CloudSubmenu), true), Some(ExtensionPlacement::InMenu));
        assert_eq!(next_placement(Some(ExtensionPlacement::InMenu), true), None);
    }

    #[test]
    fn placement_keys_cover_all_variants() {
        for p in [ExtensionPlacement::InMenu, ExtensionPlacement::Submenu, ExtensionPlacement::CloudSubmenu] {
            assert_eq!(ExtensionPlacement::from_key(p.key()), Some(p));
        }
        assert!(ExtensionPlacement::Submenu.is_submenu() && ExtensionPlacement::CloudSubmenu.is_submenu());
        assert!(!ExtensionPlacement::InMenu.is_submenu());
    }
}
