#![allow(unsafe_op_in_unsafe_fn)]
//! Expandable folder tree model and lazy background subdirectory scanner for the left navigation pane.
use super::*;
use super::nav_pins::NAV;
use std::cell::{Cell, RefCell};
use std::collections::{HashMap, HashSet};
use std::os::windows::fs::MetadataExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::Ordering::Relaxed;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{VK_DOWN, VK_LEFT, VK_RETURN, VK_RIGHT, VK_UP};

pub(crate) const TREE_FOLDER_GLYPH: &str = "\u{E8B7}";
pub(crate) const NAV_EXPAND_TIMER: usize = 6;
pub(crate) const HOVER_EXPAND_MS: u32 = 600;
const MAX_DEPTH: u8 = 16;

#[derive(Default)]
pub(crate) struct NavTree {
    expanded: HashSet<String>,
    children: HashMap<String, Vec<PathBuf>>,
    in_flight: HashSet<String>,
    scan_gen: u32,
}

impl NavTree {
    pub(crate) fn norm_key(path: &Path) -> String {
        let s = path.to_string_lossy().to_ascii_lowercase();
        if s.len() <= 3 && s.ends_with('\\') {
            return s;
        }
        let trimmed = s.trim_end_matches('\\');
        if trimmed.len() == 2 && trimmed.ends_with(':') {
            format!("{trimmed}\\")
        } else {
            trimmed.to_string()
        }
    }

    /// True for real filesystem roots and folders that can host child subdirectories.
    pub(crate) fn can_expand(path: &Path) -> bool {
        let Some(s) = path.to_str() else { return false };
        if s.is_empty()
            || s == crate::HOME
            || s == RECENT
            || s == crate::THIS_PC
            || s == crate::NETWORK
            || s == crate::BIN
            || s == FAVORITES
            || s == MAPDRIVE
            || s == SAVENET
            || path.starts_with(crate::sh::PORTABLE)
        {
            return false;
        }
        let b = s.as_bytes();
        (b.len() >= 2 && b[0].is_ascii_alphabetic() && b[1] == b':') || s.starts_with(r"\\")
    }

    pub(crate) fn is_expanded(&self, path: &Path) -> bool {
        self.expanded.contains(&Self::norm_key(path))
    }

    /// Toggles `path` and returns `true` when it is now expanded: its folders are read again, for they may have changed
    /// while it was folded. The ones known from before are shown until then.
    pub(crate) fn toggle(&mut self, path: &Path) -> bool {
        let key = Self::norm_key(path);
        if self.expanded.remove(&key) {
            return false;
        }
        self.expanded.insert(key)
    }

    /// Explicitly expands or collapses `path`; returns `(state_changed, needs_scan)`.
    pub(crate) fn set_expanded(&mut self, path: &Path, open: bool) -> (bool, bool) {
        let key = Self::norm_key(path);
        if open {
            let known = self.children.contains_key(&key);
            let changed = self.expanded.insert(key);
            (changed, changed || !known)
        } else {
            (self.expanded.remove(&key), false)
        }
    }

    /// Expands every ancestor directory of `target` (for "Expand to current folder") and returns paths needing scan.
    pub(crate) fn expand_ancestors(&mut self, target: &Path) -> Vec<PathBuf> {
        if !Self::can_expand(target) {
            return Vec::new();
        }
        let mut chain = Vec::new();
        let mut cur = target.parent();
        while let Some(p) = cur {
            if !Self::can_expand(p) {
                break;
            }
            chain.push(p.to_path_buf());
            cur = p.parent();
        }
        chain.reverse();
        let mut to_scan = Vec::new();
        for p in chain {
            let key = Self::norm_key(&p);
            self.expanded.insert(key.clone());
            if !self.children.contains_key(&key) {
                to_scan.push(p);
            }
        }
        to_scan
    }

    /// Applies scanned child directories for `key`; None: it could not be read, and what was known stays. Returns true if
    /// the visible tree changed.
    pub(crate) fn apply_children(&mut self, generation: u32, key: &str, dirs: Option<Vec<PathBuf>>) -> bool {
        if generation != self.scan_gen {
            return false;
        }
        self.in_flight.remove(key);
        let Some(dirs) = dirs else { return false };
        let changed = self.children.get(key) != Some(&dirs);
        self.children.insert(key.to_string(), dirs);
        changed && self.expanded.contains(key)
    }

