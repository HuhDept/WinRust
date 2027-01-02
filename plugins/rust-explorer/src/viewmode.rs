//! rust-explorer: the views of a folder window, named as in Explorer: extra large, large, medium and small icons, details.

use super::*;

/// The picture of "Small icons": a 16 px icon with the name beside it, no thumbnail.
pub(super) const SMALL: i32 = 16;
/// Saved size sentinel for "List" view (`l` in folders.txt): never collides with `THUMB_SIZES`.
pub(super) const LIST_SIZE: i32 = 0;
/// Menu ids: `FIRST + i` is `VIEWS[i]`, then List, Details and the View toggles (kept strictly below `ownstyle::FIRST`
/// and disjoint from `desktop/menu.rs`'s 1..=99 ids; `FIRST..=date_format::LAST` covers the View commands).
pub(super) const FIRST: usize = 200;
pub(super) const LIST: usize = FIRST + VIEWS.len();
pub(super) const DETAILS: usize = LIST + 1;
/// Menu id of "Apply to all folders" (#2947).
pub(super) const APPLY_ALL: usize = DETAILS + 1;
/// Menu id of "Decrease space between items (compact view)" (#1786).
pub(super) const COMPACT_VIEW: usize = APPLY_ALL + 1;
/// Menu id of "Alternating row colors" (#2773).
pub(super) const ZEBRA_ROWS: usize = COMPACT_VIEW + 1;
/// Menu id of "Smooth scrolling" (#2773).
pub(super) const SMOOTH_SCROLL: usize = ZEBRA_ROWS + 1;
/// Menu id of "Colored icons in the left pane".
pub(super) const NAV_ICONS: usize = SMOOTH_SCROLL + 1;
/// Menu id of "Size columns to fit".
pub(super) const FIT_COLUMNS: usize = NAV_ICONS + 1;
/// Menu id of "File type badges" (#2867).
pub(super) const TYPE_BADGES: usize = FIT_COLUMNS + 1;
/// Menu id of "Always show icons, never thumbnails" (#2856).
pub(super) const ICONS_ONLY: usize = TYPE_BADGES + 1;
/// Menu id of "Shortcut arrows" (#3949).
pub(super) const SHORTCUT_ARROWS: usize = ICONS_ONLY + 1;
/// Menu id of the folder-window title preference.
pub(super) const SHORT_TITLE: usize = SHORTCUT_ARROWS + 1;
/// Menu id of "Show sizes in KB in Details".
pub(super) const SIZE_KB: usize = SHORT_TITLE + 1;
/// Menu id of "Details pane" (moved into the View menu so the toolbar hosts Sort & Group).
pub(super) const DETAILS_PANE: usize = SIZE_KB + 1;
/// Menu id of "Item check boxes" (#2759).
pub(super) const CHECKS: usize = DETAILS_PANE + 1;
/// Picture sizes of the named icon views, in logical pixels.
const VIEWS: [i32; 4] = [256, 96, 48, SMALL];

static SMALL_ON: AtomicBool = AtomicBool::new(false);
static LIST_ON: AtomicBool = AtomicBool::new(false);
/// The icon view shows small icons (no pictures).
pub(super) fn small() -> bool { SMALL_ON.load(Relaxed) }
/// The folder window is in List view (16 px icon + name, top to bottom in columns).
pub(super) fn list() -> bool { LIST_ON.load(Relaxed) }
/// True for Small icons or List view (16 px system icon, single-line name, no thumbnails).
pub(super) fn compact_icon() -> bool { small() || list() }
/// The icon view's picture size, in logical pixels, is now `size`.
pub(super) fn size_set(size: i32) { SMALL_ON.store(size == SMALL, Relaxed); }
pub(super) fn list_set(on: bool) { LIST_ON.store(on, Relaxed); }
/// The current view in `folders.txt` representation.
pub(super) fn current_view() -> (bool, i32) {
    let thumbs = ST.with_borrow(|st| st.thumbs);
    if thumbs && list() { (true, LIST_SIZE) } else { (thumbs, view_size()) }
}

/// Which named view a picture of `size` logical pixels is: Ctrl+wheel also stops between the named sizes.
fn named(size: i32) -> usize {
    match size { 192.. => 0, 81.. => 1, 17.. => 2, _ => 3 }
}

pub(super) fn title() -> &'static str { tr!("rust_explorer.view_3") }
pub(super) fn large_label() -> &'static str { tr!("rust_explorer.large_icons_2") }
pub(super) fn medium_label() -> &'static str { tr!("rust_explorer.medium_icons_2") }
pub(super) fn small_label() -> &'static str { tr!("rust_explorer.small_icons_2") }
pub(super) fn list_label() -> &'static str { tr!("rust_explorer.list_2") }

