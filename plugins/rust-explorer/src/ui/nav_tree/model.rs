//! The folder tree without its window: which folders are open, what was read of each and the rows this makes. No Windows calls.
use super::super::nav_pins::NavItem;
use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::time::SystemTime;

/// A folder of the tree. `kids`: the folders in it by their names, None until they were read.
#[derive(Default)]
struct Node { open: bool, kids: Option<Vec<Kid>>, stamp: Stamp }

/// `leaf`: there is no folder in it, so its row has no arrow.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Kid { pub(crate) name: String, pub(crate) leaf: bool }

/// What tells one state of a folder from another: its time and whether hidden and system folders are shown. No time: always read again.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Stamp { pub(crate) time: Option<SystemTime>, pub(crate) hidden: bool, pub(crate) system: bool }

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Fold { Leaf, Closed, Open }

/// A row's place in the tree: 0 = a drive, whose row is there without the tree too.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Branch { pub(crate) depth: u16, pub(crate) fold: Fold }

/// The glyph of a folder of the tree.
pub(crate) const FOLDER_GLYPH: &str = "\u{E8B7}";

/// One name for a folder, however it is spelled.
pub(crate) fn key(path: &Path) -> String { path.to_string_lossy().trim_end_matches('\\').to_lowercase() }

/// `dir` is `path` or below it.
pub(crate) fn holds(path: &Path, dir: &Path) -> bool { key(dir).strip_prefix(&key(path)).is_some_and(|rest| rest.is_empty() || rest.starts_with('\\')) }

/// Whether `path` can hold `dir` (in lower case) as far as their ASCII beginnings tell. Every row is asked at every paint, so
/// nothing is allocated; what passes is compared properly.
pub(crate) fn near(path: &Path, dir: &str) -> bool {
    let mut pairs = path.as_os_str().as_encoded_bytes().iter().zip(dir.bytes()).take_while(|(a, b)| a.is_ascii() && b.is_ascii());
    path.as_os_str().len() <= dir.len() + 8 && pairs.all(|(a, b)| a.to_ascii_lowercase() == b)
}

/// The drive among the rows that `dir` is on.
pub(crate) fn root_of(rows: &[NavItem], dir: &Path) -> Option<PathBuf> {
    rows.iter().find(|it| it.tree.is_some_and(|b| b.depth == 0) && holds(&it.path, dir)).map(|it| it.path.clone())
}

fn below(it: &NavItem) -> bool { it.tree.is_some_and(|b| b.depth > 0) }

/// What a row is found by after the folders of the tree came or went: those by their path, the rest (headings have no path, and
/// a pin can be a favorite too) by their number, which the tree leaves alone.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Mark { Folder(String), Own(usize) }

pub(crate) fn mark(rows: &[NavItem], i: usize) -> Mark {
    if below(&rows[i]) { Mark::Folder(key(&rows[i].path)) } else { Mark::Own(rows[..i].iter().filter(|it| !below(it)).count()) }
}

pub(crate) fn marked(rows: &[NavItem], mark: &Mark) -> Option<usize> {
    match mark {
        Mark::Folder(k) => rows.iter().position(|it| below(it) && key(&it.path) == *k),
        Mark::Own(n) => rows.iter().enumerate().filter(|(_, it)| !below(it)).nth(*n).map(|(i, _)| i),
    }
}

#[derive(Default)]
pub(crate) struct Tree { nodes: HashMap<String, Node> }

impl Tree {
    pub(crate) fn is_open(&self, path: &Path) -> bool { self.nodes.get(&key(path)).is_some_and(|n| n.open) }

    /// Opens or closes a folder; true = its folders have to be read first. One that was open before shows what it had meanwhile.
    pub(crate) fn set_open(&mut self, path: &Path, open: bool) -> bool {
        let node = self.nodes.entry(key(path)).or_default();
        node.open = open;
        open && node.kids.is_none()
    }

    pub(crate) fn stamp(&self, path: &Path) -> Stamp { self.nodes.get(&key(path)).map(|n| n.stamp).unwrap_or_default() }

    /// Takes what was read of a folder (None: it could not be, so it closes). False = no row changes.
    pub(crate) fn take(&mut self, path: &Path, stamp: Stamp, kids: Option<Vec<Kid>>) -> bool {
        let Some(node) = self.nodes.get_mut(&key(path)) else { return false };
        node.stamp = stamp;
        let open = node.open && kids.as_ref().is_some_and(|k| !k.is_empty());
        if open == node.open && kids == node.kids { return false; }
        let shown = node.open;
        (node.open, node.kids) = (open, kids);
        shown || node.kids.as_ref().is_some_and(Vec::is_empty)
    }

