//! Desktop background right-click menu.
use crate::*;
use crate::context_menus::custom;
use winrust_common::contextmenu::Menu;
use super::{icons_hidden, set_desktop_label_size, set_desktop_scale, set_icons_hidden, toggle_bin_hidden, desktop_menu_theme, DESKTOP_SIZES, LABEL_SIZES};
use super::shell_bg::try_shell_bg;
#[cfg(test)]
use super::shell_bg::should_reload_after_shell;

/// "Show the full Windows menu on right-click" replaces WinRust's background menu with Windows'
/// on the desktop (#2584) and on right-clicked real folders (#2882); the 3-lines toolbar button
/// (`!from_right_click`) always opens WinRust's own folder settings menu.
fn use_shell_bg(desktop: bool, full_menu: bool, from_right_click: bool, real_dir: bool) -> bool {
    if desktop { full_menu } else { full_menu && from_right_click && real_dir }
}

/// True when `dir` is a real filesystem directory (not This PC, search results, Recycle Bin, ZIP archive, or MTP device).
fn is_real_folder_bg(dir: &Path, searching: bool) -> bool {
    !searching && !no_folder(dir) && !is_bin(dir) && zipx::split_zip(dir).is_none()
        && !sh::is_portable(&dir.to_path_buf()) && dir.is_absolute() && dir.is_dir()
}

fn is_desktop_layout_cmd(id: i32) -> bool {
    matches!(id, 90 | 91 | 1000..=2000)
}

