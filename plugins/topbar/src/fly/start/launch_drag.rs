//! Dragging in the Launchpad: a tile onto another makes a group of the two, onto a group adds it there, beside one of the
//! pinned puts it there. The pinned make room at once; nothing is saved before the button comes up.
use super::*;
use crate::start_pins::{DropAction, PinLayout, StartItem, classify_drop};
use launchpad::{ICON, scroll, tiles};

/// The path of a pinned group's tile in the app list: this and its place among the pins.
pub(in crate::fly) const FOLDER: &str = "pins:";
const EDGE_MS: u64 = 260; // held at the list's end, it scrolls a row this often

struct Drag {
    app: String,       // its path, or a group's tile
    grab: (i32, i32),  // where in its tile it was taken
    cur: (i32, i32),
    before: PinLayout, // what giving up brings back
    unsaved: bool,     // `before` is not what the file has
    onto: Option<(String, u64)>, // the tile it would join, and since when
    mark: Option<usize>, // an app that is not pinned: the pin it would stand before
    stepped: u64,
}
thread_local! {
    static DOWN: Cell<Option<(i32, i32)>> = const { Cell::new(None) }; // a tile was pressed here
    static DRAG: RefCell<Option<Drag>> = const { RefCell::new(None) };
}

/// The place among the pins of the group whose tile has this `path`.
pub(in crate::fly) fn folder(path: &str) -> Option<usize> { path.strip_prefix(FOLDER)?.parse().ok() }

/// The name and the apps of the pinned group `i`.
pub(in crate::fly) fn group(i: usize) -> Option<(String, Vec<String>)> {
    match lock_pins().items.get(i) {
        Some(StartItem::Group { name, apps }) => Some((name.clone(), apps.clone())),
        _ => None,
    }
}

/// The pins as the Launchpad lists them: a path each, and a group's name.
pub(super) fn leading() -> Vec<(String, Option<String>)> {
    lock_pins().items.iter().enumerate().filter_map(|(i, it)| match it {
        StartItem::App(p) => favorites::pin_alive(p).then(|| (p.clone(), None)),
        StartItem::Group { name, apps } => apps.iter().any(|p| favorites::pin_alive(p)).then(|| (format!("{FOLDER}{i}"), Some(name.clone()))),
    }).collect()
}

/// Opens the pinned group `g`, growing out of tile `i`.
pub(in crate::fly) unsafe fn open_folder(i: usize, g: usize) {
    let (w, h) = size(Kind::Start);
    let from = tiles(w).into_iter().find(|t| t.1 == i).map_or(r(w / 2 - 24, h / 2 - 24, w / 2 + 24, h / 2 + 24), |t| icon_at(t.0));
    OVER.set(None);
    open_pin_group_at(g, from);
    InvalidateRect(FH.get(), null(), 0);
}

/// Where the icon is in the tile `rc`.
fn icon_at(rc: RECT) -> RECT {
    let (x, y, s) = ((rc.left + rc.right - sc(ICON)) / 2, rc.top + sc(9), sc(ICON));
    RECT { left: x, top: y, right: x + s, bottom: y + s }
}

pub(in crate::fly) fn on() -> bool { DRAG.with_borrow(|d| d.is_some()) }

/// What the painters ask for: the dragged tile's path, the one it would join and since when, and the pin it would go before.
pub(in crate::fly) fn state() -> Option<(String, Option<(String, u64)>, Option<usize>)> {
    DRAG.with_borrow(|d| d.as_ref().map(|d| (d.app.clone(), d.onto.clone(), d.mark)))
}

/// Where the tile in hand is: its top left corner.
pub(in crate::fly) fn hand() -> Option<(i32, i32)> {
    DRAG.with_borrow(|d| d.as_ref().map(|d| (d.cur.0 - d.grab.0, d.cur.1 - d.grab.1)))
}

/// A tile was pressed at `x`, `y`: from there it may be dragged.
pub(in crate::fly) fn press(a: Act, x: i32, y: i32) {
    let can = matches!(a, Act::App(_)) && launchpad::on() && QUERY.with_borrow(|q| q.is_empty());
    DOWN.set(can.then_some((x, y)));
}

fn path_at(i: usize) -> Option<(String, bool)> {
    let ai = *filtered().get(i)?;
    lock_apps().get(ai).map(|a| (a.path_str.clone(), a.loose))
}

