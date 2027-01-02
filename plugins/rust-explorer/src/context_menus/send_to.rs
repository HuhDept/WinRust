//! The "Send to" submenu for the quick context menu: the user's SendTo shortcuts and the built-in
//! Compressed (zipped) folder, Desktop (create shortcut), and Mail recipient entries, invoked directly.

use std::{collections::HashSet, ffi::c_void, os::windows::{ffi::OsStrExt, process::CommandExt}, path::{Path, PathBuf}, process::Command, sync::OnceLock};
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
use windows_sys::Win32::{
    Foundation::{FreeLibrary, HWND},
    System::LibraryLoader::GetProcAddress,
    UI::WindowsAndMessaging::{CreatePopupMenu, HMENU},
};

use super::*;

pub(crate) const MENU_SENDTO_BASE: u32 = 0x9600;
const MENU_SENDTO_MAX: u32 = 0x96FF;
const MAX_ENTRIES: u32 = MENU_SENDTO_MAX - MENU_SENDTO_BASE + 1;

const MAPI_LOGON_UI: u32 = 0x0000_0001;
const MAPI_DIALOG: u32 = 0x0000_0008;
const MAPI_USER_ABORT: u32 = 1;
const MAPI_E_FAILURE: u32 = 2;

#[derive(Clone, Debug)]
pub(crate) enum SendToAction {
    Link { target: PathBuf, working_dir: Option<PathBuf>, args: Option<String> },
    DesktopShortcut,
    Zip,
    MailRecipient,
}

#[repr(C)]
struct MapiFileDescW {
    reserved: u32,
    flags: u32,
    position: u32,
    path: *const u16,
    file_name: *const u16,
    file_type: *const c_void,
}

#[repr(C)]
struct MapiMessageW {
    reserved: u32,
    subject: *const u16,
    note_text: *const u16,
    message_type: *const u16,
    date_received: *const u16,
    conversation_id: *const u16,
    flags: u32,
    originator: *const c_void,
    recip_count: u32,
    recips: *const c_void,
    file_count: u32,
    files: *const MapiFileDescW,
}

type MapiSendMailW = unsafe extern "system" fn(usize, usize, *const MapiMessageW, u32, u32) -> u32;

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

fn action_for(ext: &str, path: &Path) -> Option<SendToAction> {
    match ext {
        "lnk" => match crate::actions::read_link_info(path) {
            Some(info) if !info.target.as_os_str().is_empty() => Some(SendToAction::Link {
                target: info.target,
                working_dir: info.working_dir,
                args: info.args,
            }),
            _ => None,
        },
        "desklink" => Some(SendToAction::DesktopShortcut),
        "zfsendtotarget" => Some(SendToAction::Zip),
        "mapimail" => Some(SendToAction::MailRecipient),
        _ => None,
    }
}

fn entries() -> Vec<SendToEntry> {
    let mut out = Vec::new();
    for (label, path) in send_to_folder_entries() {
        if out.len() as u32 >= MAX_ENTRIES { break; }
        let ext = path.extension().and_then(|e| e.to_str()).map(str::to_ascii_lowercase).unwrap_or_default();
        let Some(action) = action_for(&ext, &path) else { continue };
        let id = MENU_SENDTO_BASE + out.len() as u32;
        out.push(SendToEntry { id, label, action });
    }
    out
}

fn mapi_send_mail_w() -> Option<MapiSendMailW> {
    static FN: OnceLock<Option<MapiSendMailW>> = OnceLock::new();
    *FN.get_or_init(|| unsafe {
        let dll = winrust_common::load_system_dll("mapi32.dll");
        if dll.is_null() { return None; }
        let Some(proc) = GetProcAddress(dll, c"MAPISendMailW".as_ptr().cast()) else {
            FreeLibrary(dll);
            return None;
        };
        Some(std::mem::transmute::<unsafe extern "system" fn() -> isize, MapiSendMailW>(proc))
    })
}

fn mail_attachment_paths(paths: &[PathBuf]) -> Vec<PathBuf> {
    paths.iter().filter(|p| !p.is_dir()).cloned().collect()
}

fn send_mail_code(paths: &[PathBuf]) -> u32 {
    if paths.is_empty() { return MAPI_E_FAILURE; }
    let Some(send) = mapi_send_mail_w() else { return MAPI_E_FAILURE };
    let wide_paths: Vec<Vec<u16>> = paths.iter().map(|p| p.as_os_str().encode_wide().chain(Some(0)).collect()).collect();
    let wide_names: Vec<Vec<u16>> = paths.iter()
        .map(|p| p.file_name().unwrap_or(p.as_os_str()).encode_wide().chain(Some(0)).collect())
        .collect();
    let files: Vec<MapiFileDescW> = wide_paths.iter().zip(&wide_names).map(|(path, name)| MapiFileDescW {
        reserved: 0,
        flags: 0,
        position: u32::MAX,
        path: path.as_ptr(),
        file_name: name.as_ptr(),
        file_type: std::ptr::null(),
    }).collect();
    let message = MapiMessageW {
        reserved: 0,
        subject: std::ptr::null(),
        note_text: std::ptr::null(),
        message_type: std::ptr::null(),
        date_received: std::ptr::null(),
        conversation_id: std::ptr::null(),
        flags: 0,
        originator: std::ptr::null(),
        recip_count: 0,
        recips: std::ptr::null(),
        file_count: files.len() as u32,
        files: files.as_ptr(),
    };
    // Pass 0 for ulUIParam so the worker-thread modal dialog does not attach to or disable the UI thread's HWND.
    unsafe { send(0, 0, &message, MAPI_DIALOG | MAPI_LOGON_UI, 0) }
}

