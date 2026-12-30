//! Windows XP two-column Start menu with multi-level cascading "All Programs" popups.

use super::*;

pub(crate) const XP_W: i32 = 420;
pub(crate) const XP_MIN_H: i32 = 380;
pub(crate) const XP_MAX_H: i32 = 520;
pub(crate) const HEADER_H: i32 = 54;
pub(crate) const FOOTER_H: i32 = 44;
pub(crate) const LEFT_W: i32 = 216;
pub(crate) const ROW_H: i32 = 36;
pub(crate) const ALL_PROGS_H: i32 = 32;
pub(crate) const LINK_H: i32 = 30;
pub(crate) const PAD_X: i32 = 8;
pub(crate) const PAD_Y: i32 = 6;

mod cascade;
mod layout;
mod paint;
pub(crate) mod safe_triangle;

pub(crate) use cascade::{
    hide_all, init_cascade, is_open, on_root_key, on_root_leave, on_root_move, on_root_timer,
    owns_hwnd, point_in_cascade, toggle_all_programs,
};
pub(crate) use safe_triangle::all_programs_highlight;
pub(crate) use layout::{
    all_programs_rect, confirm_rects, left_max_scroll, left_row, left_row_clip, left_rows_avail,
    logoff_rect, right_link_count, right_link_rect, shutdown_rect,
};
pub(crate) use paint::paint_start_xp;

/// One node in the in-memory "All Programs" cascade tree (built strictly from `APPS`, zero disk I/O).
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum CascadeNode {
    Folder { name: String, children: Vec<CascadeNode> },
    App { name: String, path: String },
}

/// Builds the "All Programs" folder/app tree purely from the already-loaded `APPS` slice.
/// Never touches the filesystem or calls `SHGetFileInfo`.
pub(in crate::fly) fn build_all_programs_tree(apps: &[crate::fly::start::AppEntry]) -> Vec<CascadeNode> {
    let mut folders: std::collections::BTreeMap<String, Vec<CascadeNode>> = std::collections::BTreeMap::new();
    let mut loose: Vec<CascadeNode> = Vec::new();
    for app in apps {
        if app.is_group || app.pin_search {
            continue;
        }
        let node = CascadeNode::App { name: app.name.clone(), path: app.path_str.clone() };
        if let Some(group) = app.group.as_deref().filter(|g| !g.is_empty()) {
            folders.entry(group.to_string()).or_default().push(node);
        } else {
            loose.push(node);
        }
    }
    let mut out = Vec::with_capacity(folders.len() + loose.len());
    for (name, mut children) in folders {
        children.sort_by(|a, b| node_name(a).to_lowercase().cmp(&node_name(b).to_lowercase()));
        out.push(CascadeNode::Folder { name, children });
    }
    loose.sort_by(|a, b| node_name(a).to_lowercase().cmp(&node_name(b).to_lowercase()));
    out.extend(loose);
    out
}

pub(crate) fn node_name(node: &CascadeNode) -> &str {
    match node {
        CascadeNode::Folder { name, .. } | CascadeNode::App { name, .. } => name,
    }
}

/// Left-column row count for XP Start: `(pinned_count, total_rows)`.
pub(crate) fn xp_rows() -> (usize, usize) {
    let q_empty = QUERY.with_borrow(|q| q.is_empty());
    let pin_n = visible_pin_count(q_empty);
    let f = crate::fly::filtered();
    // Show pinned apps + up to 8 frequent/recent apps (or all matches while searching).
    let freq_n = if q_empty { f.len().min(8) } else { f.len() };
    (pin_n, pin_n + freq_n)
}

/// System links shown in the XP right column, capped to what fits above the footer.
pub(crate) fn xp_links(h: i32) -> Vec<usize> {
    let mut v = i18n::style::start_links(i18n::style::glass_cfg().links);
    let n = right_link_count(h, v.len());
    v.truncate(n);
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn build_all_programs_tree_groups_folders_first_and_sorts_in_memory() {
        let apps = vec![
            crate::fly::start::AppEntry::new("Zed".into(), wide(r"C:\Apps\zed.exe"), false),
            crate::fly::start::AppEntry::new("Notepad".into(), wide(r"C:\ProgramData\Microsoft\Windows\Start Menu\Programs\Accessories\Notepad.lnk"), false),
            crate::fly::start::AppEntry::new("Calc".into(), wide(r"C:\ProgramData\Microsoft\Windows\Start Menu\Programs\Accessories\Calc.lnk"), false),
            crate::fly::start::AppEntry::new("Alpha".into(), wide(r"C:\Apps\alpha.exe"), false),
        ];
        let tree = build_all_programs_tree(&apps);
        assert_eq!(tree.len(), 3);
        match &tree[0] {
            CascadeNode::Folder { name, children } => {
                assert_eq!(name, "Accessories");
                assert_eq!(children.len(), 2);
                assert_eq!(node_name(&children[0]), "Calc");
                assert_eq!(node_name(&children[1]), "Notepad");
            }
            _ => panic!("expected Accessories folder first"),
        }
        assert_eq!(node_name(&tree[1]), "Alpha");
        assert_eq!(node_name(&tree[2]), "Zed");
    }
}
