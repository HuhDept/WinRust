use super::*;

// ---------- menus ----------

pub(crate) const M_SHEET: usize = 1; // new sheet
pub(crate) const M_DELSHEET: usize = 2;
pub(crate) const M_MAP: usize = 3;
pub(crate) const M_UNMAP: usize = 4;
pub(crate) const M_ICONS: usize = 5;
pub(crate) const M_LIST: usize = 6;
pub(crate) const M_DELETE: usize = 11;
pub(crate) const M_RENAME: usize = 22;
pub(crate) const M_SORT_NAME: usize = 30;
pub(crate) const M_SORT_DATE: usize = 31;
pub(crate) const M_SORT_SIZE: usize = 32;
const M_SORT_TYPE: usize = 33;
const M_ASC: usize = 34;
const M_DESC: usize = 35;
const M_MANUAL: usize = 36;
/// Top entry added to the Shell's own file menu for members of a WinRust item sheet (not a mirrored folder).
pub(crate) const SHELL_RELEASE_ID: u32 = 0x901C;

/// The icon size menu ids in desktop preset order (7..=10).
pub(crate) const SIZES: [(usize, u32); 4] = [(7, 75), (8, 85), (9, 100), (10, 125)];

/// The filesystem paths of the selected fence items, in display order, and whether this is an items sheet whose
/// membership can be released. A folder mirror returns real files under that folder; a pane/namespace row returns none.
pub(crate) fn selected_item_paths(i: usize, selected: &[usize]) -> (Vec<PathBuf>, bool) {
    FENCES.lock().ok().and_then(|f| {
        let f = f.get(i)?;
        let s = f.sheets.get(f.active)?;
        let paths = selected.iter().filter_map(|&k| s.items.get(k).map(|name| item_path(s, name))).collect();
        Some((paths, s.dir().is_none()))
    }).unwrap_or((vec![], false))
}

/// Right-click on one or more fence items opens the real Shell context menu for those exact filesystem paths, so the
/// registered verbs of each file type (7-Zip, Office, Open with, Send to, Properties, …) are available. Multiple
/// selected items are passed together, as Explorer does. The owner desktop window hosts the menu and post-menu
/// work, exactly like the desktop's own item menu. Ordinary item sheets also get one WinRust entry on top to release
/// the selected icons back to the desktop; mirrored files stay in their folder and have no such entry.
pub(crate) unsafe fn item_menu(h: HWND, i: usize, k: usize, at: POINT) {
    unsafe {
    // Right-clicking a member of a multi-selection keeps it, so every command acts on the whole selection.
    let selected = {
        let chosen = selection_indices(i);
        if chosen.is_empty() { vec![k] } else { chosen }
    };
    let (paths, items_sheet) = selected_item_paths(i, &selected);
    if paths.is_empty() { return; }
    let owner = GetWindow(h, GW_OWNER);
    let shell_host = if owner.is_null() { h } else { owner };
    let mut extra: Vec<(u32, &str)> = vec![];
    if paths.len() == 1 { extra.push((crate::MENU_RENAME, tr!("rust_explorer.rename"))); }
    if can_shortcut_to_desktop(&paths) {
        extra.push((MENU_SHORTCUT_DESKTOP, send_to_desktop_label()));
    }
    if items_sheet {
        extra.push((SHELL_RELEASE_ID, tr!("rust_explorer.move_back_to_the_desktop")));
    }
    match sh::show(shell_host, &paths, &extra, Some(at), true) {
        Ok(sh::MenuChoice::Custom(SHELL_RELEASE_ID)) => { release_items(h, i, &selected); }
        Ok(sh::MenuChoice::Custom(id)) => {
            if id == crate::MENU_OPEN_WITH && paths.len() == 1 { crate::openwith::open_with(shell_host, &paths[0]); }
            else if id == crate::MENU_SHORTCUT_DESKTOP { crate::shortcuts_on_desktop(shell_host, &paths); }
            else if id == crate::MENU_PROPERTIES { crate::actions::properties_many(shell_host, &paths); }
            else if id == crate::MENU_RENAME && paths.len() == 1 { open_file_edit(h, i, paths[0].clone()); }
        }
        Ok(sh::MenuChoice::Delete) => crate::undo::delete_in_background(shell_host, &paths),
        Ok(sh::MenuChoice::Rename) if paths.len() == 1 => open_file_edit(h, i, paths[0].clone()),
        Ok(sh::MenuChoice::Paste) if paths.len() == 1 && paths[0].is_dir() => {
            let seq = windows_sys::Win32::System::DataExchange::GetClipboardSequenceNumber();
            if let Some((src, cut)) = sh::clip_get() {
                crate::actions::start_transfer(shell_host, src, paths[0].clone(), cut, seq, crate::actions::AfterTransfer::Fence(h as isize), None);
            }
        }
        Ok(sh::MenuChoice::Shell { mutates: true }) => crate::undo::record_unsupported(),
        Ok(sh::MenuChoice::EmptyBin) => crate::recycle::empty_from_menu(shell_host),
        _ => {}
    }
    }
}

