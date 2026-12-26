#![allow(unsafe_op_in_unsafe_fn)]
//! The folder tree of the left pane: the arrow of a drive opens its folders below it, theirs open in the same way
//! (window menu: "Folder tree" and "Expand to open folder", both off by default).
//!
//! It costs nothing until a drive is opened. A folder is read when it is opened and on a worker (`read.rs`), the pane paints only
//! the rows on screen, and open folders are looked at again when the list shows a folder or the window comes to the front.
//! `model.rs` has the logic without the window.
use super::*;
use super::nav_pins::NAV;
mod model;
mod read;
pub(crate) use model::{Branch, Fold, near};
use model::{Tree, holds, key, mark, marked, root_of};
pub(crate) use read::TreeMsg;
use std::collections::HashMap;
use std::sync::OnceLock;

const ON_FILE: &str = "nav-tree";
const FOLLOW_FILE: &str = "nav-tree-follow";
const STEP: i32 = 14; // DIP a level is moved to the right
const ARROW_W: i32 = 18; // DIP from where a row starts: a click there folds

static SHOWN: OnceLock<AtomicBool> = OnceLock::new();
static FOLLOWS: OnceLock<AtomicBool> = OnceLock::new();
thread_local! {
    static TREE: RefCell<Tree> = RefCell::new(Tree::default());
    static GOAL: RefCell<Option<Goal>> = const { RefCell::new(None) };
}

/// The folder the tree is being opened to, and what was asked for on the way: true once it was answered.
struct Goal { dir: PathBuf, asked: HashMap<String, bool> }

fn marker(name: &str) -> PathBuf { mixed_marker().with_file_name(name) }
fn shown() -> &'static AtomicBool { SHOWN.get_or_init(|| AtomicBool::new(marker(ON_FILE).exists())) }
fn follows() -> &'static AtomicBool { FOLLOWS.get_or_init(|| AtomicBool::new(marker(FOLLOW_FILE).exists())) }
/// The drives of the left pane have arrows.
pub(crate) fn on() -> bool { shown().load(Relaxed) }
/// The tree opens down to the folder on screen.
pub(crate) fn follow() -> bool { follows().load(Relaxed) }

fn keep(p: &Path, there: bool) {
    if there {
        let _ = fs::create_dir_all(p.parent().unwrap_or(p));
        let _ = fs::write(p, "1");
    } else {
        let _ = fs::remove_file(p);
    }
}

/// Turns a switch over and remembers it in its marker file.
fn flip_switch(switch: &AtomicBool, p: &Path) { keep(p, !switch.fetch_xor(true, Relaxed)); }

pub(crate) fn toggle() {
    flip_switch(shown(), &marker(ON_FILE));
    GOAL.set(None);
    nav_refresh();
    if on() && follow() { reveal(&cur_dir()); }
}

pub(crate) fn toggle_follow() {
    flip_switch(follows(), &marker(FOLLOW_FILE));
    GOAL.set(None);
    nav_dirty(); // which row is marked as the folder on screen depends on it
    if on() && follow() { reveal(&cur_dir()); }
}

pub(crate) fn label() -> &'static str {
    t!("Дерево папок", "Folder tree", ar: "شجرة المجلدات", ja: "フォルダー ツリー", pt: "Árvore de pastas", zh: "文件夹树", cs: "Strom složek", es: "Árbol de carpetas", de: "Ordnerstruktur", fr: "Arborescence des dossiers", tr: "Klasör ağacı", tw: "資料夾樹狀結構", ko: "폴더 트리", uk: "Дерево тек", pl: "Drzewo folderów")
}

