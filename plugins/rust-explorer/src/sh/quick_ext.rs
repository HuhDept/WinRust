//! App extensions inside WinRust's quick context menu: place selected COM handlers in the menu or a submenu.
//! Rows are copied into our own menu so they match the quick menu, and the handler is invoked after a pick.

use std::{mem::size_of, path::{Path, PathBuf}};
use windows::{
    core::{GUID, Interface},
    Win32::{
        Foundation::{HWND as WinHwnd, POINT},
        System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IDataObject},
        UI::{
            Shell::{CMF_NORMAL, IContextMenu, IShellExtInit, IShellItemArray},
            WindowsAndMessaging::*,
        },
    },
};
use windows_sys::Win32::{Foundation::{HWND, POINT as SysPoint}, UI::WindowsAndMessaging::HMENU as SysMenu};
use winrust_common::contextmenu::{ExtensionChoice, ExtensionPlacement, PackagedCommand};
use crate::menu;
use super::modern_ext;

use super::menu_util::{CMIC_MASK_ASYNCOK, invoke_shell_verb_offset, populate_submenus, query_shell_menu_range};

const EXT_ID_BASE: u32 = 0xA000;
const EXT_ID_STRIDE: u32 = 0x100;
const MAX_EXT_HANDLERS: usize = 16;

struct QuickHandler {
    first: u32,
    last: u32,
    cm: IContextMenu,
}

/// COM handlers added to the current quick menu. Keep alive until the picked command has run.
#[derive(Default)]
pub(crate) struct QuickExtensions {
    handlers: Vec<QuickHandler>,
    modern: modern_ext::ModernCommands,
}

impl QuickExtensions {
    pub(crate) fn is_extension_id(&self, id: u32) -> bool {
        self.handlers.iter().any(|h| (h.first..=h.last).contains(&id)) || self.modern.is_id(id)
    }

    pub(crate) fn invoke(&self, id: u32, hwnd: HWND, at: Option<SysPoint>, dir: Option<&Path>) {
        if let Some(handler) = self.handlers.iter().find(|h| (h.first..=h.last).contains(&id)) {
            let offset = (id - handler.first) as usize;
            let pt = at.map(|p| POINT { x: p.x, y: p.y }).unwrap_or_else(|| {
                let mut pt = POINT::default();
                unsafe { let _ = GetCursorPos(&mut pt); }
                pt
            });
            let _ = unsafe { invoke_shell_verb_offset(&handler.cm, WinHwnd(hwnd), offset, pt, CMIC_MASK_ASYNCOK, dir) };
            return;
        }
        self.modern.invoke(id);
    }
}

