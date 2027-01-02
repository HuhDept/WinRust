use std::{cell::RefCell, ffi::c_void, mem::size_of, os::windows::ffi::OsStrExt, path::Path};
use windows::{core::*, Win32::{Foundation::*, UI::{Shell::*, WindowsAndMessaging::*}}};

pub(super) const CMIC_MASK_ASYNCOK: u32 = 0x0010_0000;
pub(super) const CMIC_MASK_NOASYNC: u32 = 0x0000_0100;
const CMIC_MASK_UNICODE: u32 = SEE_MASK_UNICODE; // 0x0000_4000
// Executable/script types such as .bat load extra shell handlers (Compatibility, GPU, AV) on cold open (#3014);
// Esc still cancels immediately in wait_menu_event.
pub(super) const QUERY_TIMEOUT_MS: u64 = 10_000;

#[derive(Clone)]
pub(super) enum MenuMessages { Native(IContextMenu2), Themed(IContextMenu3) }

#[derive(Clone)]
pub(super) struct MenuHandler { pub(super) first: u32, pub(super) last: u32, pub(super) msg: MenuMessages }

impl MenuMessages {
    pub(super) fn from_cm(cm: &IContextMenu, themed: bool) -> Option<Self> {
        let msg = if themed { cm.cast::<IContextMenu3>().ok().map(Self::Themed) } else { None };
        msg.or_else(|| cm.cast::<IContextMenu2>().ok().map(Self::Native))
    }
    unsafe fn dispatch(&self, m: u32, wp: usize, lp: isize, handled: isize) -> Option<isize> {
        unsafe {
            match self {
                Self::Themed(cm) => {
                    let mut result = LRESULT(handled);
                    cm.HandleMenuMsg2(m, WPARAM(wp), LPARAM(lp), Some(&mut result)).ok()?;
                    Some(if handled != 0 { handled } else { result.0 })
                }
                Self::Native(cm) if m != crate::WM_MENUCHAR => cm.HandleMenuMsg(m, WPARAM(wp), LPARAM(lp)).ok().map(|_| handled),
                _ => None,
            }
        }
    }
}

thread_local! { static MENU_MESSAGES: RefCell<Vec<MenuHandler>> = const { RefCell::new(Vec::new()) }; }
pub(super) static SHELL_MENU_BUSY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
pub(super) static MENU_HOST_REG: std::sync::Once = std::sync::Once::new();

pub(super) struct MenuMessagesGuard;
impl MenuMessagesGuard { pub(super) fn set(msgs: Vec<MenuHandler>) -> Self { MENU_MESSAGES.set(msgs); Self } }
impl Drop for MenuMessagesGuard { fn drop(&mut self) { MENU_MESSAGES.set(Vec::new()); } }

/// Forward popup initialization and drawing back to the Shell, including dynamic submenus.
/// Clones the COM interfaces out of TLS before invoking them so nested Shell callbacks cannot re-enter RefCell.
pub fn menu_msg(m: u32, wp: usize, lp: isize) -> Option<isize> {
    let active = MENU_MESSAGES.with_borrow(|c| c.clone());
    if active.is_empty() { return None; }
    unsafe {
        match m {
            crate::WM_DRAWITEM | crate::WM_MEASUREITEM => {
                let item_id = (lp != 0).then(|| if m == crate::WM_DRAWITEM {
                    (*(lp as *const windows_sys::Win32::UI::Controls::DRAWITEMSTRUCT)).itemID
                } else {
                    (*(lp as *const windows_sys::Win32::UI::Controls::MEASUREITEMSTRUCT)).itemID
                });
                let target = item_id.and_then(|id| active.iter().find(|h| (h.first..=h.last).contains(&id)))
                    .or_else(|| (active.len() == 1).then(|| &active[0]))?;
                target.msg.dispatch(m, wp, lp, 1)
            }
            crate::WM_MENUCHAR => active.iter().find_map(|h| h.msg.dispatch(m, wp, lp, 0).filter(|&r| r != 0)),
            crate::WM_INITMENUPOPUP if active.len() > 1 => {
                let popup = HMENU(wp as *mut c_void);
                let mut owns = vec![false; active.len()];
                for pos in 0..GetMenuItemCount(Some(popup)).max(0) as u32 {
                    let id = GetMenuItemID(popup, pos as i32);
                    if id != u32::MAX {
                        for (i, h) in active.iter().enumerate() {
                            if (h.first..=h.last).contains(&id) { owns[i] = true; }
                        }
                    }
                }
                let any_owner = owns.iter().any(|&b| b);
                let mut res = None;
                for (i, h) in active.iter().enumerate() {
                    if (!any_owner || owns[i])
                        && let Some(r) = h.msg.dispatch(m, wp, lp, 0) {
                            res = Some(r);
                        }
                }
                res
            }
            _ => active.iter().find_map(|h| h.msg.dispatch(m, wp, lp, 0)),
        }
    }
}

