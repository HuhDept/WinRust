//! Overflow ancestor dropdown (`«`) and Explorer-style subfolder dropdown menus (`>`) for address breadcrumbs.
#![allow(unsafe_op_in_unsafe_fn)]
use super::super::*;
use super::{chevron_at, overflow_state, same_path};
use std::{fs, os::windows::fs::MetadataExt};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL};

const MAX_SCAN_ENTRIES: usize = 2000;
const MAX_DROPDOWN_DIRS: usize = 200;

fn list_subfolders(parent: &Path, active_child: Option<&Path>) -> Vec<(String, PathBuf)> {
    list_subfolders_capped(parent, active_child, MAX_SCAN_ENTRIES, MAX_DROPDOWN_DIRS)
}

fn list_subfolders_capped(parent: &Path, active_child: Option<&Path>, max_scan: usize, max_dirs: usize) -> Vec<(String, PathBuf)> {
    if this_pc(parent) {
        return DRIVES.with_borrow(|ds| {
            ds.iter().map(|d| (d.title.clone(), PathBuf::from(&d.root))).collect()
        });
    }
    let show_hidden = SHOW_HIDDEN.load(Relaxed);
    let Ok(rd) = fs::read_dir(parent) else { return vec![] };
    let mut out: Vec<(String, PathBuf)> = Vec::new();
    let mut has_active = false;
    for (seen, entry) in rd.flatten().enumerate() {
        if seen >= max_scan || out.len() >= max_dirs { break; }
        let Ok(ft) = entry.file_type() else { continue };
        let is_dir = ft.is_dir() || (ft.is_symlink() && entry.path().is_dir());
        if !is_dir { continue; }
        let path = entry.path();
        let is_active = active_child.is_some_and(|a| same_path(&path, a));
        if !show_hidden && !is_active {
            if let Ok(meta) = entry.metadata() {
                if meta.file_attributes() & (0x2 | 0x4) != 0 { continue; } // FILE_ATTRIBUTE_HIDDEN | SYSTEM
            }
        }
        let name = entry.file_name().to_string_lossy().into_owned();
        if is_active { has_active = true; }
        out.push((name, path));
    }
    if !has_active {
        if let Some(active) = active_child.filter(|p| p.is_dir()) {
            let name = active.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| active.display().to_string());
            out.truncate(max_dirs.saturating_sub(1)); // its place, however late its name sorts
            out.push((name, active.to_path_buf()));
        }
    }
    out.sort_by_cached_key(|(n, _)| crate::name_key(n));
    out.truncate(max_dirs);
    out
}

unsafe fn track_folder_menu(chrome: HWND, anchor: RECT, items: &[(String, PathBuf)], active: Option<&Path>) {
    if items.is_empty() { return; }
    let root = GetParent(chrome);
    let mut at = POINT { x: anchor.left, y: anchor.bottom + sc(2) };
    ClientToScreen(chrome, &mut at);
    let m = CreatePopupMenu();
    for (idx, (label, path)) in items.iter().enumerate() {
        let glyph = if this_pc(path) { "\u{E7F4}" } else if path.parent().is_none() { "\u{EDA2}" } else { "\u{E8B7}" };
        let checked = active.is_some_and(|a| same_path(path, a));
        menu::item(m, idx + 1, glyph, label, checked);
    }
    let picked = menu::track_at(root, m, Some(at));
    HOT.set(NONE);
    InvalidateRect(chrome, ptr::null(), 0);
    if picked > 0 {
        if let Some((_, dest)) = items.get((picked - 1) as usize) {
            if GetKeyState(VK_CONTROL as i32) < 0 {
                crate::tab_open(dest.clone());
            } else {
                crate::go(root, dest.clone());
            }
        }
    }
}

/// Opens the dropdown menu listing all collapsed ancestor folders under `«`.
pub(crate) unsafe fn open_overflow_menu(chrome: HWND) {
    let (anchor, items) = overflow_state();
    track_folder_menu(chrome, anchor, &items, None);
}

/// Opens the Windows Explorer-style subfolder dropdown menu under chevron `i`.
pub(crate) unsafe fn open_chevron_menu(chrome: HWND, i: usize) {
    let Some(chev) = chevron_at(i) else { return };
    let items = list_subfolders(&chev.parent, chev.active_child.as_deref());
    track_folder_menu(chrome, chev.rect, &items, chev.active_child.as_deref());
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_full_dropdown_still_has_the_active_child() {
        let dir = std::env::temp_dir().join(format!("rx-crumb-full-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        for n in ["a", "b", "c", "zzz"] { fs::create_dir_all(dir.join(n)).unwrap(); }
        let items = list_subfolders_capped(&dir, Some(&dir.join("zzz")), 2000, 3);
        let _ = fs::remove_dir_all(&dir);
        assert_eq!(items.iter().map(|(n, _)| n.as_str()).collect::<Vec<_>>(), ["a", "b", "zzz"]);
    }

    #[test]
    fn scan_budget_stops_even_with_few_subdirs_and_keeps_active_child() {
        let dir = std::env::temp_dir().join(format!("rx-crumb-scan-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        for i in 0..20 {
            fs::write(dir.join(format!("file_{i:02}.txt")), b"x").unwrap();
        }
        let active = dir.join("zzz_active_dir");
        fs::create_dir_all(&active).unwrap();
        for i in 0..5 {
            fs::create_dir_all(dir.join(format!("zzz_other_{i}"))).unwrap();
        }
        // Only scan 5 entries (< max_dirs = 200): loop must stop early instead of scanning everything,
        // while still guaranteeing `active_child` is present in the dropdown list.
        let items = list_subfolders_capped(&dir, Some(&active), 5, 200);
        let _ = fs::remove_dir_all(&dir);
        assert!(items.len() <= 6, "expected early stop by scan cap, got {}", items.len());
        assert!(items.iter().any(|(_, p)| same_path(p, &active)), "active child must remain listed");
    }
}
