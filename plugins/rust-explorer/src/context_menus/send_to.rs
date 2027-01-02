//! The "Send to" submenu for the quick context menu: the user's SendTo shortcuts and the built-in
//! Compressed (zipped) folder and Desktop (create shortcut) entries, invoked directly.

use std::{collections::HashSet, os::windows::{ffi::OsStrExt, process::CommandExt}, path::{Path, PathBuf}, process::Command};
use windows::{
    core::PCWSTR,
    Win32::{
        System::Com::CoTaskMemFree,
        UI::Shell::{
            BHID_EnumItems, FOLDERID_SendTo, IEnumShellItems, IShellItem, KF_FLAG_DEFAULT,
            SHCreateItemFromParsingName, SHGetKnownFolderItem, SIGDN_FILESYSPATH, SIGDN_NORMALDISPLAY,
        },
    },
};
use windows_sys::Win32::{Foundation::HWND, UI::WindowsAndMessaging::{CreatePopupMenu, HMENU}};

use super::*;

pub(crate) const MENU_SENDTO_BASE: u32 = 0x9600;
const MENU_SENDTO_MAX: u32 = 0x96FF;
const MAX_ENTRIES: u32 = MENU_SENDTO_MAX - MENU_SENDTO_BASE + 1;

#[derive(Clone, Debug)]
pub(crate) enum SendToAction {
    Link { target: PathBuf, working_dir: Option<PathBuf>, args: Option<String> },
    DesktopShortcut,
    Zip,
}

#[derive(Clone, Debug)]
pub(crate) struct SendToEntry {
    pub id: u32,
    pub label: String,
    pub action: SendToAction,
}

fn read_text(item: &IShellItem, kind: windows::Win32::UI::Shell::SIGDN) -> Option<String> {
    unsafe {
        let p = item.GetDisplayName(kind).ok()?;
        let text = p.to_string().ok();
        CoTaskMemFree(Some(p.0 as *const _));
        text
    }
}

unsafe fn collect_folder(items: IEnumShellItems, out: &mut Vec<(String, PathBuf)>, seen: &mut HashSet<String>) {
    loop {
        let mut batch = [None, None, None, None];
        let mut got = 0u32;
        if unsafe { items.Next(&mut batch, Some(&mut got)) }.is_err() || got == 0 { break; }
        for item in batch.into_iter().take(got as usize).flatten() {
            let Some(label) = read_text(&item, SIGDN_NORMALDISPLAY) else { continue };
            let Some(path) = read_text(&item, SIGDN_FILESYSPATH) else { continue };
            if seen.insert(label.to_lowercase()) {
                out.push((label, PathBuf::from(path)));
            }
        }
        if got < 4 { break; }
    }
}

fn send_to_folder_entries() -> Vec<(String, PathBuf)> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();
    unsafe {
        if let Ok(folder) = SHGetKnownFolderItem::<IShellItem>(&FOLDERID_SendTo, KF_FLAG_DEFAULT, None)
            && let Ok(items) = folder.BindToHandler::<_, IEnumShellItems>(None, &BHID_EnumItems)
        {
            collect_folder(items, &mut out, &mut seen);
        }
        // Older Windows versions keep some default SendTo entries in the all-users folder.
        if let Some(dir) = std::env::var_os("ProgramData").map(PathBuf::from).map(|p| p.join(r"Microsoft\Windows\SendTo")).filter(|p| p.is_dir()) {
            let wide: Vec<u16> = dir.as_os_str().encode_wide().chain(Some(0)).collect();
            if let Ok(folder) = SHCreateItemFromParsingName::<_, _, IShellItem>(PCWSTR(wide.as_ptr()), None)
                && let Ok(items) = folder.BindToHandler::<_, IEnumShellItems>(None, &BHID_EnumItems)
            {
                collect_folder(items, &mut out, &mut seen);
            }
        }
    }
    out
}

fn entries() -> Vec<SendToEntry> {
    let mut out = Vec::new();
    for (label, path) in send_to_folder_entries() {
        if out.len() as u32 >= MAX_ENTRIES { break; }
        let ext = path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).unwrap_or_default();
        let action = match ext.as_str() {
            "lnk" => match crate::actions::read_link_info(&path) {
                Some(info) if !info.target.as_os_str().is_empty() => SendToAction::Link {
                    target: info.target,
                    working_dir: info.working_dir,
                    args: info.args,
                },
                _ => continue,
            },
            "desklink" => SendToAction::DesktopShortcut,
            "zfsendtotarget" => SendToAction::Zip,
            _ => continue,
        };
        let id = MENU_SENDTO_BASE + out.len() as u32;
        out.push(SendToEntry { id, label, action });
    }
    out
}

pub(crate) unsafe fn append_submenu(parent_menu: HMENU, _paths: &[PathBuf]) -> Vec<SendToEntry> {
    let entries = entries();
    let sub = unsafe { CreatePopupMenu() };
    if !sub.is_null() {
        for e in &entries {
            unsafe { menu::item(sub, e.id as usize, "\u{E724}", &e.label, false); }
        }
        if entries.is_empty() {
            unsafe { menu::item_off(sub, 0, "", tr!("rust_explorer.empty")); }
        }
        unsafe { menu::submenu(parent_menu, "\u{E724}", tr!("common_lib.ctx_send_to"), sub); }
    }
    entries
}

pub(crate) fn is_send_to_id(id: u32) -> bool { (MENU_SENDTO_BASE..=MENU_SENDTO_MAX).contains(&id) }

pub(crate) fn execute(h: HWND, id: u32, entries: &[SendToEntry], paths: &[PathBuf]) {
    let Some(entry) = entries.iter().find(|e| e.id == id) else { return };
    match &entry.action {
        SendToAction::Link { target, working_dir, args } => {
            let mut cmd = Command::new(target);
            if let Some(dir) = working_dir.as_deref().filter(|d| d.is_dir()) { cmd.current_dir(dir); }
            if let Some(args) = args.as_deref().filter(|a| !a.is_empty()) { cmd.raw_arg(args); }
            for path in paths.iter().take(MOST) { cmd.arg(path); }
            if let Err(e) = cmd.spawn() { warn(h, &format!("{}: {e}", entry.label)); }
        }
        SendToAction::DesktopShortcut => crate::shortcuts_on_desktop(h, paths),
        SendToAction::Zip => {
            let Some(first) = paths.first() else { return };
            let dir = if first.is_dir() { first.as_path() } else { first.parent().unwrap_or(Path::new("")) };
            if dir.as_os_str().is_empty() { return; }
            let base = if paths.len() == 1 {
                if first.is_dir() { first.file_name() } else { first.file_stem() }
                    .map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "Archive".into())
            } else { "Archive".into() };
            let dest = jobs::free_name(dir, &format!("{base}.zip"), false);
            jobs::zip(h as isize, paths.to_vec(), dest);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn zipped_folder_names_follow_single_item_names() {
        let zip = |p: &str| {
            let first = Path::new(p);
            if first.is_dir() { first.file_name() } else { first.file_stem() }.map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
        };
        assert_eq!(zip(r"C:\a\Report.docx"), "Report");
        assert_eq!(zip(r"C:\a\Photos"), "Photos");
    }
}
