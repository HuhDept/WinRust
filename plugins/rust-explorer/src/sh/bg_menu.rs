use std::{collections::HashSet, ffi::c_void, mem::size_of, path::Path, ptr};
use windows::{
    core::*,
    Win32::{
        Foundation::*,
        System::{Com::{IServiceProvider, IServiceProvider_Impl}, Ole::IObjectWithSite},
        UI::{Shell::*, WindowsAndMessaging::*},
    },
};
use super::{
    fileop::item,
    menu::{MenuTarget, show_target},
    menu_util::{MenuChoice, MenuHandler, MenuMessages, command_verb_offset, find_verb_pos, hide_shell_open_location, hide_shell_pins, hide_shell_start_pins, insert_folder_bg_extras, insert_selection_extras, is_plain_command, query_shell_menu_range},
};

pub(super) mod new_menu_client;

pub(super) const SINGLE_FIRST: u32 = 1;
pub(super) const SINGLE_LAST: u32 = 0x7FFF;
pub(super) const PRIMARY_FIRST: u32 = 1;
pub(super) const PRIMARY_LAST: u32 = 0x3FFF;
pub(super) const SECONDARY_FIRST: u32 = 0x4000;
pub(super) const SECONDARY_LAST: u32 = 0x7FFF;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum ShellCmdSlot {
    Primary(u32),
    Secondary(u32),
}

pub(super) fn resolve_shell_cmd(id: i32, has_secondary: bool) -> Option<ShellCmdSlot> {
    if id <= 0 { return None; }
    let uid = id as u32;
    if !has_secondary {
        return (SINGLE_FIRST..=SINGLE_LAST).contains(&uid).then_some(ShellCmdSlot::Primary(uid - SINGLE_FIRST));
    }
    if (PRIMARY_FIRST..=PRIMARY_LAST).contains(&uid) {
        Some(ShellCmdSlot::Primary(uid - PRIMARY_FIRST))
    } else if (SECONDARY_FIRST..=SECONDARY_LAST).contains(&uid) {
        Some(ShellCmdSlot::Secondary(uid - SECONDARY_FIRST))
    } else {
        None
    }
}

pub(super) struct ContextMenus {
    primary: IContextMenu,
    _primary_site: BgSiteGuard,
    secondary: Option<IContextMenu>,
}

impl ContextMenus {
    pub(super) fn single(primary: IContextMenu, site: BgSiteGuard) -> Self {
        Self { primary, _primary_site: site, secondary: None }
    }