pub(crate) fn follow_label() -> &'static str {
    t!("Разворачивать до открытой папки", "Expand to open folder", ar: "التوسيع إلى المجلد المفتوح", ja: "開いているフォルダーまで展開", pt: "Expandir até a pasta aberta", zh: "展开到打开的文件夹", cs: "Rozbalit k otevřené složce", es: "Expandir a la carpeta abierta", de: "Erweitern, um Ordner zu öffnen", fr: "Développer jusqu’au dossier ouvert", tr: "Açık klasöre kadar genişlet", tw: "展開到開啟的資料夾", ko: "열린 폴더까지 확장", uk: "Розгортати до відкритої теки", pl: "Rozwijaj do otwartego folderu")
}

/// A drive's place in the tree, None while it is switched off.
pub(crate) fn drive() -> Option<Branch> { on().then_some(Branch { depth: 0, fold: Fold::Closed }) }

/// The pane was filled anew: the open folders go back below their drives.
pub(crate) fn weave(rows: &mut Vec<NavItem>) { TREE.with_borrow(|t| t.weave(rows)); }

/// A row below a drive, not the drive itself.
pub(crate) fn below(it: &NavItem) -> bool { it.tree.is_some_and(|b| b.depth > 0) }

/// How far a row is moved to the right (px): a whole step a level, but its name keeps room in a narrow pane.
pub(crate) fn inset(it: &NavItem, width: i32) -> i32 {
    it.tree.map_or(0, |b| (sc(STEP) * i32::from(b.depth)).min((width - sc(130)).max(0)))
}

/// The arrow before a row's icon; `left` is where the row starts.
pub(crate) unsafe fn paint_arrow(dc: HDC, it: &NavItem, left: i32, line: &RECT) {
    let glyph = match it.tree.map(|b| b.fold) { Some(Fold::Open) => "\u{E70D}", Some(Fold::Closed) => "\u{E76C}", _ => return };
    SelectObject(dc, kept_font(9, 400, winrust_common::style::icon_face()) as HFONT);
    text(dc, glyph, rc(left + sc(3), line.top, left + sc(ARROW_W), line.bottom), pal().dim, DT_CENTER);
}

unsafe fn pane() -> (HWND, RECT) {
    let (h, mut cr) = (NAVWND.get() as HWND, RECT::default());
    GetClientRect(h, &mut cr);
    (h, cr)
}

/// A folder of a drive that is no network share: it can be looked at without waiting for another computer.
fn local(path: &Path) -> bool { path.to_string_lossy().bytes().next().is_some_and(known_local_drive) }

/// (x, y from the row's top) is on the arrow of a row moved to the right by `inset`. What is left of it belongs to the row, and
/// what is below its title line (`line` high) too: a drive has its usage bar there.
fn on_arrow(x: i32, y: i32, inset: i32, line: i32) -> bool { (0..sc(ARROW_W)).contains(&(x - sc(8) - inset)) && (0..line).contains(&y) }

/// Row `i` was clicked. The message has its path, not its number: rows can come and go before it arrives.
pub(crate) unsafe fn clicked(h: HWND, i: usize, tab: bool) {
    if let Some(path) = nav_path(i) { let _ = wm::TREE.post(GetParent(h) as isize, TreeMsg::Row { path, tab }); }
}

/// A press at (x, y): true = it was on the tree and is done. The arrow folds, the rest of a folder's row opens the folder.
pub(crate) unsafe fn press(h: HWND, x: i32, y: i32) -> bool {
    let Some(i) = nav_row_at(y) else { return false };
    let cr = pane().1;
    let row = NAV.with_borrow(|n| pane_rows(n, cr.bottom, NAVSCROLL.get()).find(|(at, _, _)| *at == i).and_then(|(_, it, top)| {
        let line = sc(compact::cur().nav_row).min(nav_h(it)); // as in paint_nav
        Some((it.path.clone(), it.tree?, on_arrow(x, y - top, inset(it, cr.right), line)))
    }));
    let Some((path, branch, arrow)) = row else { return false };
    if arrow && branch.fold != Fold::Leaf {
        flip(h, path, branch.fold == Fold::Closed);
        return true;
    }
    if branch.depth == 0 { return false; } // a drive opens as it does without the tree
    PRESS.set((NAV_HOT_KEY + i as i32, now()));
    InvalidateRect(h, ptr::null(), 0);
    let _ = wm::TREE.post(GetParent(h) as isize, TreeMsg::Open(path)); // by its path, as in `clicked`
    true
}

