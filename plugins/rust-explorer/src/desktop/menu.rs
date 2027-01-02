//! Desktop background right-click menu.
use crate::*;
use super::{desktop_label_size, desktop_scale, icons_hidden, set_desktop_label_size, set_desktop_scale, set_icons_hidden, toggle_bin_hidden, desktop_menu_theme, DESKTOP_SIZES, LABEL_SIZES};
use super::shell_bg::{new_fence_label, try_shell_bg};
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
    let mut layouts_menu = layouts::Menu::default();
    let mut apps = super::app_menu::Menu::default();
    let mut custom_terms = Vec::new();
    // One row per family: two kinds of "new", five ways to open a terminal here, six switches of how the desktop looks.
    // A column of nineteen equal rows is read from the top every time; each family is a submenu now.
    let disk = env::var_os("ProgramFiles").map(|p| PathBuf::from(p).join(r"winrust-disk\wiztree.exe")).filter(|p| p.is_file());
    let paste_lbl = tr!("rust_explorer.paste");
    let new = CreatePopupMenu();
    let choices = newfile::populate(new);
    menu::submenu(m, "\u{E710}", new_label(), new);
    // Nothing usable on the clipboard: omit the paste rows instead of leaving dead grey entries at the top.
    if sh::can_paste() { menu::item(m, 3, "\u{E77F}", paste_lbl, false); }
    // Explorer's "Paste shortcut": a .lnk to each copied file or folder, right under Paste
    if sh::can_paste_link() && !in_zip() { menu::item(m, 48, "\u{E71B}", paste_shortcut_label(), false); }
    super::undo::menu::append(m);
    if console_dir(&cur_dir()) {
        let term = CreatePopupMenu();
        menu::item(term, 17, "\u{E756}", tr!("rust_explorer.open_cmd_here"), false);
        menu::item(term, 33, "\u{E7EF}", cmd_admin_label(), false);
        menu::item(term, 34, "\u{E7EF}", ps_admin_label(), false);
        if wt().is_some() { menu::item(term, 18, "\u{E756}", term_label(), false); }
        if code().is_some() { menu::item(term, 19, "\u{E943}", code_label(), false); }
        custom_terms = terminals::append_bg_items(term);
        menu::submenu(m, "\u{E756}", tr!("rust_explorer.terminal"), term);
    }
    let goto_entries = goto::append_submenu(m, &[], Some(&dir));
    if lan_qr::enabled() && console_dir(&dir) { menu::item(m, 74, "\u{ED14}", lan_qr::label(), false); }
    menu::sep(m);
    if !desk() {
        let sort = CreatePopupMenu();
        let (col, asc) = (SORT_COL.load(Relaxed), SORT_ASC.load(Relaxed));
        let cols = [
            (0usize, "\u{E8D2}", tr!("rust_explorer.name")),
            (listing::PATH_COL, "\u{E8B7}", tr!("rust_explorer.path")),
            (1, "\u{E787}", tr!("rust_explorer.date_modified")),
            (2, "\u{E7C3}", tr!("rust_explorer.type")),
            (3, "\u{E9D9}", tr!("rust_explorer.size")),
            (4, "\u{E753}", crate::availability::label()),
            (sort_extra::CREATED_COL, "\u{E787}", sort_extra::created_label()),
            (sort_extra::DURATION_COL, "\u{E823}", sort_extra::duration_label()),
        ];
        let shown = cols.into_iter().filter(|&(c, ..)| c != listing::PATH_COL || ui::search_paths());
        for (c, glyph, lbl) in shown { menu::item(sort, 20 + c, glyph, lbl, col == c); }
        menu::sep(sort);
        menu::item(sort, 30, "\u{E74A}", tr!("rust_explorer.ascending"), asc);
        menu::item(sort, 31, "\u{E74B}", tr!("rust_explorer.descending"), !asc);
        menu::sep(sort);
        menu::item(sort, 14, "\u{E8B7}", tr!("rust_explorer.folders_first"), !mixed_marker().exists());
        if !ui::searching() && !this_pc(&cur_dir()) {
            menu::item(sort, 65, "\u{E8B3}", tr!("rust_explorer.use_this_order_in_all_folders"), false);
        }
        let views = CreatePopupMenu();
        viewmode::append(views);
        menu::submenu(m, "\u{E890}", viewmode::title(), views);
        menu::submenu(m, "\u{E8CB}", tr!("rust_explorer.sort_by"), sort);
        selmenu::append(m);
        menu::item(m, 4, "\u{E72C}", tr!("rust_explorer.refresh"), false);
        menu::sep(m);

        let options = CreatePopupMenu();
        menu::item(options, 15, "\u{E91B}", tr!("rust_explorer.preview_on_hover"), !preview::is_off());
        // the same switch as Ctrl+H, here because nobody finds the shortcut (#264)
        menu::item(options, 16, "\u{E7B3}", tr!("rust_explorer.hidden_items"), SHOW_HIDDEN.load(Relaxed));
        if SHOW_HIDDEN.load(Relaxed) {
            menu::item(options, 66, "\u{E72E}", tr!("rust_explorer.protected_operating_system_files"), SHOW_SYSTEM.load(Relaxed));
        }
        menu::item(options, 13, "\u{E81C}", tr!("rust_explorer.group_by_date"), group_by(&cur_dir()) == Some(Group::Date));
        menu::item(options, 58, "\u{E7C3}", tr!("rust_explorer.group_by_type"), group_by(&cur_dir()) == Some(Group::Type));
        menu::item(options, 32, "\u{E737}", tr!("rust_explorer.all_folders_in_one_window"), single_marker().exists());
        menu::item(options, 75, "\u{ED14}", lan_qr::toggle_label(), lan_qr::enabled());
        start_dir::append(options, &cur_dir());
        smart::add_menu(options);
        if !smart::enabled() {
            menu::item(options, 47, "\u{E9D9}", tr!("rust_explorer.auto_calculate_folder_sizes"), auto_sizes_marker().exists());
        }
        menu::item(options, 49, "\u{E8B7}", tr!("rust_explorer.open_zip_files_with_the_default_app"), zip_default_app());
        menu::item(options, 63, "\u{E74D}", ask_delete::label(), ask_delete::on());
        menu::item(options, 70, "\u{E74D}", ask_delete::permanent_default_label(), ask_delete::permanent_default_yes());
        menu::item(options, 57, "\u{E712}", full_menu_label(), full_menu_marker().exists());

        let tools = CreatePopupMenu();
        let calc_sizes = can_calc_folder_sizes(&cur_dir()) && ST.with_borrow(|st| st.rows.iter().chain(st.hidden.iter().flatten()).any(|r| r.dir && !r.hdr));
        if calc_sizes {
            menu::item(tools, 46, "\u{E9D9}", calc_all_sizes_label(), false);
        }
        if disk.is_some() { menu::item(tools, 6, "\u{EDA2}", tr!("rust_explorer.disk_usage_winrust_disk"), false); }
        if calc_sizes || disk.is_some() {
            menu::submenu(m, "\u{E712}", tr!("rust_explorer.more_actions"), tools);
        } else {
            DestroyMenu(tools);
        }
        menu::submenu(m, "\u{E713}", tr!("rust_explorer.folder_options"), options);
        if has_property_sheet(&dir) || real_dir { menu::sep(m); }
        if has_property_sheet(&dir) {
            menu::item(m, 5, "\u{E946}", tr!("rust_explorer.properties"), false);
        }
        if real_dir { menu::item(m, MENU_MORE as usize, "\u{E712}", more_label(), false); }
    } else {
        let sort = CreatePopupMenu();
        menu::item(sort, 8, "\u{E8D2}", tr!("rust_explorer.sort_icons_by_name"), false);
        menu::item(sort, 9, "\u{E787}", tr!("rust_explorer.sort_icons_by_date"), false);
        menu::item(sort, 12, "\u{E7C3}", tr!("rust_explorer.sort_icons_by_type"), false);
        menu::item(sort, 10, "\u{E9D9}", tr!("rust_explorer.sort_icons_by_size"), false);
        menu::submenu(m, "\u{E8CB}", tr!("rust_explorer.sort_by"), sort);

        let view = CreatePopupMenu();
        let sizes = CreatePopupMenu();
        // Explorer's three names, plus the step between that only we have
        for (id, size, name) in [(43usize, 125, Some(viewmode::large_label())), (42, 100, Some(viewmode::medium_label())), (41, 85, None), (40, 75, Some(viewmode::small_label()))] {
            menu::item(sizes, id, "\u{E8A9}", &name.map_or_else(|| format!("{size}%"), |n| format!("{n} ({size}%)")), desktop_scale() == size);
        }
        menu::submenu(view, "\u{E8A9}", tr!("rust_explorer.desktop_icon_size"), sizes);
        let labels = CreatePopupMenu();
        for (id, size, name) in [
            (62usize, 125, tr!("rust_explorer.large")),
            (61, 100, tr!("rust_explorer.normal")),
            (60, 85, tr!("rust_explorer.small")),
        ] {
            menu::item(labels, id, "\u{E8D2}", name, desktop_label_size() == size);
        }
        menu::submenu(view, "\u{E8D2}", tr!("rust_explorer.icon_label_size"), labels);
        menu::item(view, 67, "\u{E8D2}", super::shadow::label(), super::shadow::desktop_label_shadows());
        menu::item(view, 11, "\u{E80A}", tr!("rust_explorer.arrange_icons"), false);
        menu::item(view, 69, "\u{E8CB}", tr!("rust_explorer.dynamic_auto_sort"), desk::autosort::enabled());
        let lbl = if icons_hidden() { tr!("rust_explorer.show_desktop_icons") } else { tr!("rust_explorer.hide_desktop_icons") };
        menu::item(view, 7, "\u{E7B3}", lbl, false);
        menu::item(view, viewmode::ICONS_ONLY, "\u{E8A5}", icons_only::label(), icons_only::on());
        menu::item(view, viewmode::SHORTCUT_ARROWS, "\u{E8A7}", desk_arrow::label(), desk_arrow::shown());
        menu::submenu(m, "\u{E890}", tr!("rust_explorer.view"), view);

        layouts_menu.append(m, layouts::Store::local());
        apps.append(m);
        menu::sep(m);
        menu::item(m, 4, "\u{E72C}", tr!("rust_explorer.refresh"), false);

        let more = CreatePopupMenu();
        menu::item(more, 56, "\u{E710}", new_fence_label(), false);
        if disk.is_some() { menu::item(more, 6, "\u{EDA2}", tr!("rust_explorer.disk_usage_winrust_disk"), false); }
        menu::item(more, 35, "\u{E7F4}", tr!("rust_explorer.display_settings"), false);
        menu::item(more, 36, "\u{E771}", tr!("rust_explorer.personalize"), false);
        menu::submenu(m, "\u{E712}", tr!("rust_explorer.more_actions"), more);

        let options = CreatePopupMenu();
        menu::item(options, 45, "\u{E74D}", tr!("rust_explorer.show_recycle_bin"), bin_shown());
        menu::item(options, 68, "\u{E7F4}", tr!("rust_explorer.show_system_icons"), system_icons_shown());
        menu::item(options, 63, "\u{E74D}", ask_delete::label(), ask_delete::on());
        menu::item(options, 70, "\u{E74D}", ask_delete::permanent_default_label(), ask_delete::permanent_default_yes());
        menu::item(options, 44, "\u{E790}", tr!("rust_explorer.use_winrust_theme_for_icon_menus"), desktop_menu_theme().exists());
        let program = folder_program();
        menu::item(options, 64, "\u{E8B7}", &folder_program_label(program.as_deref()), program.is_some());
        menu::item(options, 57, "\u{E712}", full_menu_label(), full_menu_marker().exists());
        menu::submenu(m, "\u{E713}", tr!("rust_explorer.desktop_options"), options);

        menu::sep(m);
        menu::item(m, 5, "\u{E946}", tr!("rust_explorer.properties"), false);
        menu::sep(m);
        menu::item(m, MENU_MORE as usize, "\u{E712}", more_label(), false);
    }
    let id = match (at, desk(), ui::chrome_bar_rect(), ui::more_menu_anchor()) { (None, false, Some(ex), Some(pt)) => menu::track_below(h, m, ex, pt), (None, false, _, anchor) => menu::track_at(h, m, anchor), _ => menu::track_at(h, m, at) };
    if apps.run(h, id) || choices.run_at(h, id, at) { return; }
    if id > 0 && goto::is_goto_id(id as u32) { goto::execute(h, id as u32, &goto_entries, &[]); return; }
    let dir = cur_dir();
    match id {
        id if id == MENU_MORE as i32 && (desk() || real_dir) => { try_shell_bg(h, &dir, desk(), menu_at, shift_down); return; }
        id if desk() && is_desktop_layout_cmd(id) => return layouts_menu.run(h, id),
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
        id if id > 0 && terminals::handle_id(h, id as u32, &custom_terms, &dir) => return,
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
            if let Some(exe) = disk { let _ = std::process::Command::new(exe).arg(drive).spawn(); }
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
        for id in [MENU_MORE, MENU_BG_FULL, MENU_NEW_FENCE] {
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