    /// The folder on screen holds folders: its row has an arrow from now on. True = it had none.
    pub(crate) fn has_folders(&mut self, path: &Path) -> bool {
        let empty = self.nodes.get(&key(path)).is_some_and(|n| n.kids.as_ref().is_some_and(Vec::is_empty));
        if empty { self.nodes.remove(&key(path)); }
        let Some((parent, name)) = path.parent().zip(path.file_name()) else { return empty }; // a drive has no folder above it
        let name = name.to_string_lossy();
        let kid = self.nodes.get_mut(&key(parent)).and_then(|n| n.kids.as_mut()).and_then(|k| k.iter_mut().find(|k| k.name.eq_ignore_ascii_case(&name)));
        kid.is_some_and(|k| std::mem::replace(&mut k.leaf, false)) || empty
    }

    /// The folders of the rows that are open, to look whether they changed.
    pub(crate) fn open_rows(&self, rows: &[NavItem]) -> Vec<(PathBuf, Stamp)> {
        let open = rows.iter().filter(|r| r.tree.is_some_and(|b| b.fold == Fold::Open));
        open.map(|r| (r.path.clone(), self.stamp(&r.path))).collect()
    }

    /// Puts the folders of the open rows below them, in place of those that were there.
    pub(crate) fn weave(&self, rows: &mut Vec<NavItem>) {
        let old = std::mem::take(rows);
        for mut it in old {
            let Some(b) = it.tree else { rows.push(it); continue };
            if b.depth > 0 { continue; }
            let path = it.path.clone();
            it.tree = Some(Branch { depth: 0, fold: self.fold(&key(&path), false) });
            rows.push(it);
            self.add(&path, &key(&path), 1, rows);
        }
    }

    fn fold(&self, key: &str, leaf: bool) -> Fold {
        match self.nodes.get(key) {
            Some(n) if n.kids.as_ref().is_some_and(Vec::is_empty) => Fold::Leaf,
            Some(n) if n.open => Fold::Open,
            _ if leaf => Fold::Leaf,
            _ => Fold::Closed,
        }
    }

    fn add(&self, path: &Path, at: &str, depth: u16, rows: &mut Vec<NavItem>) {
        let Some(kids) = self.nodes.get(at).filter(|n| n.open).and_then(|n| n.kids.as_ref()) else { return };
        rows.reserve(kids.len());
        for kid in kids {
            let path = crate::exact::row_path(path, &kid.name);
            let at = key(&path);
            let fold = self.fold(&at, kid.leaf);
            rows.push(NavItem { title: kid.name.clone(), path: path.clone(), glyph: FOLDER_GLYPH, cap: None, sec: None, tree: Some(Branch { depth, fold }) });
            if fold == Fold::Open { self.add(&path, &at, depth + 1, rows); }
        }
    }

    /// Opens what leads to `dir` below the drive `root`; Some = a folder on the way that has to be read before it goes on: it was
    /// not yet, or what was read of it lacks the next folder, which may be new. `fresh`: those read on this way, by their keys.
    pub(crate) fn open_to(&mut self, root: &Path, dir: &Path, fresh: &HashSet<String>) -> Option<PathBuf> {
        let mut way: Vec<&Path> = dir.ancestors().skip(1).take_while(|p| key(p).len() >= key(root).len()).collect();
        way.reverse();
        way.push(dir);
        way.windows(2).find(|w| self.set_open(w[0], true) || !fresh.contains(&key(w[0])) && !self.lists(w[0], w[1])).map(|w| w[0].to_path_buf())
    }