    pub(super) unsafe fn populate(&self, menu: HMENU, flags: u32) -> Result<()> {
        let Some(ref sec) = self.secondary else {
            return unsafe { query_shell_menu_range(&self.primary, menu, 0, SINGLE_FIRST, SINGLE_LAST, flags) };
        };
        let p_res = unsafe { query_shell_menu_range(&self.primary, menu, 0, PRIMARY_FIRST, PRIMARY_LAST, flags) };
        let (seen_submenus, seen_verbs) = unsafe { collect_top_level(&self.primary, menu, PRIMARY_FIRST, PRIMARY_LAST) };
        let primary_count = unsafe { GetMenuItemCount(Some(menu)).max(0) as u32 };
        if primary_count > 0 {
            let _ = unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null()) };
        }
        let sec_start = unsafe { GetMenuItemCount(Some(menu)).max(0) as u32 };
        let s_res = unsafe { query_shell_menu_range(sec, menu, sec_start, SECONDARY_FIRST, SECONDARY_LAST, flags) };
        if p_res.is_err() && s_res.is_err() {
            return p_res;
        }
        unsafe {
            dedup_secondary(sec, menu, sec_start, &seen_submenus, &seen_verbs);
            collapse_separators(menu);
        }
        Ok(())
    }

    pub(super) fn hide_open_location(&self, menu: HMENU) {
        let p_last = if self.secondary.is_some() { PRIMARY_LAST } else { SINGLE_LAST };
        hide_shell_open_location(&self.primary, menu, PRIMARY_FIRST, p_last);
        if let Some(ref sec) = self.secondary {
            hide_shell_open_location(sec, menu, SECONDARY_FIRST, SECONDARY_LAST);
        }
    }

    pub(super) fn hide_pins(&self, menu: HMENU, hide_home: bool) {
        let p_last = if self.secondary.is_some() { PRIMARY_LAST } else { SINGLE_LAST };
        if hide_home { hide_shell_pins(&self.primary, menu, PRIMARY_FIRST, p_last); }
        hide_shell_start_pins(&self.primary, menu, PRIMARY_FIRST, p_last);
        if let Some(ref sec) = self.secondary {
            if hide_home { hide_shell_pins(sec, menu, SECONDARY_FIRST, SECONDARY_LAST); }
            hide_shell_start_pins(sec, menu, SECONDARY_FIRST, SECONDARY_LAST);
        }
    }

    pub(super) fn prepare<T: AsRef<str>>(&self, menu: HMENU, extra: &[(u32, T)], at_bottom: bool) {
        if extra.iter().any(|(id, _)| *id == crate::MENU_LOCATION) { self.hide_open_location(menu); }
        self.hide_pins(menu, extra.iter().any(|(id, _)| *id == crate::MENU_PIN));
        unsafe {
            if at_bottom {
                let has_shell_paste = find_verb_pos(&self.primary, menu, "paste").is_some();
                insert_folder_bg_extras(menu, extra, has_shell_paste, crate::sh::can_paste(), crate::sh::can_paste_link() && !crate::in_zip());
            } else {
                insert_selection_extras(&self.primary, menu, extra);
            }
        }
    }

    pub(super) fn messages(&self, themed: bool) -> Vec<MenuHandler> {
        let mut out = Vec::new();
        let p_last = if self.secondary.is_some() { PRIMARY_LAST } else { SINGLE_LAST };
        if let Some(msg) = MenuMessages::from_cm(&self.primary, themed) {
            out.push(MenuHandler { first: PRIMARY_FIRST, last: p_last, msg });
        }
        if let Some(ref sec) = self.secondary
            && let Some(msg) = MenuMessages::from_cm(sec, themed)
        {
            out.push(MenuHandler { first: SECONDARY_FIRST, last: SECONDARY_LAST, msg });
        }
        out
    }

    pub(super) fn resolve(&self, id: i32) -> Option<(&IContextMenu, usize)> {
        match resolve_shell_cmd(id, self.secondary.is_some())? {
            ShellCmdSlot::Primary(off) => Some((&self.primary, off as usize)),
            ShellCmdSlot::Secondary(off) => self.secondary.as_ref().map(|cm| (cm, off as usize)),
        }
    }
}

/// Custom menu entries (plain items, separators, or nested submenus) prepended to a native Shell menu.
#[derive(Clone, Debug)]
pub enum ShellEntry {
    Item { id: u32, text: String, checked: bool },
    Sep,
    Submenu { text: String, items: Vec<ShellEntry> },
}

pub(super) fn entry_contains_id(entries: &[ShellEntry], id: u32) -> bool {
    entries.iter().any(|e| match e {
        ShellEntry::Item { id: item_id, .. } => *item_id == id,
        ShellEntry::Submenu { items, .. } => entry_contains_id(items, id),
        ShellEntry::Sep => false,
    })
}

unsafe fn append_entries(menu: HMENU, entries: &[ShellEntry]) {
    for entry in entries {
        match entry {
            ShellEntry::Sep => { let _ = unsafe { AppendMenuW(menu, MF_SEPARATOR, 0, PCWSTR::null()) }; }
            ShellEntry::Item { id, text, checked } => {
                let t: Vec<u16> = text.encode_utf16().chain([0]).collect();
                let flags = if *checked { MF_STRING | MF_CHECKED } else { MF_STRING };
                let _ = unsafe { AppendMenuW(menu, flags, *id as usize, PCWSTR(t.as_ptr())) };
            }
            ShellEntry::Submenu { text, items } => {
                if let Ok(sub) = unsafe { CreatePopupMenu() } {
                    unsafe { append_entries(sub, items); }
                    let t: Vec<u16> = text.encode_utf16().chain([0]).collect();
                    let _ = unsafe { AppendMenuW(menu, MF_POPUP, sub.0 as usize, PCWSTR(t.as_ptr())) };
                }
            }
        }
    }
}

