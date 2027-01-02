//! Native Windows background context menu integration for the desktop and real folders.
//! Supplies the desktop View / Sort by / Refresh / Paste entries that `SHELLDLL_DefView` normally adds.
use crate::*;
use super::{desktop_scale, icons_hidden, set_desktop_scale, set_icons_hidden};

pub(super) fn should_reload_after_shell(desktop: bool, mutates: bool) -> bool { !desktop || mutates }

pub(super) fn new_fence_label() -> &'static str {
    tr!("rust_explorer.new_fence")
}

/// Builds the desktop View / Sort by / Refresh / Paste items prepended to the native Windows desktop menu.
fn desktop_top_entries() -> Vec<sh::ShellEntry> {
    use sh::ShellEntry::{Item, Sep, Submenu};
    let scale = desktop_scale();
    let view_items = vec![
        Item { id: MENU_DESK_ICON_LARGE, text: viewmode::large_label().into(), checked: scale == 125 },
        Item { id: MENU_DESK_ICON_MED, text: viewmode::medium_label().into(), checked: scale == 100 },
        Item { id: MENU_DESK_ICON_SMALL, text: viewmode::small_label().into(), checked: scale == 75 },
        Sep,
        Item { id: MENU_DESK_ARRANGE, text: tr!("rust_explorer.arrange_icons").into(), checked: false },
        Item { id: MENU_DESK_AUTOSORT, text: tr!("rust_explorer.dynamic_auto_sort").into(), checked: desk::autosort::enabled() },
        Item { id: MENU_DESK_TOGGLE_ICONS, text: tr!("rust_explorer.show_desktop_icons").into(), checked: !icons_hidden() },
    ];
    let sort_items = vec![
        Item { id: MENU_DESK_SORT_NAME, text: tr!("rust_explorer.name_2").into(), checked: false },
        Item { id: MENU_DESK_SORT_SIZE, text: tr!("rust_explorer.size_2").into(), checked: false },
        Item { id: MENU_DESK_SORT_TYPE, text: tr!("rust_explorer.item_type").into(), checked: false },
        Item { id: MENU_DESK_SORT_DATE, text: tr!("rust_explorer.date_modified_2").into(), checked: false },
    ];
    let mut entries = vec![
        Submenu { text: tr!("rust_explorer.view_2").into(), items: view_items },
        Submenu { text: tr!("rust_explorer.sort_by").into(), items: sort_items },
        Item { id: MENU_DESK_REFRESH, text: tr!("rust_explorer.refresh").into(), checked: false },
    ];
    entries.extend(paste_entries(sh::can_paste(), sh::can_paste_link()));
    entries
}

fn paste_entries(can_paste: bool, can_link: bool) -> Vec<sh::ShellEntry> {
    use sh::ShellEntry::{Item, Sep};
    let mut entries = Vec::new();
    if can_paste || can_link { entries.push(Sep); }
    if can_paste { entries.push(Item { id: MENU_DESK_PASTE, text: tr!("rust_explorer.paste").into(), checked: false }); }
    if can_link { entries.push(Item { id: MENU_DESK_PASTE_SHORTCUT, text: paste_shortcut_label().into(), checked: false }); }
    entries
}

#[allow(unsafe_op_in_unsafe_fn)]
unsafe fn arrange_desktop(h: HWND, sort_id: Option<i32>) {
    let list = ST.with_borrow(|st| st.list);
    let before = desk::snapshot(list).0;
    if !layouts::before_arrange(h) { return; }
    if let Some(id) = sort_id {
        if let Some(col) = listing::desk_sort_col(id) {
            SORT_COL.store(col, Relaxed);
            SORT_ASC.store(true, Relaxed);
        }
        desk::autosort::note_sort(listing::desk_sort_col(id), true);
    }
    reload(h);
    let after = desk::snapshot(list).0;
    super::super::undo::record_layout(before, after);
}

