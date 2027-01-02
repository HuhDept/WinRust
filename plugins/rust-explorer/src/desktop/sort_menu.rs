//! Combined Sort & Group popup menu for the top-right toolbar button.
use crate::*;

const ID_COL_BASE: usize = 10; // + sort column id (0..=6)
const ID_ASC: usize = 30;
const ID_DESC: usize = 31;
const ID_FOLDERS_FIRST: usize = 32;
const ID_APPLY_ALL: usize = 33;
const ID_GROUP_NONE: usize = 40;
const ID_GROUP_DATE: usize = 41;
const ID_GROUP_TYPE: usize = 42;

/// Clicking an already-active sort column flips Ascending/Descending instead of reloading with no effect;
/// picking a different column switches to it using the current direction.
fn next_sort_order(cur_col: usize, cur_asc: bool, picked_col: usize) -> (usize, bool) {
    if picked_col == cur_col { (picked_col, !cur_asc) } else { (picked_col, cur_asc) }
}

/// Applies `(col, asc)` in-place without a disk reload flash (using `relist` only for grouped icon view).
fn apply_sort_in_place(h: HWND, dir: &Path, searching: bool, col: usize, asc: bool) {
    if searching {
        sort_column(h, ST.with_borrow(|st| st.list), col, asc);
        return;
    }
    let grouped_icons = ST.with_borrow(|st| st.grouped_icons);
    if grouped_icons {
        SORT_COL.store(col, Relaxed);
        SORT_ASC.store(asc, Relaxed);
        folders::remember_sort(h, dir);
        relist(h);
        if col == 3 { calc_dir_folder_sizes(h, true, None); }
        if col == sort_extra::DURATION_COL { sort_extra::ensure_durations(h); }
    } else {
        sort_column(h, ST.with_borrow(|st| st.list), col, asc);
    }
}

fn sort_by_label(col_title: &str) -> String {
    trf!("rust_explorer.sort_by_item", col_title)
}

/// Ordered list of sort-by entries for the bottom section of the Sort & Group menu.
/// Keeps common fields (Name, Date modified, Type, Size, Date created, Length) first and places Availability status dead last.
fn sort_column_order(drives: bool) -> Vec<usize> {
    if drives {
        vec![0, 1, 2, 3]
    } else {
        vec![0, 1, 2, 3, sort_extra::CREATED_COL, sort_extra::DURATION_COL, 4]
    }
}

fn core_sort_entry(col: usize) -> (&'static str, String) {
    match col {
        0 => ("\u{E8D2}", tr!("rust_explorer.sort_by_name").to_string()),
        1 => ("\u{E787}", tr!("rust_explorer.sort_by_date_modified").to_string()),
        2 => ("\u{E7C3}", tr!("rust_explorer.sort_by_type").to_string()),
        3 => ("\u{E9D9}", tr!("rust_explorer.sort_by_size").to_string()),
        sort_extra::CREATED_COL => ("\u{E787}", sort_by_label(sort_extra::created_label())),
        sort_extra::DURATION_COL => ("\u{E823}", sort_by_label(sort_extra::duration_label())),
        _ => ("\u{E753}", sort_by_label(crate::availability::label())),
    }
}

/// Opens the combined Sort & Group popup anchored under the toolbar button (or at `at` if specified).
#[allow(unsafe_op_in_unsafe_fn)]
pub(crate) unsafe fn sort_group_menu(h: HWND) {
    sort_group_menu_at(h, None);
}