/// Right click on empty space: the folder's own menu.
#[allow(unsafe_op_in_unsafe_fn)]
pub(crate) unsafe fn bg_menu(h: HWND, at: Option<POINT>) {
    let shift_down = GetKeyState(0x10) < 0; // VK_SHIFT
    let dir = cur_dir();
    if this_pc(&dir) {
        let menu = CreatePopupMenu();
        menu::item(menu, 1, "\u{E72C}", tr!("rust_explorer.refresh"), false);
        let views = CreatePopupMenu();
        viewmode::append(views);
        menu::submenu(menu, "\u{E890}", viewmode::title(), views);
        start_dir::append(menu, &dir);
        match menu::track(h, menu) as usize {
            0 => {}
            1 => { ui::nav_refresh(); reload_kept(h); }
            id if (ownstyle::FIRST..=ownstyle::LAST).contains(&id) => ownstyle::pick(h, id),
            id if (start_dir::FIRST..=start_dir::LAST).contains(&id) => start_dir::pick(h, id, &dir),
            id => viewmode::pick(h, id),
        }
        return;
    }
    let real_dir = is_real_folder_bg(&dir, ui::searching());
    let from_right_click = at.is_some();
    if use_shell_bg(desk(), full_menu_marker().exists(), from_right_click, real_dir) && try_shell_bg(h, &dir, desk(), at, shift_down) {
        return;
    }
    let menu_at = at.or_else(|| { let mut pt = POINT::default(); GetCursorPos(&mut pt); Some(pt) });
    let m = CreatePopupMenu();
    let mut items = super::empty_space::Items::new(&dir, desk(), real_dir);
    items.build(m, &if desk() { Menu::Desktop } else { Menu::Folder }.load());
    let id = menu::track_at(h, m, at);
    if items.apps.run(h, id) || items.new.take().is_some_and(|new| new.run_at(h, id, at)) { return; }
    if id > 0 && goto::is_goto_id(id as u32) { goto::execute(h, id as u32, &items.places, &[]); return; }
    if id > 0 && custom::is_custom_id(id as u32) { return custom::execute_here(h, id as u32, &items.programs, &dir); }
    let dir = cur_dir();
    match id {
        id if id == MENU_MORE as i32 && (desk() || real_dir) => { try_shell_bg(h, &dir, desk(), menu_at, shift_down); return; }
        id if desk() && is_desktop_layout_cmd(id) => return items.layouts.run(h, id),
        74 | 75 => return if id == 74 { lan_qr::launch(h, Vec::new(), dir) } else { flip_marker(&lan_qr::enabled_marker()) },
        69 if desk() => {
            if desk::autosort::enabled() { desk::autosort::disable(); return; }
            let list = ST.with_borrow(|st| st.list);
            let before = desk::snapshot(list).0;
            if !layouts::before_arrange(h) { return; }
            let rule = desk::autosort::enable();
            SORT_COL.store(rule.col, Relaxed);
            SORT_ASC.store(rule.asc, Relaxed);
            reload(h);
            let after = desk::snapshot(list).0;
            super::undo::record_layout(before, after);
            return;
        }
        7 => return set_icons_hidden(!icons_hidden()), // the list is still filled: no reload (#267)
        601..=607 if !desk() => return smart::command(h, id as usize),
        46 => { calc_dir_folder_sizes(h, false, None); return; }
        47 => {
            flip_marker(&auto_sizes_marker());
            if auto_sizes_marker().exists() {
                maybe_auto_calc_folder_sizes(h, &dir);
            } else {
                cancel_dir_sizes();
            }
            return;
        }
        45 => toggle_bin_hidden(), // the reload below adds or removes the Recycle Bin row (#1073)
        68 => toggle_sysicons(), // the reload below adds or removes the system rows
56 => { fences::create(h, Some(at)); return; } // a new fence next to the pointer
        _ if (viewmode::FIRST..=date_format::LAST).contains(&(id as usize)) => return viewmode::pick(h, id as usize),
        _ if (selmenu::ALL..=selmenu::INVERT).contains(&(id as usize)) && !desk() => return selmenu::pick(id as usize),
        _ if (ownstyle::FIRST..=ownstyle::LAST).contains(&(id as usize)) => return ownstyle::pick(h, id as usize),
        _ if (start_dir::FIRST..=start_dir::LAST).contains(&(id as usize)) => return start_dir::pick(h, id as usize, &dir),
        44 => return flip_marker(&desktop_menu_theme()),
        49 => return flip_marker(&zip_default_marker()),
        63 => return ask_delete::flip(),
        70 => return ask_delete::flip_permanent_default(),
        57 => return flip_marker(&full_menu_marker()),
        64 => return switch_folder_program(h),
        16 => toggle_show_hidden(), // the reload below lists them
        66 => toggle_show_system(),
        17 => open_cmd(&dir),
        33 | 34 => return open_admin(h, &dir, id == 34),
        35 => return winrust_common::settings::open("ms-settings:display"),
        36 => return winrust_common::settings::open("ms-settings:personalization"),
        20..=27 | 30 | 31 if !desk() && ui::searching() => { // the hits in place: a reload would close the search
            let (col, asc) = if id < 30 { (id as usize - 20, SORT_ASC.load(Relaxed)) } else { (SORT_COL.load(Relaxed), id == 30) };
            return sort_column(h, ST.with_borrow(|st| st.list), col, asc);
        }
        20..=26 => { SORT_COL.store(id as usize - 20, Relaxed); folders::remember_sort(h, &dir); } // the reload below sorts again
        30 | 31 => { SORT_ASC.store(id == 30, Relaxed); folders::remember_sort(h, &dir); }
        65 => folders::sort_everywhere(h),
        13 => flip_group(&dir, Group::Date),
        58 => flip_group(&dir, Group::Type),
        14 => flip_marker(&mixed_marker()),
        15 => { flip_marker(&preview::off_marker()); preview::reset_off_cache(); }
        18 => open_term(h, &dir),
        19 => open_code(h, std::slice::from_ref(&dir)),
        id if id > 0 && terminals::handle_id(h, id as u32, &items.terminals, &dir) => return,
        32 => flip_marker(&single_marker()),
        40..=43 => set_desktop_scale(DESKTOP_SIZES[id as usize - 40]), // keep saved icon positions, mapped to the new grid
        60..=62 if desk() => set_desktop_label_size(LABEL_SIZES[id as usize - 60]),
        67 if desk() => return super::shadow::toggle(h, ST.with_borrow(|st| st.list)),
        8..=12 => { // the saved cells are dropped: reload lays every icon out again, down the columns in sort order
            let list = ST.with_borrow(|st| st.list);
            let before = desk::snapshot(list).0;
            if !layouts::before_arrange(h) { return; }
            if let Some(col) = listing::desk_sort_col(id) { SORT_COL.store(col, Relaxed); SORT_ASC.store(true, Relaxed); }
            desk::autosort::note_sort(listing::desk_sort_col(id), true);
            reload(h);
            let after = desk::snapshot(list).0;
            super::undo::record_layout(before, after);
            return;
        }
        6 => { // wiztree takes the drive letter and asks for admin rights itself
            let drive: String = dir.to_string_lossy().chars().take(2).collect();
            if let Some(exe) = items.disk { let _ = std::process::Command::new(exe).arg(drive).spawn(); }
        }
        3 => return paste_here(h, &dir),
        48 => {
            let made = paste_shortcuts(h, &dir);
            reload(h);
            if !desk() && !made.is_empty() { select_paths(&made); }
            return;
        }
        28 => return undo_last(h),
        29 => return redo_last(h),
        5 => properties(&dir),
        _ => {}
    }
    if id != 0 { reload_kept(h); }
    if id == 23 && !desk() { calc_dir_folder_sizes(h, true, None); }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn full_windows_menu_applies_to_desktop_and_right_clicked_real_folders() {
        // Desktop background (#2584): follows full_menu regardless of click source or real_dir.
        assert!(use_shell_bg(true, true, true, true));
        assert!(use_shell_bg(true, true, false, false));
        assert!(!use_shell_bg(true, false, true, true));
        assert!(!use_shell_bg(true, false, false, false));
        // Folder background (#2882): requires full_menu, right-click (not 3-lines toolbar button), and a real directory.
        assert!(use_shell_bg(false, true, true, true));
        assert!(!use_shell_bg(false, false, true, true));
        assert!(!use_shell_bg(false, true, false, true)); // 3-lines button keeps WinRust's own folder settings menu
        assert!(!use_shell_bg(false, true, true, false)); // virtual / zip / This PC / search view stays on WinRust's menu
        assert!(!use_shell_bg(false, false, false, false));
    }

    #[test]
    fn real_folder_bg_excludes_virtual_zip_and_search_views() {
        let dir = std::env::temp_dir().join(format!("rx-real-folder-bg-{}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        let zip_inner = dir.join("archive.zip").join("sub");
        fs::write(dir.join("archive.zip"), b"PK").unwrap();

        assert!(is_real_folder_bg(&dir, false));
        assert!(!is_real_folder_bg(&dir, true)); // search results view
        assert!(!is_real_folder_bg(Path::new(THIS_PC), false));
        assert!(!is_real_folder_bg(Path::new(BIN), false));
        assert!(!is_real_folder_bg(&zip_inner, false));
        assert!(!is_real_folder_bg(&PathBuf::from(sh::PORTABLE).join("Phone"), false));
        assert!(!is_real_folder_bg(&dir.join("missing"), false));

        let _ = fs::remove_dir_all(&dir);
    }

    #[test]
    fn bg_menu_ids_are_disjoint_from_submenu_commands() {
        let bg_ids: &[usize] = &[
            1, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15, 16, 17, 18, 19,
            20, 21, 22, 23, 28, 29, 30, 31, 32, 33, 34, 35, 36, 40, 41, 42, 43, 44,
            45, 46, 47, 48, 49, 56, 57, 58, 60, 61, 62, 63, 64, 65, 66, 67, 68, 69, 70, 74, 75, 90, 91, MENU_MORE as usize,
        ];
        let ranges = [
            ("folder selection", selmenu::ALL..=selmenu::INVERT),
            ("viewmode", viewmode::FIRST..=date_format::LAST),
            ("ownstyle", ownstyle::FIRST..=ownstyle::LAST),
            ("desktop apps", super::super::app_menu::IDS),
            ("smart folders", 601..=607),
            ("start folder", start_dir::FIRST..=start_dir::LAST),
        ];
        let mut used = std::collections::BTreeMap::new();
        for &id in bg_ids {
            assert!(used.insert(id, "bg_menu").is_none(), "duplicate bg_menu id {id}");
        }
        for (name, range) in ranges {
            // Zero cancels the menu. Desktop layouts handle IDs from 1000 up.
            assert!(!range.is_empty() && *range.start() > 0 && *range.end() < 1000, "{name}: {range:?}");
            for id in range {
                if let Some(other) = used.insert(id, name) {
                    panic!("{other} id {id} collides with {name}");
                }
            }
        }
        assert!((viewmode::FIRST..=date_format::LAST).contains(&viewmode::ICONS_ONLY));
        assert!((viewmode::FIRST..=date_format::LAST).contains(&viewmode::SHORTCUT_ARROWS));
        assert!(!(ownstyle::FIRST..=ownstyle::LAST).contains(&viewmode::SHORTCUT_ARROWS));
        let all_menu_ids = [
            MENU_CMD_ADMIN, MENU_PS_ADMIN, MENU_HIDE_ONEDRIVE, MENU_SHOW_ONEDRIVE,
            MENU_OPEN, MENU_OPEN_WITH, MENU_CUT, MENU_COPY, MENU_COPY_PATH, MENU_DELETE,
            MENU_PROPERTIES, MENU_MORE, MENU_WALLPAPER, MENU_LOCATION, MENU_OPEN_TAB,
            MENU_RUNAS, MENU_EDIT, MENU_SHORTCUT, MENU_SHORTCUT_DESKTOP, MENU_BG_FULL,
            MENU_NEW_FENCE, MENU_START_PIN, MENU_CHECKSUM, MENU_LABEL, MENU_PS_RUN, MENU_LAN_QR, MENU_COLOR,
            MENU_DESK_ICON_LARGE, MENU_DESK_ICON_MED, MENU_DESK_ICON_SMALL, MENU_DESK_ARRANGE,
            MENU_DESK_AUTOSORT, MENU_DESK_TOGGLE_ICONS, MENU_DESK_SORT_NAME, MENU_DESK_SORT_SIZE,
            MENU_DESK_SORT_TYPE, MENU_DESK_SORT_DATE, MENU_DESK_REFRESH, MENU_DESK_PASTE,
        ];
        let unique: std::collections::HashSet<u32> = all_menu_ids.iter().copied().collect();
        assert_eq!(unique.len(), all_menu_ids.len(), "MENU_* constants must be distinct");
        assert!(!is_desktop_layout_cmd(MENU_MORE as i32), "MENU_MORE must not be captured by desktop layout arm");
        for id in [MENU_MORE, MENU_BG_FULL, MENU_NEW_FENCE, custom::MENU_CUSTOM_CTX_BASE, custom::MENU_CUSTOM_CTX_MAX] {
            assert!(id > 0x7FFF, "shell extra/more menu id {id:#x} must be outside QueryContextMenu 1..=0x7FFF");
            assert!(!(viewmode::FIRST..=date_format::LAST).contains(&(id as usize)));
            assert!(!(ownstyle::FIRST..=ownstyle::LAST).contains(&(id as usize)));
        }
    }

    #[test]
    fn desktop_shell_command_reloads_when_mutating() {
        assert!(should_reload_after_shell(true, true));
        assert!(!should_reload_after_shell(true, false));
        assert!(should_reload_after_shell(false, true));
        assert!(should_reload_after_shell(false, false));
    }
}