#[allow(unsafe_op_in_unsafe_fn)]
unsafe fn handle_desktop_custom(h: HWND, dir: &Path, id: u32, at: Option<POINT>) {
    match id {
        MENU_NEW_FENCE => fences::create(h, Some(at)),
        MENU_DESK_ICON_LARGE => { set_desktop_scale(125); reload_kept(h); }
        MENU_DESK_ICON_MED => { set_desktop_scale(100); reload_kept(h); }
        MENU_DESK_ICON_SMALL => { set_desktop_scale(75); reload_kept(h); }
        MENU_DESK_ARRANGE => arrange_desktop(h, None),
        MENU_DESK_AUTOSORT => {
            if desk::autosort::enabled() { desk::autosort::disable(); return; }
            let list = ST.with_borrow(|st| st.list);
            let before = desk::snapshot(list).0;
            if !layouts::before_arrange(h) { return; }
            let rule = desk::autosort::enable();
            SORT_COL.store(rule.col, Relaxed);
            SORT_ASC.store(rule.asc, Relaxed);
            reload(h);
            super::super::undo::record_layout(before, desk::snapshot(list).0);
        }
        MENU_DESK_TOGGLE_ICONS => set_icons_hidden(!icons_hidden()),
        MENU_DESK_SORT_NAME => arrange_desktop(h, Some(8)),
        MENU_DESK_SORT_DATE => arrange_desktop(h, Some(9)),
        MENU_DESK_SORT_SIZE => arrange_desktop(h, Some(10)),
        MENU_DESK_SORT_TYPE => arrange_desktop(h, Some(12)),
        MENU_DESK_REFRESH => reload_kept(h),
        MENU_DESK_PASTE => paste_here(h, &dir.to_path_buf()),
        MENU_DESK_PASTE_SHORTCUT => { paste_shortcuts(h, &dir.to_path_buf()); reload(h); }
        _ => {}
    }
}

/// Opens Windows' native background Shell context menu (desktop or real directory) and handles WinRust actions.
/// Returns `true` if the Shell menu ran, or `false` if busy/refused so the caller falls back to WinRust's menu.
#[allow(unsafe_op_in_unsafe_fn)]
pub(super) unsafe fn try_shell_bg(h: HWND, dir: &Path, desktop: bool, at: Option<POINT>, force_shift: bool) -> bool {
    if sh::is_busy() { return false; }
    let custom_terms = if console_dir(dir) { terminals::load_entries() } else { Vec::new() };
    let mut extra = Vec::new();
    if desktop { extra.push((MENU_NEW_FENCE, new_fence_label())); }
    extra.push((MENU_BG_FULL, full_menu_label()));
    if console_dir(dir) {
        for e in &custom_terms { extra.push((e.id, e.terminal.label.as_str())); }
        extra.push((terminals::MENU_CUSTOM_TERM_EDIT, terminals::edit_label()));
    }
    let picked = if desktop {
        sh::show_desktop_bg(h, dir, desktop_top_entries(), &extra, at, force_shift)
    } else {
        sh::show_folder_bg(h, dir, &extra, at)
    };
    match picked {
        Ok(sh::MenuChoice::Custom(id)) if id == MENU_BG_FULL => flip_marker(&full_menu_marker()),
        Ok(sh::MenuChoice::Custom(id)) if terminals::handle_id(h, id, &custom_terms, dir) => {}
        Ok(sh::MenuChoice::Custom(id)) if id == MENU_PROPERTIES => properties(&dir.to_path_buf()),
        Ok(sh::MenuChoice::Custom(id)) if desktop => handle_desktop_custom(h, dir, id, at),
        // The Shell worker posts one refresh after the native New command finishes.
        Ok(sh::MenuChoice::NativeNewItem) => record_unsupported(),
        Ok(sh::MenuChoice::Paste) => { paste(h, &dir.to_path_buf()); reload(h); }
        Ok(sh::MenuChoice::Shell { mutates }) if should_reload_after_shell(desktop, mutates) => {
            if mutates { record_unsupported(); }
            reload(h);
        }
        Ok(_) => {}
        Err(_) => return false,
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn desktop_paste_entries_follow_clipboard_capabilities() {
        use sh::ShellEntry::{Item, Sep};
        assert!(paste_entries(false, false).is_empty());
        assert!(matches!(paste_entries(true, false).as_slice(), [Sep, Item { id: MENU_DESK_PASTE, .. }]));
        assert!(matches!(paste_entries(false, true).as_slice(), [Sep, Item { id: MENU_DESK_PASTE_SHORTCUT, .. }]));
        assert!(matches!(paste_entries(true, true).as_slice(), [Sep, Item { id: MENU_DESK_PASTE, .. }, Item { id: MENU_DESK_PASTE_SHORTCUT, .. }]));
    }
}