    /// Scans still running do not count any more: they look for hidden folders as it was set before.
    pub(crate) fn drop_scans(&mut self) {
        self.scan_gen = self.scan_gen.wrapping_add(1);
        self.in_flight.clear();
    }

    pub(crate) fn append_children(&self, parent: &Path, depth: u8, out: &mut Vec<NavItem>) {
        if depth > MAX_DEPTH || !self.is_expanded(parent) {
            return;
        }
        let key = Self::norm_key(parent);
        let Some(kids) = self.children.get(&key) else { return };
        for child in kids {
            let title = child.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| child.to_string_lossy().into_owned());
            out.push(NavItem {
                title,
                path: child.clone(),
                glyph: TREE_FOLDER_GLYPH,
                cap: None,
                sec: None,
                depth,
            });
            self.append_children(child, depth + 1, out);
        }
    }
}

thread_local! {
    static TREE: RefCell<NavTree> = RefCell::new(NavTree::default());
    static HIDDEN_SHOWN: Cell<(bool, bool)> = const { Cell::new((false, false)) }; // what the last scans were told to show
    static HOVER_EXPAND_ROW: Cell<i32> = const { Cell::new(-1) };
}

pub(crate) fn row_expandable(it: &NavItem) -> bool {
    it.sec.is_none()
        && NavTree::can_expand(&it.path)
        && (it.depth > 0 || it.cap.is_some() || it.glyph == "\u{E756}")
}

pub(crate) fn is_expanded(path: &Path) -> bool {
    TREE.with_borrow(|t| t.is_expanded(path))
}

pub(crate) fn append_children(parent: &Path, depth: u8, out: &mut Vec<NavItem>) {
    TREE.with_borrow(|t| t.append_children(parent, depth, out));
}

pub(crate) fn chevron_rect(row_left: i32, top: i32, bottom: i32, depth: u8) -> RECT {
    let x = row_left + i32::from(depth) * sc(14) + sc(6);
    rc(x, top, x + sc(16), bottom)
}

pub(crate) fn chevron_hit(it: &NavItem, x: i32) -> bool {
    if !row_expandable(it) {
        return false;
    }
    let cr = chevron_rect(sc(8), 0, 1, it.depth);
    x >= cr.left && x < cr.right + sc(4)
}

fn spawn_scan(nav_hwnd: HWND, dir: PathBuf) {
    if nav_hwnd.is_null() {
        return;
    }
    let parent = unsafe { GetParent(nav_hwnd) };
    if parent.is_null() {
        return;
    }
    let key = NavTree::norm_key(&dir);
    let generation = TREE.with_borrow_mut(|t| {
        if !t.in_flight.insert(key.clone()) {
            return None;
        }
        Some(t.scan_gen)
    });
    let Some(generation) = generation else { return };
    let show_hidden = crate::SHOW_HIDDEN.load(Relaxed);
    let show_system = crate::SHOW_SYSTEM.load(Relaxed);
    let target = parent as isize;
    let key_err = key.clone();
    if std::thread::Builder::new().name("nav-tree-scan".into()).spawn(move || {
        let dirs = scan_subdirs(&dir, show_hidden, show_system);
        let _ = crate::wm::NAV_TREE.post(target, (generation, key, dirs));
    }).is_err() {
        TREE.with_borrow_mut(|t| { t.in_flight.remove(&key_err); });
    }
}

/// The unfolded rows at and below `top`, or all of them.
fn open_rows(items: &[NavItem], top: Option<&Path>) -> Vec<PathBuf> {
    items.iter().filter(|it| row_expandable(it) && is_expanded(&it.path) && top.is_none_or(|t| it.path.starts_with(t))).map(|it| it.path.clone()).collect()
}

/// Reads the unfolded folders at and below `top` again. Their rows stay until the answers are there.
fn rescan(top: Option<&Path>) {
    let nav = nav_window() as HWND;
    for dir in NAV.with_borrow(|n| open_rows(n, top)) {
        spawn_scan(nav, dir);
    }
}

/// Refresh: every unfolded folder is read again.
pub(crate) fn rescan_tree() {
    HIDDEN_SHOWN.set((crate::SHOW_HIDDEN.load(Relaxed), crate::SHOW_SYSTEM.load(Relaxed)));
    TREE.with_borrow_mut(NavTree::drop_scans);
    rescan(None);
}