pub(super) fn is_plain_command(ftype: u32, has_submenu: bool, id: u32) -> bool {
    (1..=0x7FFF).contains(&id) && !has_submenu && (ftype & (MFT_SEPARATOR.0 | MFT_OWNERDRAW.0)) == 0
}

/// Replace the Shell's built-in "Open file location" verb (`opencontaining`) when WinRust provides its own tab/window items.
pub(super) fn hide_shell_open_location(cm: &IContextMenu, menu: HMENU, first: u32, last: u32) {
    delete_verbs(cm, menu, first, last, |v| v.eq_ignore_ascii_case("opencontaining"));
}

/// Replace the Shell's Home pin verbs without probing submenus, separators, or third-party owner-draw entries.
pub(super) fn hide_shell_pins(cm: &IContextMenu, menu: HMENU, first: u32, last: u32) {
    delete_verbs(cm, menu, first, last, |v| v.eq_ignore_ascii_case("pintohome") || v.eq_ignore_ascii_case("unpinfromhome"));
}

/// Windows' Pin/Unpin from Start verbs belong to appresolver.dll: outside an Explorer shell they fail (access denied),
/// and their state is Windows' Start layout, not WinRust's bar pins. WinRust draws its own Start pin item instead.
pub(super) fn hide_shell_start_pins(cm: &IContextMenu, menu: HMENU, first: u32, last: u32) {
    delete_verbs(cm, menu, first, last, is_start_pin_verb);
}

fn is_start_pin_verb(verb: &str) -> bool {
    matches!(verb.to_ascii_lowercase().as_str(), "pintostartscreen" | "unpinfromstartscreen" | "pintostart" | "unpinfromstart" | "pin" | "unpin")
}

fn delete_verbs(cm: &IContextMenu, menu: HMENU, first: u32, last: u32, matches: impl Fn(&str) -> bool) {
    unsafe {
        for pos in (0..GetMenuItemCount(Some(menu)).max(0)).rev() {
            let mut mi = MENUITEMINFOW { cbSize: size_of::<MENUITEMINFOW>() as u32, fMask: MIIM_FTYPE | MIIM_ID | MIIM_SUBMENU, ..Default::default() };
            if GetMenuItemInfoW(menu, pos as u32, true, &mut mi).is_err() { continue; }
            if !(first..=last).contains(&mi.wID) || !is_plain_command(mi.fType.0, !mi.hSubMenu.is_invalid(), mi.wID) { continue; }
            let mut verb = [0u16; 64];
            if cm.GetCommandString((mi.wID - first) as usize, GCS_VERBW, None, PSTR(verb.as_mut_ptr().cast()), verb.len() as u32).is_err() { continue; }
            let end = verb.iter().position(|&c| c == 0).unwrap_or(verb.len());
            let verb = String::from_utf16_lossy(&verb[..end]);
            if matches(&verb) {
                let _ = DeleteMenu(menu, pos as u32, MF_BYPOSITION);
            }
        }
    }
}

unsafe extern "system" fn collect(h: HWND, lp: LPARAM) -> BOOL {
    unsafe { (*(lp.0 as *mut Vec<isize>)).push(h.0 as isize); }
    TRUE
}

pub(crate) fn top_windows() -> Vec<isize> {
    let mut v: Vec<isize> = vec![];
    unsafe { let _ = EnumWindows(Some(collect), LPARAM(&mut v as *mut _ as isize)); }
    v
}

