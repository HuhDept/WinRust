//! The menu of an app in the Oxid Start: a pane of glass inside Start, which stays open behind it.
use super::*;
use crate::jump::{self, MenuIcon};
use std::sync::Arc;

pub(super) const ROW: i32 = 28;
const HEAD: i32 = 24;
const SEP: i32 = 9;
const PAD: i32 = 6;
const JUMPS: usize = 4; // recent files, and as many tasks

pub(super) enum Do {
    Caption,
    Open,
    Admin(admin::Launcher),
    Jump(String, String, #[allow(dead_code)] Arc<MenuIcon>), // the icon lives as long as the menu that draws it
    Pin,
    Dock,
    Desktop,
    Location,
    Copy,
    Properties,
    Uninstall,
    Pick(bool),         // which group to move to, or (true) which app to make a new one with
    Join(String),       // the group of this app, or a new one with it
    Out,
    Folder(usize, bool), // a group: open it, or (true) rename it
    Ungroup(usize),
}

pub(super) struct Menu {
    pub(super) path: String,
    pub(super) items: Vec<(MItem, Do)>,
    pub(super) at: (i32, i32), // its corner in Start, px
    pub(super) wide: bool,
    pub(super) from: (i32, i32), // the click it opened at
}
const POP: u8 = 1; // its place among the panes inside panels (liquid/pop)
thread_local! { static MENU: RefCell<Option<Menu>> = const { RefCell::new(None) }; }

pub(in crate::fly) fn is_open() -> bool { MENU.with_borrow(|m| m.is_some()) }

/// Closes the menu; whether there was one.
pub(in crate::fly) fn dismiss() -> bool {
    let was = MENU.take().is_some();
    if was {
        OVER.set(None);
    }
    was
}

/// The app at `path` is the one the menu is open for.
pub(in crate::fly) fn is_for(path: &str) -> bool { MENU.with_borrow(|m| m.as_ref().is_some_and(|m| m.path == path)) }

fn item_h(it: &MItem) -> i32 { if it.head { HEAD } else { ROW } }

fn height(items: &[(MItem, Do)]) -> i32 {
    2 * PAD + items.iter().map(|(it, _)| item_h(it) + if it.sep { SEP } else { 0 }).sum::<i32>()
}

fn width(wide: bool) -> i32 { if wide { 300 } else { 252 } }

/// Where a menu `w` x `h` goes: its corner at the pointer, turned to the other side where it would leave Start.
pub(super) fn place((x, y): (i32, i32), (w, h): (i32, i32), (pw, ph): (i32, i32), air: i32) -> (i32, i32) {
    let fit = |at: i32, size: i32, room: i32| if at + size + air <= room { at } else if at - size >= air { at - size } else { (room - size - air).max(air) };
    (fit(x, w, pw), fit(y, h, ph))
}

/// Recent files and tasks give way when the menu would be taller than Start.
fn fit(items: &mut Vec<(MItem, Do)>, room: i32) {
    while height(items) > room {
        let Some(i) = items.iter().rposition(|(_, d)| matches!(d, Do::Jump(..))) else { return };
        items.remove(i);
        // a caption with nothing under it goes too
        if matches!(items[i - 1].1, Do::Caption) && !matches!(items.get(i), Some((_, Do::Jump(..)))) {
            items.remove(i - 1);
        }
    }
}

/// Opens the menu of the app at `path` for a click at `x`, `y`.
pub(in crate::fly) unsafe fn show(hw: HWND, path: &str, x: i32, y: i32) {
    let items = match launch_drag::folder(path) { Some(i) => groups::own(i), None => items::of(path) };
    lay(hw, path, items, x, y);
}

/// Opens the menu with `items`.
unsafe fn lay(hw: HWND, path: &str, mut items: Vec<(MItem, Do)>, x: i32, y: i32) {
    let (w, h) = size(Kind::Start);
    fit(&mut items, h - 16);
    let wide = items.iter().any(|(it, d)| matches!(d, Do::Jump(..)) && it.label.chars().count() > 26);
    let at = place((x, y), (sc(width(wide)), sc(height(&items))), (sc(w), sc(h)), sc(8));
    MENU.set(Some(Menu { path: path.into(), items, at, wide, from: (x, y) }));
    OVER.set(None);
    drops::leave(drops::Mark::Pane);
    InvalidateRect(hw, null(), 0);
}

/// The menu's pane and its rows (not the captions), px.
pub(super) fn rows(m: &Menu) -> (RECT, Vec<(RECT, usize)>) {
    let (x, right) = (m.at.0, m.at.0 + sc(width(m.wide)));
    let mut y = PAD;
    let mut v = vec![];
    for (i, (it, _)) in m.items.iter().enumerate() {
        y += if it.sep { SEP } else { 0 };
        v.push((RECT { left: x + sc(PAD), top: m.at.1 + sc(y), right: right - sc(PAD), bottom: m.at.1 + sc(y + item_h(it)) }, i));
        y += item_h(it);
    }
    (RECT { left: x, top: m.at.1, right, bottom: m.at.1 + sc(y + PAD) }, v)
}

/// What is at `x`, `y` while the menu is open: a row of it. None: nothing else can be pressed then.
pub(in crate::fly) fn hit(x: i32, y: i32) -> Option<(RECT, Act)> {
    let inside = |r: &RECT| x >= r.left && x < r.right && y >= r.top && y < r.bottom;
    MENU.with_borrow(|m| {
        let m = m.as_ref()?;
        rows(m).1.into_iter().find(|(r, i)| inside(r) && !m.items[*i].0.head).map(|(r, i)| (r, Act::Ctx(i as u8)))
    })
}

/// The pointer is on the menu, its edge and captions included.
pub(in crate::fly) fn on_pane(x: i32, y: i32) -> bool {
    MENU.with_borrow(|m| m.as_ref().is_some_and(|m| { let r = rows(m).0; x >= r.left && x < r.right && y >= r.top && y < r.bottom }))
}

/// A key while the menu is open. False: the key goes on to Start (the menu is closed by then).
pub(in crate::fly) unsafe fn key(hw: HWND, msg: u32, k: u16) -> bool {
    if !is_open() {
        return false;
    }
    if msg != WM_KEYDOWN {
        // Enter runs the row here: its character would otherwise start the chosen app
        if k == 13 {
            match OVER.get() {
                Some(Act::Ctx(i)) => run(i as usize),
                _ => _ = dismiss(),
            }
        }
        InvalidateRect(hw, null(), 0);
        return true;
    }
    match k {
        VK_UP | VK_DOWN => {
            let rows: Vec<u8> = MENU.with_borrow(|m| m.iter().flat_map(|m| m.items.iter().enumerate()).filter(|(_, (it, _))| !it.head).map(|(i, _)| i as u8).collect());
            let now = if let Some(Act::Ctx(i)) = OVER.get() { rows.iter().position(|&r| r == i) } else { None };
            let n = rows.len();
            let to = match now {
                None => if k == VK_DOWN { 0 } else { n - 1 },
                Some(i) => if k == VK_DOWN { (i + 1) % n } else { (i + n - 1) % n },
            };
            OVER.set(Some(Act::Ctx(rows[to])));
        }
        VK_RETURN => {}
        VK_ESCAPE => _ = dismiss(),
        VK_SHIFT | VK_CONTROL | VK_MENU => {}
        _ => {
            dismiss();
            return false;
        }
    }
    InvalidateRect(hw, null(), 0);
    true
}

/// Does what row `i` says.
pub(in crate::fly) unsafe fn run(i: usize) {
    let Some(mut m) = MENU.take() else { return };
    OVER.set(None);
    if i < m.items.len() {
        let act = m.items.swap_remove(i).1;
        if let Do::Pick(new) = act {
            return lay(FH.get(), &m.path, groups::pick(&m.path, new), m.at.0, m.at.1);
        }
        items::run(act, &m.path);
    }
}

pub(super) fn with<R>(f: impl FnOnce(&Menu) -> R) -> Option<R> { MENU.with_borrow(|m| m.as_ref().map(f)) }

mod groups;
pub(crate) use groups::{folder_labels, take_out_label};
mod items;
mod paint;
pub(in crate::fly) use paint::paint;

#[cfg(test)]
mod tests {
    use super::*;