pub(crate) unsafe fn bg_menu(h: HWND, i: usize, at: POINT) {
    unsafe {
    clear_selections(); // any click on the fence's chrome/background cancels item highlights
    let m = CreatePopupMenu();
    const PASTE: usize = 46;
    if sh::has_files() { menu::item(m, PASTE, "\u{E77F}", tr!("rust_explorer.paste_2"), false); }
    let (sheets, is_mirror) = FENCES.lock().map(|f| f.get(i).map(|f| (f.sheets.len(), f.sheets.get(f.active).is_some_and(|s| s.dir().is_some()))).unwrap_or((0, false))).unwrap_or((0, false));
    menu::item(m, M_SHEET, "\u{E710}", tr!("rust_explorer.new_sheet"), false);
    menu::item(m, M_RENAME, "\u{E8AC}", tr!("rust_explorer.rename_this_sheet"), false);
    // The last sheet cannot be deleted on its own: with one sheet the only way out is dissolving the whole fence.
    if sheets > 1 { menu::item(m, M_DELSHEET, "\u{E74D}", tr!("rust_explorer.delete_this_sheet"), false); }
    menu::sep(m);
    menu::item(m, M_MAP, "\u{E8B7}", tr!("rust_explorer.mirror_a_folder"), false);
    // Only a mapped folder can be restored. On an ordinary storage sheet this command would wipe its membership.
    if is_mirror { menu::item(m, M_UNMAP, "\u{E892}", tr!("rust_explorer.back_to_an_items_sheet"), false); }
    menu::sep(m);
    menu::item(m, M_ICONS, "\u{E8A9}", tr!("rust_explorer.icons"), FENCES.lock().map(|f| f.get(i).is_some_and(|f| f.sheets.get(f.active).is_some_and(|s| s.view == View::Icons))).unwrap_or(false));
    menu::item(m, M_LIST, "\u{EA37}", tr!("rust_explorer.list"), FENCES.lock().map(|f| f.get(i).is_some_and(|f| f.sheets.get(f.active).is_some_and(|s| s.view == View::List))).unwrap_or(false));
    // the icon size: the desktop's own presets, so a fence matches the desktop's icons step for step
    let sizes = CreatePopupMenu();
    let cur_scale = FENCES.lock().ok().and_then(|f| f.get(i).and_then(|f| f.sheets.get(f.active)).map(|s| s.scale)).unwrap_or(100);
    for (id, preset) in SIZES {
        let label = match preset {
            75 => tr!("rust_explorer.small_icons"),
            85 => tr!("rust_explorer.compact"),
            125 => tr!("rust_explorer.large_icons"),
            _ => tr!("rust_explorer.medium_icons"),
        };
        menu::item(sizes, id, "\u{E740}", label, preset == cur_scale);
    }
    menu::submenu(m, "\u{E740}", tr!("rust_explorer.icon_size"), sizes);
    let order = FENCES.lock().ok().and_then(|v| v.get(i).and_then(|f| f.sheets.get(f.active)).and_then(|s| s.sort));
    let column = order.map(|(col, _)| col);
    let sort = CreatePopupMenu();
    menu::item(sort, M_SORT_NAME, "\u{E8D2}", tr!("rust_explorer.sort_icons_by_name_2"), column == Some(0));
    menu::item(sort, M_SORT_DATE, "\u{E787}", tr!("rust_explorer.sort_icons_by_date_2"), column == Some(1));
    menu::item(sort, M_SORT_SIZE, "\u{E9D9}", tr!("rust_explorer.sort_icons_by_size_2"), column == Some(3));
    menu::item(sort, M_SORT_TYPE, "\u{E8A5}", tr!("rust_explorer.sort_icons_by_type"), column == Some(2));
    menu::sep(sort);
    menu::item(sort, M_ASC, "\u{E74A}", tr!("rust_explorer.ascending"), order.is_some_and(|o| o.1));
    menu::item(sort, M_DESC, "\u{E74B}", tr!("rust_explorer.descending"), order.is_some_and(|o| !o.1));
    menu::item(sort, M_MANUAL, "\u{E8AB}", tr!("rust_explorer.manual_order"), order.is_none());
    menu::submenu(m, "\u{E8CB}", tr!("rust_explorer.sort_by_2"), sort);
    // the background opacity: one global choice for every fence, in its own file; by default it follows the bar
    let opacity = CreatePopupMenu();
    let cur_opacity = fence_opacity_setting();
    for (mid, setting) in FENCE_OPACITY_MENU {
        let label = match setting {
            None => tr!("rust_explorer.follow_taskbar").to_string(),
            Some(p) => format!("{p} %"),
        };
        menu::item(opacity, mid, "", &label, cur_opacity == setting);
    }
    menu::submenu(m, "", tr!("rust_explorer.background_opacity"), opacity);
    menu::sep(m);
    let dissolve = tr!("rust_explorer.dissolve_fence");
    menu::item(m, M_DELETE, "\u{E74D}", dissolve, false);
    let id = menu::track_at(h, m, Some(at)) as usize;
    if id == PASTE { transfer::paste_into(h, i); return; }
    // the background opacity is one global choice for every fence (its own file, see fence_opacity): a saved
    // choice repaints them all at once, and a failed save leaves the old choice in force, noted in the trace
    if let Some((_, setting)) = FENCE_OPACITY_MENU.iter().find(|(mid, _)| *mid == id) {
        let setting = *setting;
        match set_fence_opacity(setting) {
            // refresh_look takes the desktop window (its load-retry branch shows fences owned by it); the fence's owner is the desktop
            Ok(()) => { let owner = GetWindow(h, GW_OWNER); refresh_look(if owner.is_null() { h } else { owner }); }
            Err(e) => trace(&format!("fence background opacity save failed: {e}")),
        }
        return;
    }
    let mut changed = false;
    let mut want_delete = false;
    let mut want_map = false;
    let mut want_rename = false;
    // the lock never spans a dialog: the modal folder box pumps messages, and paint would re-enter the lock
    if let Ok(mut f) = FENCES.lock()
        && let Some(f) = f.get_mut(i) {
            match id {
                M_SHEET if f.sheets.len() < MAX_SHEETS => { let n = f.sheets.len() + 1; f.sheets.push(Sheet::new(&default_sheet_title(n))); f.active = f.sheets.len() - 1; f.sel.borrow_mut().clear(); changed = true; }
                M_DELSHEET if f.sheets.len() > 1 => { f.sheets.remove(f.active); f.active = f.active.saturating_sub(1); f.sel.borrow_mut().clear(); changed = true; }
                M_MAP => want_map = true,
                M_UNMAP => {
                    let position = f.active + 1;
                    if let Some(s) = f.sheets.get_mut(f.active)
                        && s.folder.take().is_some() {
                            s.watch = None;
                            s.items.clear();
                            s.title = default_sheet_title(position); // freshly initialized blank storage sheet name
                            f.sel.borrow_mut().clear();
                            changed = true;
                        }
                }
                M_ICONS | M_LIST => { if let Some(s) = f.sheets.get_mut(f.active) { s.view = if id == M_ICONS { View::Icons } else { View::List }; changed = true; } }
                M_SORT_NAME..=M_MANUAL => {
                    if let Some(s) = f.sheets.get_mut(f.active) {
                        let (old, asc) = s.sort.unwrap_or((0, true));
                        let col = match id { M_SORT_NAME => 0, M_SORT_DATE => 1, M_SORT_TYPE => 2, M_SORT_SIZE => 3, _ => old };
                        let asc = match id { M_ASC => true, M_DESC => false, _ => asc };
                        s.sort = (id != M_MANUAL).then_some((col, asc));
                        if s.sort.is_some() && sort_sheet_items(s, col) { f.sel.borrow_mut().clear(); }
                        s.first_row = 0;
                        changed = true;
                    }
                }
                id if SIZES.iter().any(|(sid, _)| *sid == id) => { if let Some((_, preset)) = SIZES.iter().find(|(sid, _)| *sid == id) && let Some(s) = f.sheets.get_mut(f.active) { s.scale = *preset; changed = true; } }
                M_DELETE => want_delete = true,
                M_RENAME => want_rename = true,
                _ => {}
            }
        }
    if want_map
        && let Some(folder) = winrust_picker::choose_folder(GetParent(h), None, None) {
            let names = folder_names(&folder).unwrap_or_default();
            let title = folder_sheet_title(&folder);
            trace(&format!("fence{i} map folder {folder:?}: {} entries, title={title:?}", names.len()));
            if let Ok(mut f) = FENCES.lock()
                && let Some(f) = f.get_mut(i)
                    && let Some(s) = f.sheets.get_mut(f.active) {
                        s.folder = Some(folder);
                        s.watch = None;
                        s.items = names;
                        if let Some(title) = title { s.title = title; }
                        f.sel.borrow_mut().clear();
                        changed = true;
                    }
        }
    if want_rename {
        // the rename box opens after the menu is gone: the menu's own teardown must not race it
        let _ = PostMessageW(h, WM_RENAME_TAB, i, 0);
        return;
    }
    if want_delete { delete(h, i); save(); return; } // delete() re-indexes the rest and tells the desktop
    if changed { fit_min_width(h, i); save(); InvalidateRect(h, ptr::null(), 0); reload_desktop(h); }
    // track_at destroyed the menu already
    }
}