/// OpenWith.exe stays running and shows its old window again, so the chooser is never a "new" window (#3336).
fn is_open_with(h: isize) -> bool {
    let mut class = [0u16; 16];
    let n = unsafe { windows_sys::Win32::UI::WindowsAndMessaging::GetClassNameW(h as _, class.as_mut_ptr(), class.len() as i32) };
    String::from_utf16_lossy(&class[..n.max(0) as usize]) == "Open With"
}

/// Dialogs the shell opens for a command ("Open with" > choose another app, Properties) can land partly or fully off
/// screen on some setups. For a few seconds after the command, any new window that sticks out of its monitor is centered
/// back inside the monitor's work area (works on any resolution, DPI, and multi-monitor layout).
pub(crate) fn keep_on_screen(before: Vec<isize>) {
    std::thread::spawn(move || {
        for _ in 0..40 {
            std::thread::sleep(std::time::Duration::from_millis(150));
            for h in top_windows().into_iter().filter(|&h| !before.contains(&h) || is_open_with(h)) {
                let _ = winrust_common::place::reposition_dialog(h as _, false);
            }
        }
    });
}

pub enum MenuChoice { Dismissed, NativeNewItem, Shell { mutates: bool }, Delete, Rename, Paste, EmptyBin, Custom(u32) }

#[cfg(test)]
pub(super) fn command_verb(cm: &IContextMenu, id: i32) -> Option<String> { command_verb_offset(cm, (id - 1) as usize) }

pub(super) fn command_verb_offset(cm: &IContextMenu, offset: usize) -> Option<String> {
    unsafe {
        let mut verb = [0u16; 128];
        cm.GetCommandString(offset, GCS_VERBW, None, PSTR(verb.as_mut_ptr().cast()), verb.len() as u32).ok()?;
        let end = verb.iter().position(|&c| c == 0).unwrap_or(verb.len());
        Some(String::from_utf16_lossy(&verb[..end]).to_ascii_lowercase())
    }
}

/// Shell verbs that only open, inspect, print or copy data. Unknown extension verbs are treated as possibly
/// changing files: clearing undo history is safer than later undoing an operation older than such a change.
pub(super) fn shell_verb_is_read_only(verb: &str) -> bool {
    matches!(verb,
        "open" | "openas" | "openwith" | "opennew" | "opencontaining" | "explore" | "find" |
        "properties" | "copy" | "cut" | "copyaspath" | "print" | "printto" | "preview" | "share" |
        "pintohome" | "unpinfromhome" | "pintostart" | "unpinfromstart" | "pin" | "unpin" |
        "edit" | "play" | "browse" | "select" | "view" | "customize" | "tiles" | "window" |
        "display" | "personalize" | "nextdesktopbackground"
    )
}

pub(super) unsafe extern "system" fn menu_host_proc(h: windows_sys::Win32::Foundation::HWND, m: u32, wp: windows_sys::Win32::Foundation::WPARAM, lp: windows_sys::Win32::Foundation::LPARAM) -> windows_sys::Win32::Foundation::LRESULT {
    unsafe {
        match m {
            crate::WM_DRAWITEM | crate::WM_MEASUREITEM if crate::menu::message(h, m, lp) => 1,
            crate::WM_INITMENUPOPUP => {
                let res = menu_msg(m, wp, lp);
                // leave the rows of "Send to" alone: its handler finds the chosen one by position, one row less and it takes the next (#4086)
                if crate::menu::themed_shell_active() { crate::menu::init_shell_popup(wp as _); }
                res.unwrap_or_else(|| windows_sys::Win32::UI::WindowsAndMessaging::DefWindowProcW(h, m, wp, lp))
            }
            crate::WM_MENUCHAR if crate::menu::themed_shell_active() => menu_msg(m, wp, lp).filter(|&r| r != 0)
                .or_else(|| crate::menu::menu_char(lp as _, wp as u16))
                .unwrap_or_else(|| windows_sys::Win32::UI::WindowsAndMessaging::DefWindowProcW(h, m, wp, lp)),
            crate::WM_DRAWITEM | crate::WM_MEASUREITEM => menu_msg(m, wp, lp)
                .unwrap_or_else(|| windows_sys::Win32::UI::WindowsAndMessaging::DefWindowProcW(h, m, wp, lp)),
            _ => windows_sys::Win32::UI::WindowsAndMessaging::DefWindowProcW(h, m, wp, lp),
        }
    }
}