/// Prepends `entries` (plus a trailing separator) at the top of `menu` so desktop View/Sort/Refresh/Paste
/// sit where `SHELLDLL_DefView` places them in Windows Explorer.
pub(super) unsafe fn insert_top_entries(menu: HMENU, entries: &[ShellEntry]) {
    if entries.is_empty() { return; }
    let mut pos = 0u32;
    for entry in entries {
        match entry {
            ShellEntry::Sep => { let _ = unsafe { InsertMenuW(menu, pos, MF_BYPOSITION | MF_SEPARATOR, 0, PCWSTR::null()) }; }
            ShellEntry::Item { id, text, checked } => {
                let t: Vec<u16> = text.encode_utf16().chain([0]).collect();
                let flags = MF_BYPOSITION | MF_STRING | if *checked { MF_CHECKED } else { MENU_ITEM_FLAGS(0) };
                let _ = unsafe { InsertMenuW(menu, pos, flags, *id as usize, PCWSTR(t.as_ptr())) };
            }
            ShellEntry::Submenu { text, items } => {
                if let Ok(sub) = unsafe { CreatePopupMenu() } {
                    unsafe { append_entries(sub, items); }
                    let t: Vec<u16> = text.encode_utf16().chain([0]).collect();
                    let _ = unsafe { InsertMenuW(menu, pos, MF_BYPOSITION | MF_POPUP, sub.0 as usize, PCWSTR(t.as_ptr())) };
                }
            }
        }
        pos += 1;
    }
    let _ = unsafe { InsertMenuW(menu, pos, MF_BYPOSITION | MF_SEPARATOR, 0, PCWSTR::null()) };
}

unsafe fn item_label(menu: HMENU, pos: u32) -> String {
    let mut b = [0u16; 256];
    let n = unsafe { GetMenuStringW(menu, pos, Some(&mut b), MF_BYPOSITION) };
    String::from_utf16_lossy(&b[..n.max(0) as usize]).replace('&', "").trim().to_lowercase()
}

unsafe fn collect_top_level(cm: &IContextMenu, menu: HMENU, first: u32, last: u32) -> (HashSet<String>, HashSet<String>) {
    let (mut submenus, mut verbs) = (HashSet::new(), HashSet::new());
    let count = unsafe { GetMenuItemCount(Some(menu)).max(0) as u32 };
    for pos in 0..count {
        let mut mi = MENUITEMINFOW { cbSize: size_of::<MENUITEMINFOW>() as u32, fMask: MIIM_FTYPE | MIIM_ID | MIIM_SUBMENU, ..Default::default() };
        if unsafe { GetMenuItemInfoW(menu, pos, true, &mut mi) }.is_err() { continue; }
        if (mi.fType.0 & MFT_SEPARATOR.0) != 0 { continue; }
        if !mi.hSubMenu.is_invalid() {
            let lbl = unsafe { item_label(menu, pos) };
            if !lbl.is_empty() { submenus.insert(lbl); }
        } else if (first..=last).contains(&mi.wID) && is_plain_command(mi.fType.0, false, mi.wID)
            && let Some(v) = command_verb_offset(cm, (mi.wID - first) as usize)
            && !v.is_empty()
        {
            verbs.insert(v);
        }
    }
    (submenus, verbs)
}

unsafe fn dedup_secondary(cm: &IContextMenu, menu: HMENU, sec_start: u32, seen_submenus: &HashSet<String>, seen_verbs: &HashSet<String>) {
    let count = unsafe { GetMenuItemCount(Some(menu)).max(0) as u32 };
    for pos in (sec_start..count).rev() {
        let mut mi = MENUITEMINFOW { cbSize: size_of::<MENUITEMINFOW>() as u32, fMask: MIIM_FTYPE | MIIM_ID | MIIM_SUBMENU, ..Default::default() };
        if unsafe { GetMenuItemInfoW(menu, pos, true, &mut mi) }.is_err() { continue; }
        if (mi.fType.0 & MFT_SEPARATOR.0) != 0 { continue; }
        let dup_submenu = !mi.hSubMenu.is_invalid() && {
            let lbl = unsafe { item_label(menu, pos) };
            !lbl.is_empty() && seen_submenus.contains(&lbl)
        };
        let dup_verb = mi.hSubMenu.is_invalid()
            && (SECONDARY_FIRST..=SECONDARY_LAST).contains(&mi.wID)
            && is_plain_command(mi.fType.0, false, mi.wID)
            && command_verb_offset(cm, (mi.wID - SECONDARY_FIRST) as usize).is_some_and(|v| !v.is_empty() && seen_verbs.contains(&v));
        if dup_submenu || dup_verb {
            let _ = unsafe { DeleteMenu(menu, pos, MF_BYPOSITION) };
        }
    }
}