/// Adds the configured app extensions to `top`. `*added_any` tracks whether the menu already has rows above them.
pub(crate) fn append_quick_extensions(
    hwnd: HWND,
    paths: &[PathBuf],
    choices: &[ExtensionChoice],
    top_raw: SysMenu,
    added_any: &mut bool,
) -> QuickExtensions {
    let mut out = QuickExtensions::default();
    if paths.is_empty() || choices.is_empty() { return out; }
    let top = HMENU(top_raw);
    let Ok(app_sub) = (unsafe { CreatePopupMenu() }) else { return out };
    let Ok(cloud_sub) = (unsafe { CreatePopupMenu() }) else { unsafe { let _ = DestroyMenu(app_sub); } return out; };
    let (mut app_any, mut cloud_any) = (false, false);
    let mut index = 0usize;
    let mut data: Option<IDataObject> = None;
    let mut selection: Option<IShellItemArray> = None;
    let mut packaged: Option<Vec<PackagedCommand>> = None;

    for choice in choices {
        if index >= MAX_EXT_HANDLERS { break; }
        let Some(clsid) = winrust_common::contextmenu::canonical_clsid(&choice.clsid) else { continue };
        if blocked(&clsid) { continue; }
        let Some(guid) = guid_of(&clsid) else { continue };
        let first = EXT_ID_BASE + index as u32 * EXT_ID_STRIDE;
        let last = first + EXT_ID_STRIDE - 1;

        if winrust_common::contextmenu::is_packaged_extension(&clsid) {
            if packaged.is_none() {
                let groups: Vec<Vec<String>> = paths.iter().map(|p| modern_ext::item_types_for_path(p)).collect();
                packaged = Some(winrust_common::contextmenu::commands_for_selection(&groups));
            }
            let regs: Vec<&PackagedCommand> = packaged.as_ref()
                .map(|all| all.iter().filter(|c| c.clsid.eq_ignore_ascii_case(&clsid)).collect())
                .unwrap_or_default();
            if regs.is_empty() { continue; }
            if selection.is_none() { selection = modern_ext::shell_item_array(paths); }
            let Some(sel) = selection.as_ref() else { continue };
            let rows = modern_ext::collect(sel, &regs);
            if rows.is_empty() { continue; }
            let parent_icon = rows.icon();
            let name = regs.iter()
                .find_map(|c| (!c.display_name.is_empty()).then(|| c.display_name.clone()))
                .or_else(|| regs.iter().find_map(|c| c.static_display_name.clone()))
                .or_else(|| regs.first().map(|c| c.verb.clone()))
                .filter(|s| !s.is_empty())
                .unwrap_or_else(|| clsid.clone());
            if choice.placement == ExtensionPlacement::InMenu {
                if *added_any { unsafe { menu::sep(top.0); } }
                let mut next = first;
                if out.modern.append(top, rows, &mut next, last) == 0 { continue; }
                *added_any = true;
                index += 1;
            } else {
                let Ok(handler_menu) = (unsafe { CreatePopupMenu() }) else { continue };
                let mut next = first;
                if out.modern.append(handler_menu, rows, &mut next, last) == 0 {
                    unsafe { let _ = DestroyMenu(handler_menu); }
                    continue;
                }
                let is_cloud = choice.placement == ExtensionPlacement::CloudSubmenu;
                if is_cloud {
                    out.modern.submenu(cloud_sub, &name, handler_menu, parent_icon.as_ref());
                    cloud_any = true;
                } else {
                    out.modern.submenu(app_sub, &name, handler_menu, parent_icon.as_ref());
                    app_any = true;
                }
                index += 1;
            }
            continue;
        }

        if data.is_none() { data = super::data_object_for(hwnd, paths).ok(); }
        let Some(data) = data.as_ref() else { continue };
        let Ok(cm) = (unsafe { CoCreateInstance::<_, IContextMenu>(&guid, None, CLSCTX_INPROC_SERVER) }) else { continue };
        let init = (|| -> windows::core::Result<()> {
            let init: IShellExtInit = cm.cast()?;
            unsafe { init.Initialize(None, data, None) }
        })();
        if init.is_err() { continue; }
        let Ok(temp) = (unsafe { CreatePopupMenu() }) else { continue };
        let q = unsafe { query_shell_menu_range(&cm, temp, 0, first, last, CMF_NORMAL) };
        let before = unsafe { GetMenuItemCount(Some(temp)) }.max(0);
        if q.is_err() || before == 0 {
            unsafe { let _ = DestroyMenu(temp); }
            continue;
        }
        populate_submenus(&cm, temp);
        if choice.placement == ExtensionPlacement::InMenu {
            let count_before = unsafe { GetMenuItemCount(Some(top)) }.max(0);
            if *added_any { unsafe { menu::sep(top.0); } }
            let added = unsafe { convert_menu(temp, top, first, last) };
            unsafe { let _ = DestroyMenu(temp); }
            if added == 0 {
                if *added_any { unsafe { let _ = DeleteMenu(top, count_before as u32, MF_BYPOSITION); } }
                continue;
            }
            *added_any = true;
            out.handlers.push(QuickHandler { first, last, cm });
            index += 1;
        } else {
            let dest = if choice.placement == ExtensionPlacement::CloudSubmenu { cloud_sub } else { app_sub };
            // If a handler only contributes one top-level item (e.g. 7-Zip or Microsoft Defender),
            // place it directly in App extensions instead of wrapping it in an extra CLSID submenu.
            if before == 1 {
                let added = unsafe { convert_menu(temp, dest, first, last) };
                unsafe { let _ = DestroyMenu(temp); }
                if added == 0 { continue; }
            } else {
                let Ok(handler_menu) = (unsafe { CreatePopupMenu() }) else { unsafe { let _ = DestroyMenu(temp); } continue; };
                let added = unsafe { convert_menu(temp, handler_menu, first, last) };
                unsafe { let _ = DestroyMenu(temp); }
                if added == 0 {
                    unsafe { let _ = DestroyMenu(handler_menu); }
                    continue;
                }
                let name = extension_name(&clsid);
                unsafe { menu::submenu(dest.0, "", &name, handler_menu.0); }
            }
            if choice.placement == ExtensionPlacement::CloudSubmenu {
                cloud_any = true;
            } else {
                app_any = true;
            }
            out.handlers.push(QuickHandler { first, last, cm });
            index += 1;
        }
    }

    if app_any || cloud_any {
        if *added_any { unsafe { menu::sep(top.0); } }
        if app_any {
            unsafe { menu::submenu(top.0, "\u{E8A7}", winrust_common::tr!("rust_explorer.quick_app_extensions"), app_sub.0); }
        } else {
            unsafe { let _ = DestroyMenu(app_sub); }
        }
        if cloud_any {
            unsafe { menu::submenu(top.0, "\u{E753}", winrust_common::tr!("rust_explorer.quick_cloud_storage"), cloud_sub.0); }
        } else {
            unsafe { let _ = DestroyMenu(cloud_sub); }
        }
        *added_any = true;
    } else {
        unsafe {
            let _ = DestroyMenu(app_sub);
            let _ = DestroyMenu(cloud_sub);
        }
    }
    out
}

fn blocked(clsid: &str) -> bool {
    winrust_common::reg::exists(
        r"HKCU\Software\Microsoft\Windows\CurrentVersion\Shell Extensions\Blocked",
        Some(clsid),
    )
}