/// The list shows `dir` as it is now: so does the tree, if `dir` is unfolded there.
pub(crate) fn tree_follows(dir: &Path) {
    if HIDDEN_SHOWN.get() != (crate::SHOW_HIDDEN.load(Relaxed), crate::SHOW_SYSTEM.load(Relaxed)) {
        rescan_tree();
    } else if is_expanded(dir) {
        spawn_scan(nav_window() as HWND, dir.to_path_buf());
    }
}

/// The folders in `dir`; None when it cannot be read.
fn scan_subdirs(dir: &Path, show_hidden: bool, show_system: bool) -> Option<Vec<PathBuf>> {
    let rd = std::fs::read_dir(dir).ok()?;
    let mut dirs = Vec::new();
    for entry in rd.flatten() {
        let Ok(meta) = entry.metadata() else { continue };
        if !meta.is_dir() {
            continue;
        }
        if crate::concealed(meta.file_attributes(), show_hidden, show_system) {
            continue;
        }
        dirs.push(entry.path());
    }
    dirs.sort_by(|a, b| {
        let an = a.file_name().unwrap_or_default().to_string_lossy().to_ascii_lowercase();
        let bn = b.file_name().unwrap_or_default().to_string_lossy().to_ascii_lowercase();
        an.cmp(&bn)
    });
    Some(dirs)
}

pub(crate) fn toggle_node(nav_hwnd: HWND, path: &Path) {
    let open = TREE.with_borrow_mut(|t| t.toggle(path));
    if open {
        spawn_scan(nav_hwnd, path.to_path_buf());
    }
    nav_refresh();
    if open {
        rescan(Some(path)); // folders left unfolded below it are on screen again
    }
}

pub(crate) fn set_node_expanded(nav_hwnd: HWND, path: &Path, open: bool) {
    let (changed, needs) = TREE.with_borrow_mut(|t| t.set_expanded(path, open));
    if needs {
        spawn_scan(nav_hwnd, path.to_path_buf());
    }
    if changed {
        nav_refresh();
        if open {
            rescan(Some(path));
        }
    }
}

#[allow(dead_code)]
pub(crate) fn expand_to_folder(nav_hwnd: HWND, target: &Path) {
    let to_scan = TREE.with_borrow_mut(|t| t.expand_ancestors(target));
    for dir in to_scan {
        spawn_scan(nav_hwnd, dir);
    }
    nav_refresh();
}

pub(crate) fn on_nav_tree(generation: u32, key: String, dirs: Option<Vec<PathBuf>>) {
    let changed = TREE.with_borrow_mut(|t| t.apply_children(generation, &key, dirs));
    if changed {
        nav_refresh();
    }
}

/// Arms or cancels the hover-to-expand timer when a drag hovers over a collapsed tree node.
pub(crate) fn update_hover_expand(row: i32) {
    let nav = nav_window() as HWND;
    if nav.is_null() {
        return;
    }
    let can = row >= 0 && NAV.with_borrow(|n| {
        n.get(row as usize).is_some_and(|it| row_expandable(it) && !is_expanded(&it.path))
    });
    if can {
        if HOVER_EXPAND_ROW.replace(row) != row {
            unsafe { SetTimer(nav, NAV_EXPAND_TIMER, HOVER_EXPAND_MS, None) };
        }
    } else if HOVER_EXPAND_ROW.replace(-1) != -1 {
        unsafe { KillTimer(nav, NAV_EXPAND_TIMER) };
    }
}

pub(crate) unsafe fn cancel_hover_expand(h: HWND) {
    if HOVER_EXPAND_ROW.replace(-1) != -1 {
        KillTimer(h, NAV_EXPAND_TIMER);
    }
}

pub(crate) unsafe fn on_hover_expand_timer(h: HWND) {
    KillTimer(h, NAV_EXPAND_TIMER);
    let row = HOVER_EXPAND_ROW.replace(-1);
    if row < 0 || NAVHOT.get() != row {
        return;
    }
    let path = NAV.with_borrow(|n| n.get(row as usize).filter(|it| row_expandable(it)).map(|it| it.path.clone()));
    if let Some(p) = path.filter(|p| !is_expanded(p)) {
        set_node_expanded(h, &p, true);
    }
}