/// Finds the menu position of a plain shell command matching `verb` (e.g. `"open"`, `"delete"`, `"properties"`).
pub(super) unsafe fn find_verb_pos(cm: &IContextMenu, menu: HMENU, target_verb: &str) -> Option<u32> {
    unsafe {
        let count = GetMenuItemCount(Some(menu)).max(0) as u32;
        for pos in 0..count {
            let mut mi = MENUITEMINFOW { cbSize: size_of::<MENUITEMINFOW>() as u32, fMask: MIIM_FTYPE | MIIM_ID | MIIM_SUBMENU, ..Default::default() };
            if GetMenuItemInfoW(menu, pos, true, &mut mi).is_err() { continue; }
            if !is_plain_command(mi.fType.0, !mi.hSubMenu.is_invalid(), mi.wID) { continue; }
            if command_verb_offset(cm, (mi.wID - 1) as usize).is_some_and(|v| v == target_verb) { return Some(pos); }
        }
        None
    }
}

/// Inserts Explorer-equivalent items into their native Windows Explorer positions:
/// `MENU_OPEN_TAB`/`MENU_LOCATION*`/`MENU_PIN`/`MENU_WALLPAPER` right after `Open`,
/// `MENU_RENAME` after `Delete` (or before `Properties`), and remaining WinRust-exclusive tools
/// in a separated group before `Properties` (or at the bottom) so `Open` stays at the top.
pub(super) unsafe fn insert_selection_extras<T: AsRef<str>>(cm: &IContextMenu, menu: HMENU, extra: &[(u32, T)]) {
    if extra.is_empty() { return; }
    let (mut after_open, mut rename, mut other) = (Vec::new(), None, Vec::new());
    for (id, text) in extra {
        match *id {
            crate::MENU_OPEN_TAB | crate::MENU_LOCATION | crate::MENU_LOCATION_WIN
            | crate::MENU_PIN | crate::MENU_WALLPAPER => after_open.push((*id, text.as_ref())),
            crate::MENU_RENAME => rename = Some((*id, text.as_ref())),
            _ => other.push((*id, text.as_ref())),
        }
    }
    let ins = |pos: u32, id: u32, text: &str| unsafe {
        let t: Vec<u16> = text.encode_utf16().chain([0]).collect();
        let _ = InsertMenuW(menu, pos, MF_BYPOSITION | MF_STRING, id as usize, PCWSTR(t.as_ptr()));
    };
    unsafe {
        if let Some((id, text)) = rename {
            let pos = find_verb_pos(cm, menu, "delete").map(|p| p + 1).or_else(|| find_verb_pos(cm, menu, "properties"));
            if let Some(p) = pos { ins(p, id, text); } else { let t: Vec<u16> = text.encode_utf16().chain([0]).collect(); let _ = AppendMenuW(menu, MF_STRING, id as usize, PCWSTR(t.as_ptr())); }
        }
        if !other.is_empty() {
            if let Some(p) = find_verb_pos(cm, menu, "properties") {
                let _ = InsertMenuW(menu, p, MF_BYPOSITION | MF_SEPARATOR, 0, PCWSTR::null());
                for (id, text) in other.into_iter().rev() { ins(p, id, text); }
                let _ = InsertMenuW(menu, p, MF_BYPOSITION | MF_SEPARATOR, 0, PCWSTR::null());
            } else { insert_extra_items(menu, &other, true); }
        }
        if !after_open.is_empty() {
            let p = find_verb_pos(cm, menu, "open").map_or(0, |p| p + 1);
            for (id, text) in after_open.into_iter().rev() { ins(p, id, text); }
        }
    }
}