/// Adds the views to menu `m`, the one shown now ticked.
pub(super) unsafe fn append(m: HMENU) {
    let size = view_size();
    let now = if ST.with_borrow(|st| st.thumbs) { if list() { LIST } else { FIRST + named(size) } } else { DETAILS };
    let rows = [
        (0, "\u{E91B}", tr!("rust_explorer.extra_large_icons")),
        (1, "\u{E80A}", large_label()),
        (2, "\u{E8A9}", medium_label()),
        (3, "\u{E8FD}", small_label()),
        (4, "\u{E8FD}", list_label()),
        (5, "\u{EA37}", tr!("rust_explorer.details")),
    ];
    for (i, glyph, label) in rows { unsafe { menu::item(m, FIRST + i, glyph, &format!("{label}\tCtrl+Shift+{}", i + 1), FIRST + i == now) }; }
    unsafe {
        if can_apply_all() {
            menu::sep(m);
            menu::item(m, APPLY_ALL, "\u{E8B3}", apply_all_label(), false);
        }
        menu::sep(m);
        menu::item(m, DETAILS_PANE, "\u{E946}", details_pane_label(), crate::details::enabled());
        menu::item(m, COMPACT_VIEW, "\u{E8A9}", compact_label(), compact::on());
        menu::item(m, CHECKS, "\u{E73A}", ui::checks::label(), ui::checks::on());
        let opts = CreatePopupMenu();
        menu::item(opts, ZEBRA_ROWS, "\u{E700}", ui::zebra::label(), ui::zebra::on());
        menu::item(opts, FIT_COLUMNS, "\u{E90C}", ui::fitted::label(), ui::fitted::on());
        if !desk() { menu::item(opts, SIZE_KB, "\u{E90C}", tr!("rust_explorer.size_in_kb"), size_format::on()); }
        menu::item(opts, SMOOTH_SCROLL, "\u{E962}", ui::smooth_scroll::label(), ui::smooth_scroll::on());
        menu::item(opts, NAV_ICONS, "\u{E790}", ui::nav_icons::label(), ui::nav_icons::on());
        menu::item(opts, TYPE_BADGES, "\u{EB9F}", ui::type_badges::label(), ui::type_badges::on());
        menu::item(opts, ICONS_ONLY, "\u{E8A5}", icons_only::label(), icons_only::on());
        menu::item(opts, SHORTCUT_ARROWS, "\u{E8A7}", desk_arrow::label(), desk_arrow::shown());
        if !desk() { menu::item(opts, SHORT_TITLE, "\u{E8A7}", title_path::label(), title_path::short()); }
        menu::submenu(m, "\u{E713}", display_options_label(), opts);
        date_format::append(m);
        ownstyle::append(m);
    }
}

fn can_apply_all() -> bool { !ui::searching() && !this_pc(&cur_dir()) && !in_zip() }

fn apply_all_label() -> &'static str { tr!("rust_explorer.apply_to_all_folders") }

fn details_pane_label() -> &'static str { tr!("rust_explorer.details_pane") }

fn display_options_label() -> &'static str { tr!("rust_explorer.display_options") }

/// Explorer's Folder Options switch for tighter rows and gaps (#1786).
fn compact_label() -> &'static str { tr!("rust_explorer.decrease_space_between_items_compact_vie") }

/// The view picked as menu id `id`.
pub(super) fn pick(h: HWND, id: usize) {
    if (date_format::FIRST..=date_format::LAST).contains(&id) { return date_format::pick(h, id); }
    if id == APPLY_ALL {
        if can_apply_all() {
            navigate::zoom::discard_pending_save(h);
            folders::view_everywhere(h, current_view());
        }
        return;
    }
    if id == LIST { return set_list(h); }
    if id == COMPACT_VIEW { return toggle_compact(); }
    if id == ZEBRA_ROWS { return ui::zebra::toggle(); }
    if id == SMOOTH_SCROLL { return ui::smooth_scroll::toggle(); }
    if id == NAV_ICONS { return ui::nav_icons::toggle(); }
    if id == FIT_COLUMNS { return ui::fitted::toggle(); }
    if id == SIZE_KB { return size_format::toggle(h); }
    if id == CHECKS { return ui::checks::toggle(); }
    if id == TYPE_BADGES { return ui::type_badges::toggle(h); }
    if id == ICONS_ONLY { return icons_only::flip(h); }
    if id == SHORTCUT_ARROWS { return desk_arrow::flip(h); }
    if id == SHORT_TITLE { return title_path::toggle(h); }
    if id == DETAILS_PANE { unsafe { crate::details::toggle(h); } return; }
    match id.checked_sub(FIRST).and_then(|i| VIEWS.get(i)) {
        Some(&size) => set_thumb_size(h, size),
        None => set_thumbs(h, false),
    }
}

/// The toolbar's View button: its menu under it.
pub(super) fn drop_down(h: HWND) {
    let id = unsafe {
        let m = CreatePopupMenu();
        append(m);
        menu::track_at(h, m, ui::view_menu_anchor())
    };
    if id as usize >= ownstyle::FIRST { ownstyle::pick(h, id as usize) } else if id > 0 { pick(h, id as usize); }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_step_has_a_name() {
        assert_eq!(VIEWS.map(named), [0, 1, 2, 3]);
        assert_eq!(THUMB_SIZES.map(named), [3, 2, 2, 2, 1, 1, 1, 0, 0]);
        assert!(VIEWS.iter().all(|s| THUMB_SIZES.contains(s)));
    }

    #[test]
    fn view_menu_ids_are_covered_and_disjoint_from_ownstyle() {
        let range = FIRST..=CHECKS;
        for id in [FIRST, LIST, DETAILS, APPLY_ALL, COMPACT_VIEW, ZEBRA_ROWS, SMOOTH_SCROLL, NAV_ICONS, FIT_COLUMNS, TYPE_BADGES, ICONS_ONLY, SHORTCUT_ARROWS, SHORT_TITLE, SIZE_KB, DETAILS_PANE, CHECKS] {
            assert!(range.contains(&id), "{id} must stay inside FIRST..=CHECKS");
        }
        const { assert!(CHECKS < ownstyle::FIRST, "View menu ids must stay below ownstyle::FIRST") };
        const { assert!(FIRST >= 100, "View menu ids must not collide with folder menu ids 1..=99") };
    }
}