/// Keyboard navigation for the left pane: Up/Down move, Right expands/enters child, Left collapses/jumps to parent, Enter opens.
pub(crate) unsafe fn on_nav_keydown(h: HWND, vk: u16) -> bool {
    let rows_len = NAV.with_borrow(|n| n.len());
    if rows_len == 0 {
        return false;
    }
    let cur = NAVHOT.get();
    match vk {
        VK_DOWN | VK_UP => {
            let step: isize = if vk == VK_DOWN { 1 } else { -1 };
            let mut next = if cur < 0 { if step > 0 { 0 } else { rows_len as isize - 1 } } else { cur as isize + step };
            NAV.with_borrow(|n| {
                while next >= 0 && (next as usize) < n.len() {
                    if n[next as usize].sec.is_none() {
                        NAVHOT.set(next as i32);
                        InvalidateRect(h, ptr::null(), 0);
                        return;
                    }
                    next += step;
                }
            });
            true
        }
        VK_RIGHT if cur >= 0 => {
            let info = NAV.with_borrow(|n| {
                let i = cur as usize;
                let it = n.get(i)?;
                let next_is_child = n.get(i + 1).is_some_and(|c| c.depth > it.depth);
                Some((it.path.clone(), row_expandable(it), next_is_child))
            });
            if let Some((path, exp, next_is_child)) = info
                && exp {
                    if !is_expanded(&path) {
                        set_node_expanded(h, &path, true);
                    } else if next_is_child {
                        NAVHOT.set(cur + 1);
                        InvalidateRect(h, ptr::null(), 0);
                    }
                }
            true
        }
        VK_LEFT if cur >= 0 => {
            let info = NAV.with_borrow(|n| {
                let i = cur as usize;
                let it = n.get(i)?;
                let parent = if it.depth > 0 {
                    (0..i).rev().find(|&p| n[p].sec.is_none() && n[p].depth < it.depth)
                } else {
                    None
                };
                Some((it.path.clone(), row_expandable(it), parent))
            });
            if let Some((path, exp, parent)) = info {
                if exp && is_expanded(&path) {
                    set_node_expanded(h, &path, false);
                } else if let Some(p) = parent {
                    NAVHOT.set(p as i32);
                    InvalidateRect(h, ptr::null(), 0);
                }
            }
            true
        }
        VK_RETURN if cur >= 0 => {
            let is_row = NAV.with_borrow(|n| n.get(cur as usize).is_some_and(|it| it.sec.is_none()));
            if is_row {
                PostMessageW(GetParent(h), crate::wm::WM_UI, 20, cur as isize);
            }
            true
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn can_expand_accepts_drives_and_folders_and_rejects_virtuals() {
        assert!(NavTree::can_expand(Path::new(r"C:\")));
        assert!(NavTree::can_expand(Path::new(r"C:\Users\Ryan")));
        assert!(NavTree::can_expand(Path::new(r"\\wsl.localhost\Ubuntu\")));
        assert!(!NavTree::can_expand(Path::new("")));
        assert!(!NavTree::can_expand(Path::new(crate::HOME)));
        assert!(!NavTree::can_expand(Path::new(crate::THIS_PC)));
        assert!(!NavTree::can_expand(Path::new(crate::BIN)));
        assert!(!NavTree::can_expand(Path::new(FAVORITES)));
        assert!(!NavTree::can_expand(Path::new(MAPDRIVE)));
    }

    #[test]
    fn toggle_and_append_children_builds_nested_tree_rows() {
        let mut tree = NavTree::default();
        let root = Path::new(r"C:\");
        let users = PathBuf::from(r"C:\Users");
        let ryan = PathBuf::from(r"C:\Users\Ryan");
        assert!(tree.toggle(root));
        assert!(tree.apply_children(0, &NavTree::norm_key(root), Some(vec![users.clone()])));
        assert!(tree.toggle(&users));
        assert!(tree.apply_children(0, &NavTree::norm_key(&users), Some(vec![ryan.clone()])));

        let mut rows = Vec::new();
        tree.append_children(root, 1, &mut rows);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].title, "Users");
        assert_eq!(rows[0].depth, 1);
        assert_eq!(rows[1].title, "Ryan");
        assert_eq!(rows[1].depth, 2);

        // Collapsing root hides nested children while keeping cache intact.
        assert!(!tree.toggle(root));
        let mut collapsed = Vec::new();
        tree.append_children(root, 1, &mut collapsed);
        assert!(collapsed.is_empty());
    }

    #[test]
    fn unfolding_again_asks_for_the_folders_and_shows_the_known_ones_meanwhile() {
        let mut tree = NavTree::default();
        let (root, key) = (Path::new(r"C:\"), NavTree::norm_key(Path::new(r"C:\")));
        let (old, new) = (PathBuf::from(r"C:\Old"), PathBuf::from(r"C:\New"));
        let rows = |tree: &NavTree| {
            let mut rows = Vec::new();
            tree.append_children(root, 1, &mut rows);
            rows.into_iter().map(|r| r.title).collect::<Vec<_>>()
        };
        assert!(tree.toggle(root));
        tree.apply_children(0, &key, Some(vec![old.clone()]));
        assert!(!tree.toggle(root), "folded");
        assert!(tree.toggle(root), "a folder may have been added or deleted meanwhile");
        assert_eq!(rows(&tree), ["Old"]);
        assert!(tree.apply_children(0, &key, Some(vec![new.clone(), old])));
        assert_eq!(rows(&tree), ["New", "Old"]);
        assert!(!tree.apply_children(0, &key, None), "the drive does not answer: nothing is known to be gone");
        assert_eq!(rows(&tree), ["New", "Old"]);
        assert_eq!(tree.set_expanded(root, true), (false, false), "it was open all the time");
        tree.set_expanded(root, false);
        assert_eq!(tree.set_expanded(root, true), (true, true));
    }

    #[test]
    fn a_folder_that_cannot_be_read_is_not_an_empty_one() {
        let dir = std::env::temp_dir().join(format!("winrust-nav-tree-{}", std::process::id()));
        assert_eq!(scan_subdirs(&dir, true, true), None);
        std::fs::create_dir_all(dir.join("sub")).unwrap();
        std::fs::write(dir.join("file.txt"), "x").unwrap();
        let found = scan_subdirs(&dir, true, true);
        std::fs::remove_dir_all(&dir).unwrap();
        assert_eq!(found, Some(vec![dir.join("sub")]));
    }

    #[test]
    fn refresh_reads_every_unfolded_row_and_no_other() {
        let item = |path: &str, depth| NavItem { title: String::new(), path: path.into(), glyph: TREE_FOLDER_GLYPH, cap: None, sec: None, depth };
        let items = [item(r"C:\Users", 1), item(r"C:\Users\Ryan", 2), item(r"C:\Windows", 1), item(r"D:\Games", 1)];
        TREE.with_borrow_mut(|t| {
            *t = NavTree::default();
            for p in [r"C:\Users", r"C:\Users\Ryan", r"D:\Games"] { t.toggle(Path::new(p)); }
        });
        assert_eq!(open_rows(&items, None), [r"C:\Users", r"C:\Users\Ryan", r"D:\Games"].map(PathBuf::from));
        assert_eq!(open_rows(&items, Some(Path::new(r"C:\Users"))), [r"C:\Users", r"C:\Users\Ryan"].map(PathBuf::from));
        TREE.with_borrow_mut(|t| *t = NavTree::default());
    }

    #[test]
    fn expand_ancestors_marks_full_path_chain() {
        let mut tree = NavTree::default();
        let needed = tree.expand_ancestors(Path::new(r"C:\Users\Ryan\Projects"));
        assert_eq!(needed, vec![PathBuf::from(r"C:\"), PathBuf::from(r"C:\Users"), PathBuf::from(r"C:\Users\Ryan")]);
        assert!(tree.is_expanded(Path::new(r"C:\")));
        assert!(tree.is_expanded(Path::new(r"C:\Users")));
        assert!(tree.is_expanded(Path::new(r"C:\Users\Ryan")));
        assert!(!tree.is_expanded(Path::new(r"C:\Users\Ryan\Projects")));
    }

    #[test]
    fn stale_generation_scan_is_ignored() {
        let mut tree = NavTree::default();
        let root = Path::new(r"C:\");
        tree.toggle(root);
        tree.drop_scans();
        assert!(!tree.apply_children(0, &NavTree::norm_key(root), Some(vec![PathBuf::from(r"C:\Old")])));
        let mut rows = Vec::new();
        tree.append_children(root, 1, &mut rows);
        assert!(rows.is_empty());
    }
}