unsafe fn flip(h: HWND, path: PathBuf, open: bool) {
    GOAL.set(None); // the user takes over
    let unread = TREE.with_borrow_mut(|t| t.set_open(&path, open));
    relay(Some(&path), open);
    if unread {
        let probe = local(&path);
        read::ask(GetParent(h), path, probe);
    } else if open { look(); }
}

/// Lays out the rows again. The row of `anchor` stays where it is, or else the first one on screen; `fit`: what is below `anchor`
/// comes into view as far as there is room.
unsafe fn relay(anchor: Option<&Path>, fit: bool) {
    let (h, cr) = pane();
    let anchor = anchor.map(key);
    let (at, top) = NAV.with_borrow(|n| {
        let rows = || pane_rows(n, cr.bottom, NAVSCROLL.get());
        rows().find(|(_, it, _)| anchor.is_some() && it.tree.is_some() && Some(key(&it.path)) == anchor).or_else(|| rows().next())
            .map_or((None, 0), |(i, _, y)| (Some(mark(n, i)), y))
    });
    cancel_nav_drag();
    NAV.with_borrow_mut(weave);
    let scroll = NAV.with_borrow(|n| {
        let i = marked(n, at.as_ref()?)?;
        let mut y = sc(8);
        let mut rows = n.iter().map(|it| { let top = y; y += nav_h(it); (top, it) });
        let (from, it) = rows.by_ref().nth(i)?;
        let mut scroll = from - top;
        if fit && let Some(depth) = it.tree.map(|b| b.depth) {
            let end = rows.take_while(|(_, it)| it.tree.is_some_and(|b| b.depth > depth)).last().map_or(0, |(top, it)| top + nav_h(it));
            scroll = scroll.max((end + sc(8) - cr.bottom).min(from - sc(8)));
        }
        Some(scroll)
    });
    // while no folder is open the drives can be docked to the bottom of the pane: their rows stay where they are then
    if NAV.with_borrow(|n| docked_drives(n, cr.bottom, NAVSCROLL.get()).is_none()) { NAVSCROLL.set(nav_clamp(scroll.unwrap_or(NAVSCROLL.get()), 0, nav_content(), cr.bottom)); }
    let mut pt = POINT::default();
    if NAVHOT.get() >= 0 && GetCursorPos(&mut pt) != 0 && ScreenToClient(h, &mut pt) != 0 { NAVHOT.set(nav_row_at(pt.y).map_or(-1, |i| i as i32)); }
    nav_dirty();
}

/// A message of a worker or of a press; `h` is the main window.
pub(crate) unsafe fn message(h: HWND, m: TreeMsg) {
    let a = match m {
        // `go`, not `open_path`: a file that took the name of a folder since the last look must not be started
        TreeMsg::Open(path) => return go(h, path),
        TreeMsg::Row { path, tab } => return pane_row(h, path, tab),
        TreeMsg::Read(a) => a,
    };
    if a.kids.is_none() && GOAL.with_borrow(|g| g.as_ref().is_some_and(|g| holds(&a.path, &g.dir))) { GOAL.set(None); } // no way through
    if a.asked { GOAL.with_borrow_mut(|g| if let Some(done) = g.as_mut().and_then(|g| g.asked.get_mut(&key(&a.path))) { *done = true; }); }
    let first = a.asked && TREE.with_borrow(|t| t.is_open(&a.path));
    if TREE.with_borrow_mut(|t| t.take(&a.path, a.stamp, a.kids)) && on() { relay(first.then_some(&a.path), first && GOAL.with_borrow(Option::is_none)); }
    if GOAL.with_borrow(Option::is_some) { advance(h); }
}

