//! What is in the menu of empty space, in the order chosen in WinRust Settings (`winrust_common::contextmenu::Menu`).

use crate::*;
use crate::context_menus::custom;
use super::{bin_shown, desktop_label_size, desktop_menu_theme, desktop_scale, icons_hidden, shell_bg::new_fence_label};
use winrust_common::contextmenu::{Config, Entry, Item, MOST_ICONS};

/// The menu while it is open, and what its commands need afterwards.
pub(super) struct Items<'a> {
    dir: &'a Path,
    desk: bool,
    real_dir: bool,
    pub(super) disk: Option<PathBuf>,
    pub(super) new: Option<newfile::Choices>,
    pub(super) layouts: layouts::Menu,
    pub(super) apps: super::app_menu::Menu,
    pub(super) terminals: Vec<terminals::Entry>,
    pub(super) places: Vec<goto::GotoEntry>,
    pub(super) programs: Vec<custom::CustomChoice>,
    lan_qr_added: bool,
}

/// The command, the icon and the name of what is one item, never a submenu (`Item::can_be_icon`).
fn command(item: Item) -> Option<(u32, &'static str, &'static str)> {
    Some(match item {
        Item::Paste => (3, "\u{E77F}", tr!("rust_explorer.paste")),
        // Explorer's "Paste shortcut": a .lnk to each copied file or folder
        Item::PasteShortcut => (48, "\u{E71B}", paste_shortcut_label()),
        Item::Refresh => (4, "\u{E72C}", tr!("rust_explorer.refresh")),
        Item::DiskUsage => (6, "\u{EDA2}", tr!("rust_explorer.disk_usage_winrust_disk")),
        Item::Properties => (5, "\u{E946}", tr!("rust_explorer.properties")),
        Item::NewGroup => (56, "\u{E710}", new_fence_label()),
        Item::DisplaySettings => (35, "\u{E7F4}", tr!("rust_explorer.display_settings")),
        Item::Personalize => (36, "\u{E771}", tr!("rust_explorer.personalize")),
        Item::FolderSizes => (46, "\u{E9D9}", calc_all_sizes_label()),
        _ => return None,
    })
}

/// Adds something with a divider above it, if there is something to divide. False: nothing came, and no divider either.
#[allow(unsafe_op_in_unsafe_fn)]
unsafe fn divided(m: HMENU, above: bool, add: impl FnOnce()) -> bool {
    let before = GetMenuItemCount(m);
    let sep = above && before > 0;
    if sep { menu::sep(m); }
    add();
    let added = GetMenuItemCount(m) > before + i32::from(sep);
    if sep && !added { DeleteMenu(m, before as u32, MF_BYPOSITION); }
    added
}

impl<'a> Items<'a> {
    pub(super) fn new(dir: &'a Path, desk: bool, real_dir: bool) -> Self {
        let disk = env::var_os("ProgramFiles").map(|p| PathBuf::from(p).join(r"winrust-disk\wiztree.exe")).filter(|p| p.is_file());
        Self {
            dir, desk, real_dir, disk, new: None, layouts: Default::default(), apps: Default::default(), terminals: Vec::new(),
            places: Vec::new(), programs: Vec::new(), lan_qr_added: false,
        }
    }

    /// Nothing usable on the clipboard: no paste rows instead of dead grey ones at the top. Undo and the menus of other
    /// programs add nothing when they have nothing.
    fn has(&self, e: &Entry) -> bool {
        match e {
            Entry::Builtin(Item::Paste) => sh::can_paste(),
            Entry::Builtin(Item::PasteShortcut) => sh::can_paste_link() && !in_zip(),
            Entry::Builtin(Item::TerminalHere) => console_dir(self.dir),
            Entry::Builtin(Item::DiskUsage) => self.disk.is_some(),
            Entry::Builtin(Item::Properties) => self.desk || has_property_sheet(self.dir),
            Entry::Builtin(Item::FolderSizes) => can_calc_folder_sizes(self.dir)
                && ST.with_borrow(|st| st.rows.iter().chain(st.hidden.iter().flatten()).any(|r| r.dir && !r.hdr)),
            Entry::Builtin(_) | Entry::Custom(_) => true,
            Entry::Sep | Entry::Icons | Entry::More => false,
        }
    }