    fn jump() -> (MItem, Do) {
        (MItem::new("file"), Do::Jump(String::new(), String::new(), Arc::new(MenuIcon(0))))
    }

    #[test]
    fn the_menu_stays_inside_start() {
        let place = |x, y| place((x, y), (250, 400), (650, 600), 8);
        assert_eq!(place(100, 50), (100, 50));
        assert_eq!(place(600, 50), (350, 50));
        assert_eq!(place(600, 590), (350, 190));
        assert_eq!(place(100, 300), (100, 192)); // room on neither side of the pointer
    }

    #[test]
    fn a_short_start_keeps_every_action() {
        let mut v = vec![(MItem::new("open"), Do::Open), (MItem::head("recent"), Do::Caption), jump(), jump(), (MItem::head("tasks"), Do::Caption), jump(), (MItem::new("copy"), Do::Copy)];
        fit(&mut v, 1000);
        assert_eq!(v.len(), 7);
        fit(&mut v, 2 * PAD + 4 * ROW + HEAD);
        assert_eq!(v.len(), 5); // the tasks and their caption went
        fit(&mut v, 10);
        assert!(matches!(v[..], [(_, Do::Open), (_, Do::Copy)]));
    }

    #[test]
    fn rows_are_hit_where_they_are_drawn() {
        let items = vec![(MItem::new("a"), Do::Open), (MItem::head("b"), Do::Caption), (MItem::new("c").sep(), Do::Copy)];
        MENU.set(Some(Menu { path: "x".into(), items, at: (40, 60), wide: false, from: (40, 60) }));
        let (pane, rows) = with(rows).unwrap();
        for (r, i) in rows {
            let hit = hit(r.left + 1, (r.top + r.bottom) / 2).map(|h| h.1);
            assert!(hit == if i == 1 { None } else { Some(Act::Ctx(i as u8)) });
            assert!(r.top >= pane.top && r.bottom <= pane.bottom);
        }
        assert!(on_pane(pane.left, pane.top) && !on_pane(pane.right, pane.top));
        assert!(is_for("x") && dismiss() && !dismiss());
    }
}