/// The list shows `dir`: folders that changed are read again, and the tree opens down to it when that is switched on.
pub(crate) fn arrived(dir: &Path, folders: bool, moved: bool) {
    if NAVWND.get() == 0 || !on() { return; }
    if folders && TREE.with_borrow_mut(|t| t.has_folders(dir)) { unsafe { relay(None, false) }; }
    look();
    if moved && follow() { reveal(dir); }
}

/// Reads the open folders on local disks again if they changed.
pub(crate) fn look() {
    if NAVWND.get() == 0 || !on() { return; }
    let mut open = NAV.with_borrow(|n| TREE.with_borrow(|t| t.open_rows(n)));
    open.retain(|(p, _)| local(p));
    read::look(unsafe { GetParent(NAVWND.get() as HWND) }, open);
}

fn reveal(dir: &Path) {
    if !dir.is_absolute() { return; } // a place without a folder: This PC, the network
    GOAL.set(Some(Goal { dir: dir.into(), asked: HashMap::new() }));
    unsafe { advance(GetParent(NAVWND.get() as HWND)) };
}

/// Opens the next folders on the way to the goal; at the goal its row is brought into view.
unsafe fn advance(h: HWND) {
    let way = GOAL.with_borrow(|g| g.as_ref().map(|g| (g.dir.clone(), g.asked.iter().filter(|(_, done)| **done).map(|(k, _)| k.clone()).collect())));
    let Some((dir, fresh)) = way else { return };
    let Some(root) = NAV.with_borrow(|n| root_of(n, &dir)) else { GOAL.set(None); return };
    if let Some(next) = TREE.with_borrow_mut(|t| t.open_to(&root, &dir, &fresh)) {
        let waiting = GOAL.with_borrow_mut(|g| g.as_mut().is_some_and(|g| g.asked.insert(key(&next), false).is_some()));
        if waiting { return; } // its answer is on the way
        let probe = local(&next);
        return read::ask(h, next, probe);
    }
    GOAL.set(None);
    relay(None, false);
    look(); // folders that were open before show what they had then
    let (cr, dir) = (pane().1, key(&dir));
    let place = NAV.with_borrow(|n| {
        let mut y = sc(8);
        n.iter().find_map(|it| { let top = y; y += nav_h(it); (it.tree.is_some() && key(&it.path) == dir).then_some((top, y)) })
    });
    let docked = NAV.with_borrow(|n| docked_drives(n, cr.bottom, NAVSCROLL.get()).is_some());
    let Some((top, end)) = place.filter(|_| !docked) else { return };
    let s = NAVSCROLL.get();
    if top < s || end > s + cr.bottom { NAVSCROLL.set(nav_clamp(top - cr.bottom / 3, 0, nav_content(), cr.bottom)); nav_dirty(); }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_switches_are_kept() {
        let tmp = env::temp_dir().join(format!("winrust-nav-tree-test-{}", std::process::id()));
        let _ = fs::remove_dir_all(&tmp);
        for name in [ON_FILE, FOLLOW_FILE] {
            let (p, switch) = (tmp.join(name), AtomicBool::new(false));
            assert!(!p.exists(), "off when missing");
            for on in [true, false] {
                flip_switch(&switch, &p);
                assert_eq!((switch.load(Relaxed), p.exists()), (on, on), "{name}");
            }
        }
        let _ = fs::remove_dir_all(&tmp);
    }

    #[test]
    fn only_the_arrow_folds() {
        let (line, at) = (sc(34), |x| on_arrow(x, sc(33), sc(28), sc(34)));
        assert!(!at(0) && !at(sc(8)) && !at(sc(8) + sc(28) - 1), "the indentation is part of the row");
        assert!(at(sc(8) + sc(28)) && at(sc(8) + sc(28) + sc(ARROW_W) - 1));
        assert!(!at(sc(8) + sc(28) + sc(ARROW_W)));
        assert!(!on_arrow(sc(8), line, 0, line) && !on_arrow(sc(8), -1, 0, line), "nor does the usage bar of a drive");
    }
}