/// Inserts custom folder-background extras: prepends `MENU_BG_PASTE` / `MENU_BG_PASTE_SHORTCUT` at the top
/// (matching classic Windows Explorer, since `IShellFolder::CreateViewObject` omits view-owned Paste commands
/// unless hosted by `CDefView`), and appends remaining items at the bottom.
pub(super) unsafe fn insert_folder_bg_extras<T: AsRef<str>>(
    menu: HMENU,
    extra: &[(u32, T)],
    has_shell_paste: bool,
    can_paste: bool,
    can_paste_link: bool,
) {
    if extra.is_empty() { return; }
    let mut paste_items: Vec<(u32, &str, bool)> = Vec::new();
    let mut bottom: Vec<(u32, &str)> = Vec::new();
    for (id, text) in extra {
        match *id {
            crate::MENU_BG_PASTE if !has_shell_paste => paste_items.push((*id, text.as_ref(), can_paste)),
            crate::MENU_BG_PASTE_SHORTCUT if !has_shell_paste => paste_items.push((*id, text.as_ref(), can_paste_link)),
            crate::MENU_BG_PASTE | crate::MENU_BG_PASTE_SHORTCUT => {}
            _ => bottom.push((*id, text.as_ref())),
        }
    }
    unsafe {
        if !paste_items.is_empty() {
            let _ = InsertMenuW(menu, 0, MF_BYPOSITION | MF_SEPARATOR, 0, PCWSTR::null());
            for (id, text, enabled) in paste_items.into_iter().rev() {
                let t: Vec<u16> = text.encode_utf16().chain([0]).collect();
                let flags = MF_BYPOSITION | MF_STRING | if enabled { MENU_ITEM_FLAGS(0) } else { MF_GRAYED };
                let _ = InsertMenuW(menu, 0, flags, id as usize, PCWSTR(t.as_ptr()));
            }
        }
        if !bottom.is_empty() { insert_extra_items(menu, &bottom, true); }
    }
}
/// Adds custom WinRust entries to a Shell menu, either prepended at the top or appended at the bottom.
pub(super) unsafe fn insert_extra_items<T: AsRef<str>>(menu: HMENU, extra: &[(u32, T)], at_bottom: bool) {
    if extra.is_empty() { return; }
    let full_checked = crate::full_menu_marker().exists();
    unsafe {
        if at_bottom {
            let _ = AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null());
            for (id, text) in extra {
                let t: Vec<u16> = text.as_ref().encode_utf16().chain([0]).collect();
                let flags = if *id == crate::MENU_BG_FULL && full_checked { MF_STRING | MF_CHECKED } else { MF_STRING };
                let _ = AppendMenuW(menu, flags, *id as usize, PCWSTR(t.as_ptr()));
            }
        } else {
            let _ = InsertMenuW(menu, 0, MF_BYPOSITION | MF_SEPARATOR, 0, PCWSTR::null());
            for (id, text) in extra.iter().rev() {
                let t: Vec<u16> = text.as_ref().encode_utf16().chain([0]).collect();
                let flags = if *id == crate::MENU_BG_FULL && full_checked { MF_BYPOSITION | MF_STRING | MF_CHECKED } else { MF_BYPOSITION | MF_STRING };
                let _ = InsertMenuW(menu, 0, flags, *id as usize, PCWSTR(t.as_ptr()));
            }
        }
    }
}

/// Fills dynamic submenus of a shell context menu before its rows are copied into another menu.
pub(super) fn populate_submenus(cm: &IContextMenu, menu: HMENU) {
    if menu.is_invalid() { return; }
    // Native IContextMenu2 first: Shell's HandleMenuMsg fills the whole SendTo submenu, while its IContextMenu3
    // variant leaves only the first entry when called with LPARAM(0).
    let msgs = cm.cast::<IContextMenu2>().ok().map(MenuMessages::Native)
        .or_else(|| cm.cast::<IContextMenu3>().ok().map(MenuMessages::Themed));
    unsafe {
        let count = GetMenuItemCount(Some(menu)).max(0) as u32;
        for pos in 0..count {
            let sub = GetSubMenu(menu, pos as i32);
            if sub.is_invalid() { continue; }
            if let Some(ref msg) = msgs {
                let _ = msg.dispatch(crate::WM_INITMENUPOPUP, sub.0 as usize, 0, 0);
            }
            populate_submenus(cm, sub);
        }
    }
}