/// A folder of the Start menu, or a file only a search found: no tile to group.
fn fixed(path: &str, loose: bool) -> bool { loose || path.starts_with(GROUP) }

/// The place of a tile among the pins, when it stands there on its own.
fn place_of(path: &str) -> Option<usize> {
    folder(path).or_else(|| lock_pins().find(path).filter(|f| f.1.is_none()).map(|f| f.0))
}

/// The pointer moved. True while a tile is in hand.
pub(in crate::fly) unsafe fn moved(hw: HWND, wp: WPARAM, x: i32, y: i32) -> bool {
    let held = wp & 1 != 0; // MK_LBUTTON
    if on() {
        if held { track(x, y); } else { finish(hw); }
        InvalidateRect(hw, null(), 0);
        return true;
    }
    let Some(down) = DOWN.get() else { return false };
    if !held || !hold::any() {
        DOWN.set(None);
        return false;
    }
    if !drag_crossed(down, (x, y)) {
        return false;
    }
    DOWN.set(None);
    let (w, _) = size(Kind::Start);
    let hit = tiles(w).into_iter().find(|(rc, _)| inside(rc, down));
    let Some((rc, (app, loose))) = hit.and_then(|(rc, i)| Some((rc, path_at(i)?))) else { return false };
    if fixed(&app, loose) {
        return false;
    }
    begin(app, (down.0 - rc.left, down.1 - rc.top), lock_pins().clone(), false);
    track(x, y);
    InvalidateRect(hw, null(), 0);
    true
}

fn begin(app: String, grab: (i32, i32), before: PinLayout, unsaved: bool) {
    hold::cancel(); // no click any more
    OVER.set(None);
    clear_tile_glide();
    DRAG.set(Some(Drag { app, grab, cur: (0, 0), before, unsaved, onto: None, mark: None, stepped: unsafe { now_ms() } }));
}

/// An app dragged out of its open group: the group closes, and the app is in hand over the Launchpad.
pub(in crate::fly) unsafe fn lift_out(hw: HWND, d: PinDrag, x: i32, y: i32) -> bool {
    if is_on() {
        return lift_to_dock(d, x, y);
    }
    let PinDragSrc::Member { group: g, member } = d.src else { return false };
    let Some((_, apps)) = group(g) else { return false };
    let (w, h) = size(Kind::Start);
    if !launchpad::on() || !d.active || member >= apps.len() || inside(&group_card_rect(w, h, apps.len()), (x, y)) {
        return false;
    }
    let before = lock_pins().clone();
    lock_pins().ungroup_item(g, member, None);
    changed();
    close_pin_group(hw, true);
    begin(apps[member].clone(), (sc(w / 12), sc(33)), before, d.dirty);
    PIN_DRAG.set(None);
    if GetCapture() != hw { SetCapture(hw); } // taken twice, the window is told that it lost it, and gives up the drag
    track(x, y);
    InvalidateRect(hw, null(), 0);
    true
}

fn inside(rc: &RECT, (x, y): (i32, i32)) -> bool { x >= rc.left && x < rc.right && y >= rc.top && y < rc.bottom }

fn changed() { PINNED_GEN.set(PINNED_GEN.get().wrapping_add(1)); }

/// What the glide of a pinned tile goes by.
pub(in crate::fly) fn glide_key(path: &str) -> String {
    folder(path).and_then(|i| lock_pins().items.get(i).map(pin_item_glide_key)).unwrap_or_else(|| pin_item_glide_key(&StartItem::App(path.into())))
}

/// The pinned tiles in view: the glide's key and the corner of each.
fn slots() -> Vec<(String, i32, i32)> {
    let places = tiles(size(Kind::Start).0);
    let n = SEG.get().at;
    places.into_iter().filter(|t| t.1 < n).filter_map(|(rc, i)| Some((glide_key(&path_at(i)?.0), rc.left, rc.top))).collect()
}

/// Changes the pins; the tiles glide to their new places. `hand`: where the one in hand comes from, when it lands.
fn shift(change: impl FnOnce(&mut PinLayout) -> bool, own: &str, hand: Option<(i32, i32)>) -> bool {
    let now = std::time::Instant::now();
    let mut old: Vec<(String, f32, f32)> = slots().into_iter().map(|(k, x, y)| { let g = tile_glide_current(&k, now); (k, x as f32 + g.0, y as f32 + g.1) }).collect();
    let own = glide_key(own);
    if !change(&mut lock_pins()) {
        return false;
    }
    changed();
    if winrust_common::motion::enabled() {
        old.retain(|o| o.0 != own);
        old.extend(hand.map(|(x, y)| (own, x as f32, y as f32)));
        seed_tile_glide(&old, slots().into_iter(), now);
    }
    true
}