    /// One row per family: two kinds of "new", five ways to open a terminal here, six switches of how the desktop looks.
    #[allow(unsafe_op_in_unsafe_fn)]
    pub(super) unsafe fn build(&mut self, m: HMENU, cfg: &Config) {
        let parts = cfg.parts(|e| self.has(e));
        let button = |e: &Entry| {
            let Entry::Builtin(item) = e else { return None };
            let (id, glyph, label) = command(*item)?;
            Some(menu::Button { id, glyph, label, key: None, off: !self.has(e) })
        };
        let row: Vec<_> = parts.icons.iter().filter_map(button).take(MOST_ICONS).collect();
        let mut above = !row.is_empty();
        if above { menu::buttons(m, row); }
        above = self.list(m, &parts.main, above);
        // it has a switch of its own, so it is there without Goto too
        if divided(m, above, || self.lan_qr(m)) { above = false; }
        let more = CreatePopupMenu();
        self.list(more, &parts.more, false);
        if GetMenuItemCount(more) > 0 {
            divided(m, above, || menu::submenu(m, "\u{E712}", tr!("rust_explorer.more_actions"), more));
        } else {
            DestroyMenu(more);
        }
        if parts.properties { divided(m, true, || self.add(m, &Entry::Builtin(Item::Properties))); }
        if (self.desk || self.real_dir) && (cfg.show_more_options || GetMenuItemCount(m) == 0) {
            divided(m, self.desk || !parts.properties, || menu::item(m, MENU_MORE as usize, "\u{E712}", more_label(), false));
        }
    }

    /// A divider above something that is not there goes to the next one. Returns whether one is still to come.
    #[allow(unsafe_op_in_unsafe_fn)]
    unsafe fn list(&mut self, m: HMENU, entries: &[(&Entry, bool)], mut above: bool) -> bool {
        for (e, sep) in entries {
            above |= sep;
            if divided(m, above, || self.add(m, e)) { above = false; }
        }
        above
    }

    #[allow(unsafe_op_in_unsafe_fn)]
    unsafe fn lan_qr(&mut self, m: HMENU) {
        if self.lan_qr_added || !lan_qr::enabled() || !console_dir(self.dir) { return; }
        menu::item(m, 74, "\u{ED14}", lan_qr::label(), false);
        self.lan_qr_added = true;
    }

    #[allow(unsafe_op_in_unsafe_fn)]
    unsafe fn add(&mut self, m: HMENU, e: &Entry) {
        let item = match e {
            Entry::Builtin(item) => *item,
            Entry::Custom(c) => {
                let id = custom::MENU_CUSTOM_CTX_BASE + self.programs.len() as u32;
                if id > custom::MENU_CUSTOM_CTX_MAX { return; }
                menu::item(m, id as usize, "\u{E737}", &c.label, false);
                self.programs.push(custom::CustomChoice { id, item: c.clone() });
                return;
            }
            _ => return,
        };
        match item {
            Item::New => {
                let new = CreatePopupMenu();
                self.new = Some(newfile::populate(new));
                menu::submenu(m, "\u{E710}", new_label(), new);
            }
            Item::Undo => crate::undo::menu::append(m),
            Item::TerminalHere => self.terminals = terminals_here(m),
            Item::Places => {
                self.places = goto::append_submenu(m, &[], Some(self.dir));
                self.lan_qr(m);
            }
            Item::SortBy => if self.desk { desktop_sort(m) } else { folder_sort(m) },
            Item::View => if self.desk { desktop_view(m) } else {
                let views = CreatePopupMenu();
                viewmode::append(views);
                menu::submenu(m, "\u{E890}", viewmode::title(), views);
            },
            Item::IconLayout => self.layouts.append(m, layouts::Store::local()),
            Item::AppGroups => self.apps.append(m),
            Item::Select => selmenu::append(m),
            Item::FolderOptions => folder_options(m),
            Item::DesktopOptions => desktop_options(m),
            item => if let Some((id, glyph, label)) = command(item) { menu::item(m, id as usize, glyph, label, false) },
        }
    }
}

/// The ways to open a terminal in this folder; returns the ones added by hand.
#[allow(unsafe_op_in_unsafe_fn)]
unsafe fn terminals_here(m: HMENU) -> Vec<terminals::Entry> {
    let term = CreatePopupMenu();
    menu::item(term, 17, "\u{E756}", tr!("rust_explorer.open_cmd_here"), false);
    menu::item(term, 33, "\u{E7EF}", cmd_admin_label(), false);
    menu::item(term, 34, "\u{E7EF}", ps_admin_label(), false);
    if wt().is_some() { menu::item(term, 18, "\u{E756}", term_label(), false); }
    if code().is_some() { menu::item(term, 19, "\u{E943}", code_label(), false); }
    let custom = terminals::append_bg_items(term);
    menu::submenu(m, "\u{E756}", tr!("rust_explorer.terminal"), term);
    custom
}