unsafe fn collapse_separators(menu: HMENU) {
    let is_sep = |pos: u32| -> bool {
        let mut mi = MENUITEMINFOW { cbSize: size_of::<MENUITEMINFOW>() as u32, fMask: MIIM_FTYPE, ..Default::default() };
        unsafe { GetMenuItemInfoW(menu, pos, true, &mut mi).is_ok() && (mi.fType.0 & MFT_SEPARATOR.0) != 0 }
    };
    let mut prev_sep = true;
    let mut pos = 0u32;
    while (pos as i32) < unsafe { GetMenuItemCount(Some(menu)).max(0) } {
        if is_sep(pos) {
            if prev_sep {
                let _ = unsafe { DeleteMenu(menu, pos, MF_BYPOSITION) };
                continue;
            }
            prev_sep = true;
        } else {
            prev_sep = false;
        }
        pos += 1;
    }
    while let count = unsafe { GetMenuItemCount(Some(menu)) } && count > 0 && is_sep((count - 1) as u32) {
        let _ = unsafe { DeleteMenu(menu, (count - 1) as u32, MF_BYPOSITION) };
    }
}

/// Minimal `IServiceProvider` + `IFolderView` site for folder-background `IContextMenu` instances.
/// Cascading `ExtendedSubCommandsKey` / `SubCommands` handlers (e.g. PowerShell 7, Give access to)
/// query `SID_SFolderView` -> `IFolderView::Items(SVGIO_SELECTION | SVGIO_FLAG_VIEWORDER, IID_IShellItemArray)`
/// during `WM_INITMENUPOPUP`; without a site they collapse to an empty submenu.
#[implement(IServiceProvider, IFolderView)]
struct BgFolderSite {
    folder: IShellFolder,
    item: IShellItem,
    items: IShellItemArray,
    new_menu_client: Option<INewMenuClient>,
}

impl IServiceProvider_Impl for BgFolderSite_Impl {
    fn QueryService(&self, guidservice: *const GUID, riid: *const GUID, ppv: *mut *mut c_void) -> Result<()> {
        unsafe {
            if ppv.is_null() { return Err(E_POINTER.into()); }
            *ppv = ptr::null_mut();
            // SID_SNewMenuClient is IID_INewMenuClient in the SDK. Return only the requested interface.
            if guidservice.as_ref() == Some(&INewMenuClient::IID) {
                return match (&self.new_menu_client, riid.as_ref()) {
                    (Some(client), Some(iid)) if *iid == INewMenuClient::IID => client.query(iid, ppv).ok(),
                    _ => Err(E_NOINTERFACE.into()),
                };
            }
            if riid.as_ref() == Some(&INewMenuClient::IID) { return Err(E_NOINTERFACE.into()); }
            let wants_fv = (!riid.is_null() && *riid == IFolderView::IID)
                || (!guidservice.is_null() && *guidservice == IFolderView::IID);
            if wants_fv {
                let fv: IFolderView = self.to_interface();
                *ppv = fv.into_raw();
                return Ok(());
            }
            Err(E_NOINTERFACE.into())
        }
    }
}

impl IFolderView_Impl for BgFolderSite_Impl {
    fn GetCurrentViewMode(&self) -> Result<u32> { Ok(FVM_DETAILS.0 as u32) }
    fn SetCurrentViewMode(&self, _: u32) -> Result<()> { Err(E_NOTIMPL.into()) }
    fn GetFolder(&self, riid: *const GUID, ppv: *mut *mut c_void) -> Result<()> {
        unsafe {
            if riid.is_null() || ppv.is_null() { return Err(E_POINTER.into()); }
            *ppv = ptr::null_mut();
            if self.folder.query(riid, ppv).is_ok() { return Ok(()); }
            if self.item.query(riid, ppv).is_ok() { return Ok(()); }
            Err(E_NOINTERFACE.into())
        }
    }
    fn Item(&self, _: i32) -> Result<*mut Common::ITEMIDLIST> { Err(E_FAIL.into()) }
    fn ItemCount(&self, _: &_SVGIO) -> Result<i32> { Ok(0) }
    fn Items(&self, _: &_SVGIO, riid: *const GUID, ppv: *mut *mut c_void) -> Result<()> {
        unsafe {
            if riid.is_null() || ppv.is_null() { return Err(E_POINTER.into()); }
            *ppv = ptr::null_mut();
            self.items.query(riid, ppv).ok()
        }
    }
    fn GetSelectionMarkedItem(&self) -> Result<i32> { Err(E_FAIL.into()) }
    fn GetFocusedItem(&self) -> Result<i32> { Err(E_FAIL.into()) }
    fn GetItemPosition(&self, _: *const Common::ITEMIDLIST) -> Result<POINT> { Err(E_NOTIMPL.into()) }
    fn GetSpacing(&self, _: *mut POINT) -> Result<()> { Err(E_NOTIMPL.into()) }
    fn GetDefaultSpacing(&self) -> Result<POINT> { Err(E_NOTIMPL.into()) }
    fn GetAutoArrange(&self) -> Result<()> { Err(S_FALSE.into()) }
    fn SelectItem(&self, _: i32, _: u32) -> Result<()> { Err(E_NOTIMPL.into()) }
    fn SelectAndPositionItems(&self, _: u32, _: *const *const Common::ITEMIDLIST, _: *const POINT, _: u32) -> Result<()> { Err(E_NOTIMPL.into()) }
}