/// The tile in hand is at `x`, `y`: what is under it makes room, or lights up as the one it would join.
fn track(x: i32, y: i32) {
    let Some(app) = DRAG.with_borrow_mut(|d| d.as_mut().map(|d| { d.cur = (x, y); d.app.clone() })) else { return };
    let whole = folder(&app).is_some();
    let (mut onto, mut mark) = (None, None);
    let hit = tiles(size(Kind::Start).0).into_iter().find(|(rc, _)| inside(rc, (x, y)));
    if let Some((rc, i, (path, loose))) = hit.and_then(|(rc, i)| Some((rc, i, path_at(i)?))).filter(|t| t.2.0 != app) {
        let (mine, cell) = (place_of(&app), rc.right - rc.left);
        match place_of(&path).filter(|_| i < SEG.get().at) {
            Some(to) => match classify_drop(whole, mine.unwrap_or(usize::MAX), to, x - rc.left, cell) {
                DropAction::StackOn(_) => onto = Some(path),
                DropAction::Reorder(at) => match mine {
                    Some(from) => {
                        if shift(|l| l.reorder_top(from, at), &app, None) && whole {
                            DRAG.with_borrow_mut(|d| if let Some(d) = d { d.app = format!("{FOLDER}{at}") });
                        }
                    }
                    None => mark = Some(at),
                },
            },
            // the recent ones and the list A to Z keep their order: only onto one of them
            None if !whole && !fixed(&path, loose) && matches!(classify_drop(false, 0, 1, x - rc.left, cell), DropAction::StackOn(_)) => onto = Some(path),
            None => {}
        }
    }
    DRAG.with_borrow_mut(|d| if let Some(d) = d {
        d.mark = mark;
        if d.onto.as_ref().map(|o| &o.0) != onto.as_ref() {
            d.onto = onto.map(|p| (p, unsafe { now_ms() }));
        }
    });
}

/// Before each frame: the list goes on under a tile held at its upper or lower end.
pub(in crate::fly) unsafe fn step() {
    let Some(((x, y), last)) = DRAG.with_borrow(|d| d.as_ref().map(|d| (d.cur, d.stepped))) else { return };
    let (top, end) = (sc(list_y()), sc(start_h() - foot()));
    let dir = if y < top + sc(20) { -1 } else if y > end - sc(20) { 1 } else { return };
    BUSY.set(true);
    if now_ms().saturating_sub(last) >= EDGE_MS {
        DRAG.with_borrow_mut(|d| if let Some(d) = d { d.stepped = now_ms() });
        if scroll(dir) {
            clear_tile_glide();
            track(x, y);
        }
    }
}

/// The button came up: the tile joins, or stays where it is. False: none was in hand.
pub(in crate::fly) unsafe fn finish(hw: HWND) -> bool {
    DOWN.set(None);
    let Some(d) = DRAG.take() else { return false };
    ReleaseCapture();
    let hand = Some((d.cur.0 - d.grab.0, d.cur.1 - d.grab.1));
    match (d.onto, d.mark) {
        (Some((path, _)), _) if folder(&d.app).is_none() => {
            // a group is known by any of its apps
            let with = match folder(&path) { Some(i) => group(i).and_then(|g| g.1.into_iter().next()), None => Some(path) };
            if let Some(with) = with {
                shift(|l| l.join(&d.app, &with, default_group_name()), &d.app, None);
            }
        }
        (_, Some(at)) => _ = shift(|l| l.place(&d.app, at), &d.app, hand),
        _ => _ = shift(|_| true, &d.app, hand),
    }
    let layout = lock_pins();
    if *layout != d.before || d.unsaved {
        save_pins(&layout);
    }
    drop(layout);
    InvalidateRect(hw, null(), 0);
    true
}

/// Gives up: everything is as before. Whether a tile was in hand.
pub(in crate::fly) unsafe fn cancel(release: bool) -> bool {
    DOWN.set(None);
    let Some(d) = DRAG.take() else { return false };
    if d.unsaved {
        save_pins(&d.before);
    }
    *lock_pins() = d.before;
    changed();
    clear_tile_glide();
    if release {
        ReleaseCapture();
    }
    true
}