/// The order of the files of this folder.
#[allow(unsafe_op_in_unsafe_fn)]
unsafe fn folder_sort(m: HMENU) {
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
    menu::submenu(m, "\u{E8CB}", tr!("rust_explorer.sort_by"), sort);
}

/// What this folder and the file manager show.
#[allow(unsafe_op_in_unsafe_fn)]
unsafe fn folder_options(m: HMENU) {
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
    menu::submenu(m, "\u{E713}", tr!("rust_explorer.folder_options"), options);
}

/// Sorts the icons of the desktop once.
#[allow(unsafe_op_in_unsafe_fn)]
unsafe fn desktop_sort(m: HMENU) {
    let sort = CreatePopupMenu();
    menu::item(sort, 8, "\u{E8D2}", tr!("rust_explorer.sort_icons_by_name"), false);
    menu::item(sort, 9, "\u{E787}", tr!("rust_explorer.sort_icons_by_date"), false);
    menu::item(sort, 12, "\u{E7C3}", tr!("rust_explorer.sort_icons_by_type"), false);
    menu::item(sort, 10, "\u{E9D9}", tr!("rust_explorer.sort_icons_by_size"), false);
    menu::submenu(m, "\u{E8CB}", tr!("rust_explorer.sort_by"), sort);
}

/// How the desktop looks.
#[allow(unsafe_op_in_unsafe_fn)]
unsafe fn desktop_view(m: HMENU) {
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
}

/// What else the desktop shows, and what its icons do.
#[allow(unsafe_op_in_unsafe_fn)]
unsafe fn desktop_options(m: HMENU) {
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
}

#[cfg(test)]
mod tests {
    use super::*;
    use winrust_common::contextmenu::Menu;

    /// The rows of the menu by their names, "-" for a divider and "+" for the row of icons.
    fn rows(text: &str) -> (Vec<String>, usize) {
        let dir = env::temp_dir();
        let mut items = Items::new(&dir, true, true);
        unsafe {
            let m = CreatePopupMenu();
            items.build(m, &Menu::Desktop.parse(text));
            let rows = (0..GetMenuItemCount(m)).map(|i| {
                if GetMenuState(m, i as u32, MF_BYPOSITION) & MF_SEPARATOR != 0 { return "-".into(); }
                let mut name = [0u16; 128];
                let n = GetMenuStringW(m, i as u32, name.as_mut_ptr(), name.len() as i32, MF_BYPOSITION);
                let name = String::from_utf16_lossy(&name[..n as usize]);
                if name.contains(", ") { format!("+{name}") } else { name }
            }).collect();
            DestroyMenu(m);
            (rows, items.programs.len())
        }
    }

    fn hide(but: &[Item]) -> String {
        Menu::Desktop.catalog().iter().filter(|i| !but.contains(i)).map(|i| format!("-{}\n", i.key())).collect()
    }

    #[test]
    fn the_desktop_menu_has_what_was_chosen_in_its_order() {
        let name = |i: Item| command(i).unwrap().2.to_string();
        let (refresh, display, personalize, group) = (name(Item::Refresh), name(Item::DisplaySettings), name(Item::Personalize), name(Item::NewGroup));
        let but = [Item::Refresh, Item::DisplaySettings, Item::Personalize, Item::NewGroup, Item::Undo];
        // the undo has nothing to undo: its divider goes to what is next
        let (got, _) = rows(&format!("personalize\n---\nundo\nrefresh\nmore\ndisplay_settings\nnew_group\n{}", hide(&but)));
        assert_eq!(got, [&personalize, "-", &refresh, tr!("rust_explorer.more_actions"), "-", more_label()]);
        let (got, programs) = rows(&format!("refresh\npersonalize\nicons\nnew_group\ncustom = Tool | tool.exe\n---\ndisplay_settings\nmore\n{}", hide(&but)));
        assert_eq!(got, [&format!("+{refresh}, {personalize}"), "-", &group, "Tool", "-", &display, "-", more_label()]);
        assert_eq!(programs, 1);
        // everything hidden: the way to the menu of Windows stays
        assert_eq!(rows(&format!("option = show_more_options | false\n{}", hide(&[]))).0, [more_label()]);
    }

    #[test]
    fn what_can_be_an_icon_has_a_command() {
        for item in Menu::Desktop.catalog().iter().chain(Menu::Folder.catalog()) {
            assert_eq!(command(*item).is_some(), item.can_be_icon(), "{item:?}");
        }
    }
}