    fn lists(&self, path: &Path, kid: &Path) -> bool {
        let (kids, kid) = (self.nodes.get(&key(path)).and_then(|n| n.kids.as_ref()), key(kid));
        kids.is_some_and(|k| k.iter().any(|k| key(&crate::exact::row_path(path, &k.name)) == kid))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn drive(root: &str) -> NavItem {
        NavItem { title: root.into(), path: root.into(), glyph: "", cap: Some((1, 2)), sec: None, tree: Some(Branch { depth: 0, fold: Fold::Closed }) }
    }
    fn kids(names: &[&str]) -> Option<Vec<Kid>> { Some(names.iter().map(|n| Kid { name: n.to_string(), leaf: n.starts_with('_') }).collect()) }
    fn shown(tree: &Tree) -> Vec<(String, u16, Fold)> {
        let mut rows = vec![drive(r"C:\"), drive(r"D:\")];
        tree.weave(&mut rows);
        let once = rows.len();
        tree.weave(&mut rows);
        assert_eq!(rows.len(), once, "the rows of before are replaced, not kept");
        rows.into_iter().map(|r| (r.path.to_string_lossy().into_owned(), r.tree.unwrap().depth, r.tree.unwrap().fold)).collect()
    }
    fn row(p: &str, depth: u16, fold: Fold) -> (String, u16, Fold) { (p.into(), depth, fold) }

    #[test]
    fn folders_stand_below_their_folder_and_come_back_as_they_were() {
        let (c, d) = (row(r"C:\", 0, Fold::Open), row(r"D:\", 0, Fold::Closed));
        let mut t = Tree::default();
        assert_eq!(shown(&t), [row(r"C:\", 0, Fold::Closed), d.clone()]);
        assert!(t.set_open(Path::new(r"C:\"), true), "not read yet");
        assert_eq!(shown(&t), [c.clone(), d.clone()]);
        assert!(t.take(Path::new(r"C:\"), Stamp::default(), kids(&["Users", "_Empty"])));
        t.set_open(Path::new(r"c:\users"), true);
        t.take(Path::new(r"C:\Users"), Stamp::default(), kids(&["me"]));
        let all = [c, row(r"C:\Users", 1, Fold::Open), row(r"C:\Users\me", 2, Fold::Closed), row(r"C:\_Empty", 1, Fold::Leaf), d.clone()];
        assert_eq!(shown(&t), all);
        t.set_open(Path::new(r"C:\"), false);
        assert_eq!(shown(&t), [row(r"C:\", 0, Fold::Closed), d]);
        assert!(!t.set_open(Path::new(r"C:\"), true), "its folders are still known");
        assert_eq!(shown(&t), all);
    }

    #[test]
    fn a_folder_without_folders_loses_its_arrow_until_it_gets_one() {
        let (mut t, c, a) = (Tree::default(), Path::new(r"C:\"), Path::new(r"C:\a"));
        t.set_open(c, true);
        t.take(c, Stamp::default(), kids(&["a"]));
        t.set_open(a, true);
        assert!(t.take(a, Stamp::default(), kids(&[])));
        assert_eq!(shown(&t)[1], row(r"C:\a", 1, Fold::Leaf));
        t.take(c, Stamp::default(), Some(vec![Kid { name: "a".into(), leaf: true }]));
        assert!(t.has_folders(Path::new(r"C:\A")));
        assert!(!t.has_folders(a));
        assert_eq!(shown(&t)[1], row(r"C:\a", 1, Fold::Closed));
    }

    #[test]
    fn an_empty_drive_gets_its_arrow_back() {
        let (mut t, c) = (Tree::default(), Path::new(r"C:\"));
        assert!(!t.has_folders(c), "it has its arrow");
        t.set_open(c, true);
        t.take(c, Stamp::default(), kids(&[]));
        assert_eq!(shown(&t)[0], row(r"C:\", 0, Fold::Leaf));
        assert!(t.has_folders(c));
        assert_eq!(shown(&t)[0], row(r"C:\", 0, Fold::Closed));
        assert!(t.set_open(c, true), "it is read again");
    }

    #[test]
    fn a_folder_holds_itself_and_what_is_below() {
        for (path, dir, yes) in [(r"C:\", r"C:\Users\me", true), (r"c:\users", r"C:\Users\me", true), (r"C:\Users\me", r"C:\Users\me", true),
            (r"C:\Use", r"C:\Users\me", false), (r"C:\Users\me\x", r"C:\Users\me", false), (r"D:\", r"C:\Users", false)] {
            assert_eq!(holds(Path::new(path), Path::new(dir)), yes, "{path} {dir}");
            assert!(!yes || near(Path::new(path), &dir.to_lowercase()), "{path} {dir}");
        }
        assert!(near(Path::new("C:\\\u{130}x"), &"C:\\\u{130}x\\a".to_lowercase()), "a letter that is longer in lower case");
        assert!(!near(Path::new(r"C:\Windows"), r"c:\users\me") && !near(Path::new(r"D:\"), r"c:\users"));
    }

    #[test]
    fn a_folder_that_cannot_be_read_closes() {
        let (mut t, c) = (Tree::default(), Path::new(r"C:\"));
        t.set_open(c, true);
        assert!(t.take(c, Stamp::default(), None));
        assert!(!t.is_open(c));
        assert!(!t.take(Path::new(r"X:\"), Stamp::default(), kids(&["a"])), "nobody asked for it");
    }

    #[test]
    fn the_same_folders_again_change_no_row() {
        let (mut t, c) = (Tree::default(), Path::new(r"C:\"));
        t.set_open(c, true);
        assert!(t.take(c, Stamp::default(), kids(&["a"])));
        assert!(!t.take(c, Stamp { hidden: true, ..Stamp::default() }, kids(&["a"])));
        assert!(t.stamp(c).hidden, "but the time is the new one");
    }

    #[test]
    fn the_way_to_a_folder_is_read_step_by_step() {
        let (mut t, c, none) = (Tree::default(), Path::new(r"C:\"), HashSet::new());
        let dir = Path::new(r"C:\Users\me\Documents");
        assert_eq!(t.open_to(c, dir, &none).as_deref(), Some(c));
        t.take(c, Stamp::default(), kids(&["Users"]));
        assert_eq!(t.open_to(c, dir, &none).as_deref(), Some(Path::new(r"C:\Users")));
        t.take(Path::new(r"C:\Users"), Stamp::default(), kids(&["me"]));
        assert_eq!(t.open_to(c, dir, &none).as_deref(), Some(Path::new(r"C:\Users\me")));
        t.take(Path::new(r"C:\Users\me"), Stamp::default(), kids(&["Documents"]));
        assert_eq!(t.open_to(c, dir, &none), None);
        assert!(!t.is_open(dir), "the folder itself stays as it is");
        assert_eq!(t.open_to(c, c, &none), None, "a drive has nothing above it");
    }

    #[test]
    fn a_folder_that_came_later_is_found_on_the_way() {
        for (before, name) in [(kids(&["old"]), "a folder with others"), (kids(&[]), "a folder that was empty")] {
            let (mut t, c, a) = (Tree::default(), Path::new(r"C:\"), Path::new(r"C:\a"));
            let (dir, mut fresh) = (Path::new(r"c:\A\new"), HashSet::new());
            t.set_open(c, true);
            t.take(c, Stamp::default(), kids(&["a"]));
            t.set_open(a, true);
            t.take(a, Stamp::default(), before.clone());
            assert_eq!(t.open_to(c, dir, &fresh).map(|p| key(&p)), Some(key(a)), "{name}: read again");
            fresh.insert(key(a));
            t.take(a, Stamp::default(), kids(&["new"]));
            assert_eq!(t.open_to(c, dir, &fresh), None);
            assert!(shown(&t).contains(&row(r"C:\a\new", 2, Fold::Closed)), "{name}");
            t.take(a, Stamp::default(), before);
            assert_eq!(t.open_to(c, dir, &fresh), None, "{name}: a folder that is not shown is not asked for forever");
        }
    }

    #[test]
    fn the_drive_is_found_however_the_folder_is_spelled() {
        let rows = [drive(r"C:\"), drive(r"D:\")];
        assert_eq!(root_of(&rows, Path::new(r"d:\music")).as_deref(), Some(Path::new(r"D:\")));
        assert_eq!(root_of(&rows, Path::new(r"d:\")).as_deref(), Some(Path::new(r"D:\")));
        assert_eq!(root_of(&rows, Path::new(r"E:\music")), None);
    }

    #[test]
    fn a_row_is_found_again_after_folders_came_above_it() {
        let own = |path: &str| NavItem { title: String::new(), path: path.into(), glyph: "", cap: None, sec: None, tree: None };
        let mut rows = vec![own(""), own(r"C:\a"), own(""), own(r"C:\a"), own(""), drive(r"C:\"), drive(r"D:\"), own("")];
        let marks: Vec<_> = (0..rows.len()).map(|i| mark(&rows, i)).collect();
        let (mut t, c) = (Tree::default(), Path::new(r"C:\"));
        t.set_open(c, true);
        t.take(c, Stamp::default(), kids(&["a", "b"]));
        t.weave(&mut rows);
        assert_eq!(marks.iter().map(|m| marked(&rows, m).unwrap()).collect::<Vec<_>>(), [0, 1, 2, 3, 4, 5, 8, 9]);
        assert_eq!(marked(&rows, &mark(&rows, 7)), Some(7), "a folder of the tree");
        assert_eq!(marked(&rows, &Mark::Folder(key(Path::new(r"C:\gone")))), None);
    }
}