pub(super) fn query_populated(hr: HRESULT, items: i32) -> bool { hr.is_ok() || items > 0 }

/// Populates `menu` from `cm` in `[first..=last]` starting at `index`, keeping any items already inserted if a shell extension reports an error afterwards.
pub(super) unsafe fn query_shell_menu_range(cm: &IContextMenu, menu: HMENU, index: u32, first: u32, last: u32, flags: u32) -> Result<()> {
    let before = unsafe { GetMenuItemCount(Some(menu)).max(0) };
    let hr = unsafe { cm.QueryContextMenu(menu, index, first, last, flags) };
    let added = unsafe { GetMenuItemCount(Some(menu)).max(0) } - before;
    if !query_populated(hr, added) { hr.ok()?; }
    Ok(())
}

fn path_to_acp(dir: &Path) -> Vec<u8> {
    use windows_sys::Win32::Globalization::{CP_ACP, WideCharToMultiByte};
    let w: Vec<u16> = dir.as_os_str().encode_wide().chain([0]).collect();
    unsafe {
        let len = WideCharToMultiByte(CP_ACP, 0, w.as_ptr(), w.len() as i32, std::ptr::null_mut(), 0, std::ptr::null(), std::ptr::null_mut());
        if len <= 0 { return Vec::new(); }
        let mut out = vec![0u8; len as usize];
        let written = WideCharToMultiByte(CP_ACP, 0, w.as_ptr(), w.len() as i32, out.as_mut_ptr(), len, std::ptr::null(), std::ptr::null_mut());
        if written <= 0 { Vec::new() } else { out.truncate(written as usize); out }
    }
}

/// `wait`: CMIC_MASK_ASYNCOK on a thread with a message loop, CMIC_MASK_NOASYNC on one that ends after the call.
/// When `dir` is `Some`, passes both `lpDirectoryW` (with `CMIC_MASK_UNICODE`) and ANSI `lpDirectory` so
/// `Directory\Background\shell` verbs execute in that folder.
pub(super) unsafe fn invoke_shell_verb_offset(cm: &IContextMenu, hwnd: HWND, offset: usize, pt: POINT, wait: u32, dir: Option<&Path>) -> HRESULT {
    let dir_w: Option<Vec<u16>> = dir.map(|d| d.as_os_str().encode_wide().chain([0]).collect());
    let dir_a: Vec<u8> = dir.map(path_to_acp).unwrap_or_default();
    let mut ci = CMINVOKECOMMANDINFOEX {
        cbSize: size_of::<CMINVOKECOMMANDINFOEX>() as u32,
        fMask: CMIC_MASK_PTINVOKE | wait,
        hwnd,
        lpVerb: PCSTR(offset as *const u8),
        nShow: SW_SHOWNORMAL.0,
        ptInvoke: pt,
        ..Default::default()
    };
    if let Some(ref w) = dir_w {
        ci.fMask |= CMIC_MASK_UNICODE;
        ci.lpVerbW = PCWSTR(offset as *const u16);
        ci.lpDirectoryW = PCWSTR(w.as_ptr());
        if !dir_a.is_empty() { ci.lpDirectory = PCSTR(dir_a.as_ptr()); }
    }
    let before = top_windows();
    let command = &ci as *const _ as *const CMINVOKECOMMANDINFO;
    // Preserve S_FALSE (e.g. cancellation), which the Result wrapper folds into Ok(()).
    let res = unsafe { (Interface::vtable(cm).InvokeCommand)(Interface::as_raw(cm), command) };
    if res.is_ok() { keep_on_screen(before); }
    res
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn start_pin_verbs_are_hidden_and_home_pins_are_not() {
        assert!(is_start_pin_verb("PinToStartScreen"));
        assert!(is_start_pin_verb("UnpinFromStartScreen"));
        assert!(is_start_pin_verb("PinToStart"));
        assert!(is_start_pin_verb("unpinfromstart"));
        assert!(is_start_pin_verb("pin"));
        assert!(is_start_pin_verb("unpin"));
        assert!(!is_start_pin_verb("pintohome"));
        assert!(!is_start_pin_verb("unpinfromhome"));
        assert!(!is_start_pin_verb("taskbarpin"));
    }
}