#[allow(unsafe_op_in_unsafe_fn)]
pub(crate) unsafe fn sort_group_menu_at(h: HWND, at: Option<POINT>) {
    let dir = cur_dir();
    let searching = ui::searching();
    let drives = this_pc(&dir) && !searching;
    let portable = sh::is_portable(&dir);
    let (cur_col, cur_asc) = (SORT_COL.load(Relaxed), SORT_ASC.load(Relaxed));
    let cur_grp = group_by(&dir);

    let m = CreatePopupMenu();

    // 1. Grouping (top — most frequent toggle)
    if !searching && !drives && !portable {
        menu::item(m, ID_GROUP_NONE, "\u{E8FD}", tr!("rust_explorer.no_grouping"), cur_grp.is_none());
        menu::item(m, ID_GROUP_DATE, "\u{E81C}", tr!("rust_explorer.group_by_date"), cur_grp == Some(Group::Date));
        menu::item(m, ID_GROUP_TYPE, "\u{E7C3}", tr!("rust_explorer.group_by_type"), cur_grp == Some(Group::Type));
        menu::sep(m);
    }

    // 2. Sort direction & folder ordering (middle)
    menu::item(m, ID_ASC, "\u{E74A}", tr!("rust_explorer.ascending"), cur_asc);
    menu::item(m, ID_DESC, "\u{E74B}", tr!("rust_explorer.descending"), !cur_asc);
    menu::item(m, ID_FOLDERS_FIRST, "\u{E8B7}", tr!("rust_explorer.folders_first"), !mixed_marker().exists());
    if !searching && !drives {
        menu::item(m, ID_APPLY_ALL, "\u{E8B3}", tr!("rust_explorer.use_this_order_in_all_folders"), false);
    }

    // 3. Sort-by columns (bottom, Availability status dead last)
    menu::sep(m);
    for c in sort_column_order(drives) {
        let (glyph, lbl) = core_sort_entry(c);
        menu::item(m, ID_COL_BASE + c, glyph, &lbl, cur_col == c);
    }

    let id = menu::track_at(h, m, at.or_else(ui::sort_menu_anchor)) as usize;
    match id {
        0 => {}
        c if (ID_COL_BASE..=ID_COL_BASE + sort_extra::DURATION_COL).contains(&c) => {
            let (col, asc) = next_sort_order(cur_col, cur_asc, c - ID_COL_BASE);
            apply_sort_in_place(h, &dir, searching, col, asc);
        }
        ID_ASC | ID_DESC => {
            let asc = id == ID_ASC;
            if asc != cur_asc {
                apply_sort_in_place(h, &dir, searching, cur_col, asc);
            }
        }
        ID_FOLDERS_FIRST => {
            flip_marker(&mixed_marker());
            apply_sort_in_place(h, &dir, searching, cur_col, cur_asc);
        }
        ID_APPLY_ALL => {
            folders::sort_everywhere(h);
        }
        ID_GROUP_NONE if cur_grp.is_some() => { set_group(&dir, None); relist(h); }
        ID_GROUP_DATE if cur_grp != Some(Group::Date) => { set_group(&dir, Some(Group::Date)); relist(h); }
        ID_GROUP_TYPE if cur_grp != Some(Group::Type) => { set_group(&dir, Some(Group::Type)); relist(h); }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sort_menu_ids_are_pairwise_disjoint() {
        let mut ids: Vec<usize> = (0..=sort_extra::DURATION_COL).map(|c| ID_COL_BASE + c).collect();
        ids.extend([ID_ASC, ID_DESC, ID_FOLDERS_FIRST, ID_APPLY_ALL, ID_GROUP_NONE, ID_GROUP_DATE, ID_GROUP_TYPE]);
        let set: std::collections::HashSet<usize> = ids.iter().copied().collect();
        assert_eq!(set.len(), ids.len());
    }

    #[test]
    fn clicking_current_sort_column_flips_direction_and_availability_is_last() {
        assert_eq!(next_sort_order(2, true, 2), (2, false));
        assert_eq!(next_sort_order(2, false, 2), (2, true));
        assert_eq!(next_sort_order(2, true, 3), (3, true));
        assert_eq!(
            sort_column_order(false),
            vec![0, 1, 2, 3, sort_extra::CREATED_COL, sort_extra::DURATION_COL, 4]
        );
        assert_eq!(sort_column_order(true), vec![0, 1, 2, 3]);
    }
}