pub(super) fn guid_of(clsid: &str) -> Option<GUID> {
    let hex = clsid.trim().strip_prefix('{')?.strip_suffix('}')?.replace('-', "");
    (hex.len() == 32).then(|| u128::from_str_radix(&hex, 16).ok()).flatten().map(GUID::from_u128)
}

fn clean_extension_label(raw: &str) -> String {
    let mut name = raw.replace('&', "").trim().to_string();
    let lower = name.to_ascii_lowercase();
    for suffix in [" shell extension", " context menu"] {
        if lower.ends_with(suffix) && name.len() > suffix.len() {
            name.truncate(name.len() - suffix.len());
            break;
        }
    }
    name.trim().to_string()
}

fn extension_name(clsid: &str) -> String {
    let raw = winrust_common::reg::get_text(&format!(r"HKCR\CLSID\{clsid}"), "").unwrap_or_default();
    let name = clean_extension_label(&raw);
    if name.is_empty() { clsid.to_string() } else { name }
}

/// Copies shell extension rows into an owner-drawn menu that matches the rest of the quick menu.
/// Submenus are copied recursively. Returns the number of top-level rows added.
unsafe fn convert_menu(source: HMENU, dest: HMENU, first: u32, last: u32) -> u32 {
    unsafe {
        let count = GetMenuItemCount(Some(source)).max(0);
        let mut added = 0u32;
        for pos in 0..count {
            let mut mi = MENUITEMINFOW {
                cbSize: size_of::<MENUITEMINFOW>() as u32,
                fMask: MIIM_FTYPE | MIIM_ID | MIIM_SUBMENU | MIIM_STATE,
                ..Default::default()
            };
            if GetMenuItemInfoW(source, pos as u32, true, &mut mi).is_err() { continue; }
            if (mi.fType.0 & MFT_SEPARATOR.0) != 0 {
                menu::sep(dest.0);
                added += 1;
                continue;
            }
            let label = menu_label(source, pos as u32);
            if !mi.hSubMenu.is_invalid() {
                if label.is_empty() { continue; }
                let Ok(sub) = CreatePopupMenu() else { continue };
                let rows = convert_menu(mi.hSubMenu, sub, first, last);
                if rows == 0 {
                    let _ = DestroyMenu(sub);
                    continue;
                }
                menu::submenu(dest.0, "", &label, sub.0);
                added += 1;
            } else if !label.is_empty() && (first..=last).contains(&mi.wID) {
                let checked = (mi.fState.0 & MFS_CHECKED.0) != 0;
                let off = (mi.fState.0 & (MFS_DISABLED.0 | MFS_GRAYED.0)) != 0;
                menu::item_state(dest.0, mi.wID as usize, &label, checked, off);
                added += 1;
            }
        }
        tidy_seps(dest);
        added
    }
}

unsafe fn menu_label(menu: HMENU, pos: u32) -> String {
    unsafe {
        let mut buf = [0u16; 512];
        let n = GetMenuStringW(menu, pos, Some(&mut buf), MF_BYPOSITION).max(0) as usize;
        let raw = String::from_utf16_lossy(&buf[..n.min(buf.len())]);
        raw.replace('&', "").trim().to_string()
    }
}

/// Removes leading, trailing, and doubled separators left after copying a shell menu.
unsafe fn tidy_seps(menu: HMENU) {
    unsafe {
        let count = GetMenuItemCount(Some(menu)).max(0);
        let mut prev_sep = true;
        let mut pos = 0i32;
        while pos < count {
            let mut mi = MENUITEMINFOW {
                cbSize: size_of::<MENUITEMINFOW>() as u32,
                fMask: MIIM_FTYPE,
                ..Default::default()
            };
            if GetMenuItemInfoW(menu, pos as u32, true, &mut mi).is_err() { pos += 1; continue; }
            let sep = (mi.fType.0 & MFT_SEPARATOR.0) != 0;
            if sep && (prev_sep || pos == count - 1) {
                let _ = DeleteMenu(menu, pos as u32, MF_BYPOSITION);
                continue;
            }
            prev_sep = sep;
            pos += 1;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn clsid_parsing_matches_registry_spelling() {
        let g = guid_of("{23170F69-40C1-278A-1000-000100020000}").unwrap();
        assert_eq!(g, GUID::from_u128(0x23170F69_40C1_278A_1000_000100020000));
        assert!(guid_of("23170F69-40C1-278A-1000-000100020000").is_none());
    }

    #[test]
    fn clean_extension_label_strips_noisy_suffixes() {
        assert_eq!(clean_extension_label("PowerRename Shell Extension"), "PowerRename");
        assert_eq!(clean_extension_label("File Locksmith Shell Extension"), "File Locksmith");
        assert_eq!(clean_extension_label("HardLink Context Menu"), "HardLink");
        assert_eq!(clean_extension_label("&TortoiseSVN"), "TortoiseSVN");
        assert_eq!(clean_extension_label("Shell Extension"), "Shell Extension");
    }
}