/// Clears `IObjectWithSite::SetSite(None)` when the context menu finishes to avoid COM reference cycles.
pub(super) struct BgSiteGuard(Option<IObjectWithSite>);
impl BgSiteGuard {
    pub(super) fn none() -> Self { Self(None) }
}
impl Drop for BgSiteGuard {
    fn drop(&mut self) {
        if let Some(ows) = self.0.take() {
            unsafe { let _ = ows.SetSite(None); }
        }
    }
}

/// Binds a real filesystem directory to Windows' native folder background `IContextMenu`
/// (`HKCR\Directory\Background\shell` and `shellex\ContextMenuHandlers`, #2882),
/// attaching an `IFolderView` site so cascading `ExtendedSubCommandsKey` / `Sharing` submenus populate.
pub(super) unsafe fn folder_bg_context_menu(hwnd: HWND, dir: &Path, new_menu_client: Option<INewMenuClient>) -> Result<(IContextMenu, BgSiteGuard)> {
    let dir_buf = dir.to_path_buf();
    unsafe {
        let shell_item = item(&dir_buf)?;
        let folder: IShellFolder = shell_item.BindToHandler(None, &BHID_SFObject)?;
        let cm: IContextMenu = folder.CreateViewObject(hwnd)?;
        let guard = match (cm.cast::<IObjectWithSite>(), SHCreateShellItemArrayFromShellItem(&shell_item)) {
            (Ok(ows), Ok(items)) => {
                let site: IUnknown = BgFolderSite { folder, item: shell_item, items, new_menu_client }.into();
                if ows.SetSite(&site).is_ok() { BgSiteGuard(Some(ows)) } else { BgSiteGuard::none() }
            }
            _ => BgSiteGuard::none(),
        };
        Ok((cm, guard))
    }
}

/// Binds the Windows desktop background `IContextMenu`
/// (`HKCR\DesktopBackground\Shell` and `ShellEx\ContextMenuHandlers`).
pub(super) unsafe fn desktop_bg_context_menu(hwnd: HWND) -> Result<IContextMenu> {
    unsafe { SHGetDesktopFolder()?.CreateViewObject(hwnd) }
}

/// Combines `Directory\Background` for `dir` (primary `1..=0x3FFF`) with `DesktopBackground`
/// (secondary `0x4000..=0x7FFF`) so right-clicking the desktop shows both custom folder handlers
/// and desktop-only actions (Display settings, Personalize, GPU panels).
pub(super) unsafe fn desktop_combined_context_menus(hwnd: HWND, dir: &Path) -> Result<ContextMenus> {
    match (unsafe { folder_bg_context_menu(hwnd, dir, None) }, unsafe { desktop_bg_context_menu(hwnd) }) {
        (Ok((primary, site)), Ok(secondary)) => Ok(ContextMenus { primary, _primary_site: site, secondary: Some(secondary) }),
        (Ok((primary, site)), Err(_)) => Ok(ContextMenus::single(primary, site)),
        (Err(_), Ok(primary)) => Ok(ContextMenus::single(primary, BgSiteGuard::none())),
        (Err(e), Err(_)) => Err(e),
    }
}

/// Shows Windows' native desktop background Shell context menu with `top` (View/Sort/Refresh/Paste)
/// prepended at the top and `extra` appended at the bottom.
pub fn show_desktop_bg(
    h: *mut c_void,
    dir: &Path,
    top: Vec<ShellEntry>,
    extra: &[(u32, &str)],
    at: Option<windows_sys::Win32::Foundation::POINT>,
    force_shift: bool,
) -> Result<MenuChoice> {
    show_target(h, MenuTarget::DesktopBg { dir: dir.to_path_buf(), top, force_shift }, extra, at, true)
}