fn send_mail(paths: &[PathBuf]) {
    let files = mail_attachment_paths(paths);
    if files.is_empty() { return; }
    std::thread::spawn(move || {
        let _com = unsafe { crate::actions::ComGuard::init_sta() };
        let code = send_mail_code(&files);
        if code != 0 && code != MAPI_USER_ABORT {
            warn(std::ptr::null_mut(), &trf!("rust_explorer.mail_client_failed", code));
        }
    });
}

pub(crate) unsafe fn append_submenu(parent_menu: HMENU, paths: &[PathBuf]) -> Vec<SendToEntry> {
    let entries = entries();
    let has_files = paths.iter().any(|p| !p.is_dir());
    let sub = unsafe { CreatePopupMenu() };
    if !sub.is_null() {
        for e in &entries {
            if matches!(e.action, SendToAction::MailRecipient) && !has_files {
                unsafe { menu::item_off(sub, e.id as usize, "\u{E724}", &e.label); }
            } else {
                unsafe { menu::item(sub, e.id as usize, "\u{E724}", &e.label, false); }
            }
        }
        if entries.is_empty() {
            unsafe { menu::item_off(sub, 0, "", tr!("rust_explorer.empty")); }
        }
        unsafe { menu::submenu(parent_menu, "\u{E724}", tr!("common_lib.ctx_send_to"), sub); }
    }
    entries
}

pub(crate) fn is_send_to_id(id: u32) -> bool { (MENU_SENDTO_BASE..=MENU_SENDTO_MAX).contains(&id) }

/// Where the archive of `paths` goes: into `own`, the folder they are shown in, as with "Compress to ZIP". A chosen folder is
/// packed, so its archive cannot go inside it.
fn zip_target(own: &Path, paths: &[PathBuf]) -> Option<PathBuf> {
    let first = paths.first()?;
    if own.as_os_str().is_empty() { return None; }
    let base = if paths.len() == 1 {
        if first.is_dir() { first.file_name() } else { first.file_stem() }
            .map(|s| s.to_string_lossy().into_owned()).unwrap_or_else(|| "Archive".into())
    } else { "Archive".into() };
    Some(jobs::free_name(own, &format!("{base}.zip"), false))
}

/// `own`: the folder the chosen items are shown in.
pub(crate) fn execute(h: HWND, id: u32, entries: &[SendToEntry], paths: &[PathBuf], own: &Path) {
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
            let Some(dest) = zip_target(own, paths) else { return };
            jobs::zip(h as isize, paths.to_vec(), dest);
        }
        SendToAction::MailRecipient => send_mail(paths),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_zipped_folder_lands_beside_the_folder_it_packs() {
        let own = std::env::temp_dir().join(format!("winrust-send-to-zip-{}", std::process::id()));
        let (photos, report) = (own.join("Photos.2026"), own.join("Report.docx"));
        std::fs::create_dir_all(&photos).unwrap();
        std::fs::write(&report, "x").unwrap();
        let target = |paths: &[&PathBuf]| zip_target(&own, &paths.iter().map(|p| p.to_path_buf()).collect::<Vec<_>>());
        let got = [target(&[&photos]), target(&[&report]), target(&[&photos, &report]), target(&[])];
        std::fs::remove_dir_all(&own).unwrap();
        assert_eq!(got, [Some(own.join("Photos.2026.zip")), Some(own.join("Report.zip")), Some(own.join("Archive.zip")), None]);
    }

    #[test]
    fn action_for_recognizes_builtin_send_to_extensions() {
        let mail = action_for("mapimail", Path::new(r"C:\Users\me\SendTo\Mail Recipient.MAPIMail"));
        assert!(matches!(mail, Some(SendToAction::MailRecipient)));
        assert!(matches!(action_for("desklink", Path::new("x.DeskLink")), Some(SendToAction::DesktopShortcut)));
        assert!(matches!(action_for("zfsendtotarget", Path::new("x.ZFSendToTarget")), Some(SendToAction::Zip)));
        assert!(action_for("mydocs", Path::new("Documents.mydocs")).is_none());
    }

    #[test]
    fn mail_attachment_paths_skips_dirs_and_keeps_all_files() {
        assert!(mail_attachment_paths(&[]).is_empty());
        let dir = std::env::temp_dir();
        assert!(mail_attachment_paths(std::slice::from_ref(&dir)).is_empty());
        let mut mixed: Vec<PathBuf> = (0..MOST + 5).map(|i| dir.join(format!("winrust-mail-test-{i}.txt"))).collect();
        mixed.insert(0, dir);
        let kept = mail_attachment_paths(&mixed);
        assert_eq!(kept.len(), MOST + 5);
    }

    #[test]
    fn mapi_win64_struct_layout_matches_the_sdk() {
        #[cfg(target_pointer_width = "64")]
        {
            assert_eq!(std::mem::size_of::<MapiFileDescW>(), 40);
            assert_eq!(std::mem::size_of::<MapiMessageW>(), 96);
            assert_eq!(std::mem::offset_of!(MapiFileDescW, path), 16);
            assert_eq!(std::mem::offset_of!(MapiMessageW, files), 88);
        }
    }
}