/// Shows Windows' native folder background Shell context menu for `dir` with `extra` appended at the bottom.
pub fn show_folder_bg(
    h: *mut c_void,
    dir: &Path,
    extra: &[(u32, &str)],
    at: Option<windows_sys::Win32::Foundation::POINT>,
) -> Result<MenuChoice> {
    show_target(h, MenuTarget::FolderBg(dir.to_path_buf()), extra, at, true)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use windows::Win32::{
        System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize},
        UI::WindowsAndMessaging::{
            CreatePopupMenu, DestroyMenu, GetMenuItemCount, GetMenuItemID, GetMenuItemInfoW,
            MENUITEMINFOW, MIIM_SUBMENU, WM_INITMENUPOPUP,
        },
    };
    use super::super::menu_util::insert_extra_items;

    #[test]
    fn new_menu_service_returns_the_typed_adapter_only_for_its_iid() {
        unsafe {
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
            let dir = std::env::current_dir().unwrap();
            let item = item(&dir).unwrap();
            let folder = item.BindToHandler(None, &BHID_SFObject).unwrap();
            let items = SHCreateShellItemArrayFromShellItem(&item).unwrap();
            let pidl = SHGetIDListFromObject(&item).unwrap();
            let capture = new_menu_client::NewMenuClient::new();
            let client: INewMenuClient = capture.to_interface();
            let site: IServiceProvider = BgFolderSite { folder, item, items, new_menu_client: Some(client.clone()) }.into();
            let queried: INewMenuClient = site.QueryService(&INewMenuClient::IID).unwrap();
            assert_eq!(queried.cast::<IUnknown>().unwrap(), client.cast::<IUnknown>().unwrap());
            assert_eq!(site.QueryService::<INewMenuClient>(&IFolderView::IID).unwrap_err().code(), E_NOINTERFACE);
            assert_eq!(queried.IncludeItems().unwrap(), NMCII_ITEMS.0 | NMCII_FOLDERS.0);
            assert_eq!(site.cast::<INewMenuClient>().unwrap_err().code(), E_NOINTERFACE);
            assert_eq!(site.QueryService::<IFolderView>(&INewMenuClient::IID).unwrap_err().code(), E_NOINTERFACE);
            let view: IFolderView = site.QueryService(&IFolderView::IID).unwrap();
            assert_eq!(view.cast::<IUnknown>().unwrap(), site.cast::<IUnknown>().unwrap());
            drop((view, site, client));
            // The returned interface owns its reference. Reproduce both calls with a real absolute PIDL.
            let resolved = capture.invoke(|| {
                queried.SelectAndEditItem(pidl, 0x04).unwrap();
                queried.SelectAndEditItem(pidl, 0x07).unwrap();
                S_OK
            });
            windows::Win32::System::Com::CoTaskMemFree(Some(pidl.cast()));
            assert_eq!(fs::canonicalize(resolved.unwrap()).unwrap(), fs::canonicalize(dir).unwrap());
            drop((queried, capture));
            CoUninitialize();
        }
    }

    #[test]
    fn resolve_shell_cmd_dispatches_disjoint_ranges_and_rejects_custom_ids() {
        assert_eq!(resolve_shell_cmd(0, true), None);
        assert_eq!(resolve_shell_cmd(-1, true), None);
        assert_eq!(resolve_shell_cmd(1, true), Some(ShellCmdSlot::Primary(0)));
        assert_eq!(resolve_shell_cmd(0x3FFF, true), Some(ShellCmdSlot::Primary(0x3FFE)));
        assert_eq!(resolve_shell_cmd(0x4000, true), Some(ShellCmdSlot::Secondary(0)));
        assert_eq!(resolve_shell_cmd(0x4005, true), Some(ShellCmdSlot::Secondary(5)));
        assert_eq!(resolve_shell_cmd(0x7FFF, true), Some(ShellCmdSlot::Secondary(0x3FFF)));
        assert_eq!(resolve_shell_cmd(crate::MENU_NEW_FENCE as i32, true), None);
        assert_eq!(resolve_shell_cmd(crate::MENU_BG_FULL as i32, true), None);
        assert_eq!(resolve_shell_cmd(crate::MENU_MORE as i32, true), None);
        // Single-menu mode spans 1..=0x7FFF against Primary.
        assert_eq!(resolve_shell_cmd(0x4000, false), Some(ShellCmdSlot::Primary(0x3FFF)));
        assert_eq!(resolve_shell_cmd(0x7FFF, false), Some(ShellCmdSlot::Primary(0x7FFE)));
        assert_eq!(resolve_shell_cmd(crate::MENU_BG_FULL as i32, false), None);
    }

    #[test]
    fn desktop_combined_menu_merges_folder_and_desktop_preserving_submenus() {
        struct ComGuard(bool);
        impl Drop for ComGuard { fn drop(&mut self) { if self.0 { unsafe { CoUninitialize(); } } } }

        let dir = std::env::temp_dir().join(format!("rx-desktop-combined-menu-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let (count, after_extra, penult_id, last_id, has_primary, has_secondary) = unsafe {
            let _com = ComGuard(CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok());
            let cms = desktop_combined_context_menus(HWND::default(), &dir).unwrap();
            let menu = CreatePopupMenu().unwrap();
            cms.populate(menu, CMF_NORMAL | CMF_EXPLORE | CMF_NODEFAULT).unwrap();
            let count = GetMenuItemCount(Some(menu));
            let (mut has_primary, mut has_secondary) = (false, false);
            for pos in 0..count.max(0) as u32 {
                let mut mi = MENUITEMINFOW { cbSize: size_of::<MENUITEMINFOW>() as u32, fMask: MIIM_ID | MIIM_SUBMENU | MIIM_FTYPE, ..Default::default() };
                if GetMenuItemInfoW(menu, pos, true, &mut mi).is_ok() {
                    if (PRIMARY_FIRST..=PRIMARY_LAST).contains(&mi.wID) { has_primary = true; }
                    if (SECONDARY_FIRST..=SECONDARY_LAST).contains(&mi.wID) { has_secondary = true; }
                }
            }
            let extra = [
                (crate::MENU_NEW_FENCE, "New fence".to_string()),
                (crate::MENU_BG_FULL, "Show full menu".to_string()),
            ];
            insert_extra_items(menu, &extra, true);
            let after_extra = GetMenuItemCount(Some(menu));
            let penult_id = GetMenuItemID(menu, after_extra - 2);
            let last_id = GetMenuItemID(menu, after_extra - 1);
            DestroyMenu(menu).unwrap();
            drop(cms);
            (count, after_extra, penult_id, last_id, has_primary, has_secondary)
        };

        let _ = fs::remove_dir_all(&dir);
        assert!(count > 0, "expected combined desktop menu items, got {count}");
        assert!(has_primary, "expected items from Directory\\Background (1..=0x3FFF)");
        assert!(has_secondary, "expected items from DesktopBackground (0x4000..=0x7FFF)");
        assert_eq!(after_extra, count + 3, "expected separator + two extra items appended at bottom");
        assert_eq!(penult_id, crate::MENU_NEW_FENCE);
        assert_eq!(last_id, crate::MENU_BG_FULL);
    }

    #[test]
    fn folder_bg_context_menu_binds_and_populates_real_temp_directory() {
        super::super::init();
        let dir = std::env::temp_dir().join(format!("rx-folder-bg-menu-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let (count, after_extra, last_id) = unsafe {
            let (cm, _site) = folder_bg_context_menu(HWND::default(), &dir, None).unwrap();
            let menu = CreatePopupMenu().unwrap();
            let loaded = cm.QueryContextMenu(menu, 0, 1, 0x7FFF, CMF_NORMAL | CMF_EXPLORE);
            let count = GetMenuItemCount(Some(menu));
            let extra = [(crate::MENU_BG_FULL, "Show full menu".to_string())];
            insert_extra_items(menu, &extra, true);
            let after_extra = GetMenuItemCount(Some(menu));
            let last_id = GetMenuItemID(menu, after_extra - 1);
            DestroyMenu(menu).unwrap();
            drop(cm);
            loaded.ok().unwrap();
            (count, after_extra, last_id)
        };

        let _ = fs::remove_dir_all(&dir);
        assert!(count > 0, "expected Windows folder background menu items, got {count}");
        assert_eq!(after_extra, count + 2, "expected separator + extra item appended at bottom");
        assert_eq!(last_id, crate::MENU_BG_FULL);
    }

    #[test]
    fn folder_bg_paste_is_placed_at_top_when_shell_omits_it() {
        use windows::Win32::UI::WindowsAndMessaging::{GetMenuState, MF_BYPOSITION, MF_GRAYED};
        unsafe {
            let menu = CreatePopupMenu().unwrap();
            let existing = crate::w("Properties");
            let _ = windows::Win32::UI::WindowsAndMessaging::AppendMenuW(
                menu,
                windows::Win32::UI::WindowsAndMessaging::MF_STRING,
                1,
                PCWSTR(existing.as_ptr()),
            );
            super::super::menu_util::insert_folder_bg_extras(
                menu,
                &[
                    (crate::MENU_BG_PASTE, "Paste"),
                    (crate::MENU_BG_PASTE_SHORTCUT, "Paste shortcut"),
                    (crate::MENU_BG_FULL, "Full"),
                ],
                false,
                true,
                false,
            );
            // Paste (enabled), Paste shortcut (greyed), sep, Properties, sep, Full
            assert_eq!(GetMenuItemCount(Some(menu)), 6);
            assert_eq!(GetMenuItemID(menu, 0), crate::MENU_BG_PASTE);
            assert_eq!(GetMenuState(menu, 0, MF_BYPOSITION) & MF_GRAYED.0, 0, "Paste must be enabled when clipboard has files");
            assert_eq!(GetMenuItemID(menu, 1), crate::MENU_BG_PASTE_SHORTCUT);
            assert_ne!(GetMenuState(menu, 1, MF_BYPOSITION) & MF_GRAYED.0, 0, "Paste shortcut must be greyed when unavailable");
            assert_eq!(GetMenuItemID(menu, 5), crate::MENU_BG_FULL);
            DestroyMenu(menu).unwrap();

            // When Shell already provides a native Paste verb, custom Paste rows are omitted (no duplicate).
            let menu2 = CreatePopupMenu().unwrap();
            let _ = windows::Win32::UI::WindowsAndMessaging::AppendMenuW(
                menu2,
                windows::Win32::UI::WindowsAndMessaging::MF_STRING,
                1,
                PCWSTR(existing.as_ptr()),
            );
            super::super::menu_util::insert_folder_bg_extras(
                menu2,
                &[
                    (crate::MENU_BG_PASTE, "Paste"),
                    (crate::MENU_BG_PASTE_SHORTCUT, "Paste shortcut"),
                    (crate::MENU_BG_FULL, "Full"),
                ],
                true,
                true,
                true,
            );
            assert_eq!(GetMenuItemCount(Some(menu2)), 3, "Properties + sep + Full");
            assert_eq!(GetMenuItemID(menu2, 2), crate::MENU_BG_FULL);
            DestroyMenu(menu2).unwrap();
        }
    }

    #[test]
    fn folder_bg_submenus_populate_via_folder_view_site() {
        super::super::init();
        let dir = std::env::temp_dir().join(format!("rx-folder-bg-submenus-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();

        let (submenus_checked, empty_after_init) = unsafe {
            let (cm, _site) = folder_bg_context_menu(HWND::default(), &dir, None).unwrap();
            let cm2: IContextMenu2 = cm.cast().unwrap();
            let menu = CreatePopupMenu().unwrap();
            cm.QueryContextMenu(menu, 0, 1, 0x7FFF, CMF_NORMAL | CMF_EXPLORE).ok().unwrap();
            let count = GetMenuItemCount(Some(menu)).max(0) as u32;
            let (mut checked, mut empty) = (0usize, 0usize);
            for pos in 0..count {
                let mut mi = MENUITEMINFOW {
                    cbSize: std::mem::size_of::<MENUITEMINFOW>() as u32,
                    fMask: MIIM_SUBMENU,
                    ..Default::default()
                };
                if GetMenuItemInfoW(menu, pos, true, &mut mi).is_ok() && !mi.hSubMenu.is_invalid() {
                    checked += 1;
                    let _ = cm2.HandleMenuMsg(WM_INITMENUPOPUP, WPARAM(mi.hSubMenu.0 as usize), LPARAM(pos as isize));
                    if GetMenuItemCount(Some(mi.hSubMenu)) <= 0 { empty += 1; }
                }
            }
            DestroyMenu(menu).unwrap();
            (checked, empty)
        };

        let _ = fs::remove_dir_all(&dir);
        assert!(submenus_checked > 0, "expected at least one submenu (e.g. New)");
        assert_eq!(empty_after_init, 0, "cascading folder-background submenus must not collapse to 0 items");
    }

    #[test]
    fn folder_bg_context_menu_rejects_missing_directory() {
        super::super::init();
        let missing = std::env::temp_dir().join(format!("rx-folder-bg-missing-{}", std::process::id()));
        let _ = fs::remove_dir_all(&missing);
        let res = unsafe { folder_bg_context_menu(HWND::default(), &missing, None) };
        assert!(res.is_err());
    }
}
