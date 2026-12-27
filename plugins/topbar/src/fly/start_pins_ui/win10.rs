//! Start like Windows 10's (a setting): a rail with the account and the power button at the left, the app list beside it, and tiles of four sizes at
//! the right. The list and the tiles scroll apart. Results of a search take the width of both.

use super::*;
use super::all_list::{NavDir, NavItem};
use super::layout::start_vp_h;
use super::tile_size::{COLS, pack, sections, size_of_tile};
use super::letters::LetterCell;

// measured on Windows 10's own Start
pub(in crate::fly) const STRIP_W: i32 = 48;
pub(in crate::fly) const RAIL_OPEN_W: i32 = 256;
const TILES_X: i32 = 324;
const SQUARE: i32 = 48; // a small tile
const SQUARE_GAP: i32 = 4;
const SECTION_W: i32 = COLS as i32 * (SQUARE + SQUARE_GAP) - SQUARE_GAP;
const SECTION_GAP_X: i32 = 16;
const SECTION_GAP_Y: i32 = 56;
pub(in crate::fly) const WIN10_W: i32 = TILES_X + 2 * SECTION_W + 2 * SECTION_GAP_X;
pub(in crate::fly) const WIN10_H: i32 = 686;
const TILES_TOP: i32 = 41;
const LETTER: i32 = 52; // a cell of the letter grid

thread_local! {
    pub(in crate::fly) static TILES_Y: Cell<i32> = const { Cell::new(0) }; // the tiles' scroll; SCROLL_Y is the list's
    pub(in crate::fly) static RAIL_OPEN: Cell<bool> = const { Cell::new(false) }; // the rail shows its names too
    pub(in crate::fly) static ALL_ADDED: Cell<bool> = const { Cell::new(false) }; // "Recently added" is expanded
}

/// Start has the Windows 10 frame: its size and its rail, also while a search is typed.
pub(in crate::fly) fn start_win10() -> bool {
    #[cfg(test)]
    return tests::ON.get(); // the option is shared by all tests, this belongs to one
    #[cfg(not(test))]
    return crate::opt(crate::Opt::StartTiles) != 0 && !crate::start_win7() && !crate::mac()
        && crate::barmon::width() >= sc(WIN10_W + 24); // a small monitor keeps the plain layout
}

/// The tiles are shown.
pub(in crate::fly) fn tiles_on() -> bool {
    start_win10() && QUERY.with_borrow(|q| q.is_empty())
}

/// Height of a row of the list, and of the letter over the rows.
pub(super) fn list_h() -> i32 { if start_win10() { 36 } else { LIST_H } }
pub(super) fn letter_h() -> i32 { if start_win10() { 36 } else { LETTER_H } }

/// Logical left end and width of the app list. Its rows start 12 px further in, 4 px beside the rail.
pub(super) fn list_span(w: i32) -> (i32, i32) {
    let x = STRIP_W - 8;
    if tiles_on() { (x, TILES_X - x) } else if start_win10() { (x, w - x) } else { (0, w) }
}

/// Where the list ends at the right.
pub(in crate::fly) fn list_end(w: i32) -> i32 {
    let (x, lw) = list_span(w);
    x + lw
}

/// Logical bounds (left, top, right, bottom) of the pinned tiles on their page.
pub(super) fn pin_cells(w: i32, items: &[crate::start_pins::StartItem]) -> Vec<(i32, i32, i32, i32)> {
    if tiles_on() {
        let at = |n: usize| n as i32 * (SQUARE + SQUARE_GAP);
        let secs = sections(items);
        let mut order = secs.clone();
        order.sort_unstable();
        order.dedup();
        let mut cells = vec![(0, 0, 0, 0); items.len()];
        let mut top = TILES_TOP;
        for pair in order.chunks(2) {
            let mut bottom = top;
            for (col, sec) in pair.iter().enumerate() {
                let left = TILES_X + col as i32 * (SECTION_W + SECTION_GAP_X);
                let own: Vec<usize> = (0..items.len()).filter(|&i| secs[i] == *sec).collect();
                let sizes: Vec<_> = own.iter().map(|&i| size_of_tile(&items[i])).collect();
                for ((&i, s), (x, y)) in own.iter().zip(&sizes).zip(pack(&sizes)) {
                    let (tw, th) = s.units();
                    cells[i] = (left + at(x), top + at(y), left + at(x + tw) - SQUARE_GAP, top + at(y + th) - SQUARE_GAP);
                    bottom = bottom.max(cells[i].3);
                }
            }
            top = bottom + SECTION_GAP_Y;
        }
        return cells;
    }
    let cw = (w - if super::layout::reserve_rail() { RAIL_RESERVED } else { 0 } - 24) / GRID_COLS as i32;
    (0..items.len()).map(|idx| {
        let (c, row) = ((idx % GRID_COLS) as i32, (idx / GRID_COLS) as i32);
        (12 + c * cw, START_HEADER_H + row * PIN_H, 12 + (c + 1) * cw, START_HEADER_H + (row + 1) * PIN_H)
    }).collect()
}

/// Where the pinned tiles are in the window.
pub(in crate::fly) fn pin_slots(w: i32, items: &[crate::start_pins::StartItem]) -> Vec<RECT> {
    let sy = if tiles_on() { TILES_Y.get() } else { SCROLL_Y.get() };
    pin_cells(w, items).into_iter().map(|(l, t, r, b)| start_node_rect(l, t, r, b, sy)).collect()
}

/// The section a tile dropped beside the others, at `pt` (px), goes to: the one it is let go in, or a new one.
pub(super) fn section_at(w: i32, items: &[crate::start_pins::StartItem], pt: (i32, i32)) -> usize {
    let secs = sections(items);
    let half = sc(TILES_X + SECTION_W + SECTION_GAP_X / 2);
    let near = sc(SECTION_GAP_Y / 2);
    pin_slots(w, items).into_iter().zip(&secs)
        .filter(|(rc, _)| (rc.left >= half) == (pt.0 >= half) && pt.1 >= rc.top - near && pt.1 < rc.bottom + near)
        .min_by_key(|(rc, _)| (rc.top + rc.bottom - 2 * pt.1).abs())
        .map_or_else(|| secs.iter().max().map_or(0, |m| m + 1), |(_, s)| *s)
}

/// Size of a tile on the screen, px.
pub(in crate::fly) fn tile_px(size: super::tile_size::TileSize) -> (i32, i32) {
    let (w, h) = size.units();
    let px = |n: usize| sc(n as i32 * (SQUARE + SQUARE_GAP) - SQUARE_GAP);
    (px(w), px(h))
}

/// Logical left and right of the tiles' page.
pub(in crate::fly) fn tiles_span(w: i32) -> (i32, i32) { (TILES_X, w) }

/// `x` (px) is over the page of the pinned tiles.
pub(super) fn over_pins(x: i32) -> bool { !tiles_on() || x >= sc(TILES_X - 4) }

impl StartLayout {
    /// The page node `i` is on: its logical left and right, and its scroll.
    pub(in crate::fly) fn page(&self, i: usize, w: i32) -> (i32, i32, i32) {
        if self.split.is_some_and(|n| i < n) { return (tiles_span(w).0, tiles_span(w).1, TILES_Y.get()); }
        (list_span(w).0, list_end(w), SCROLL_Y.get())
    }
}

/// What the wheel or a finger scrolls: the page under the pointer, and how far it goes.
pub(in crate::fly) unsafe fn scroll_under_pointer(hw: HWND) -> (usize, i32) {
    let layout = start_layout(size(Kind::Start).0);
    let mut p = POINT { x: 0, y: 0 };
    if layout.split.is_some() && GetCursorPos(&mut p) != 0 && ScreenToClient(hw, &mut p) != 0 && over_pins(p.x) {
        return (1, max_scroll_y(layout.tiles_h));
    }
    (0, max_scroll_y(layout.content_h))
}

/// The next selection for an arrow key: up and down stay on the page, left and right go over to the other one from its
/// edge, to what is level with it on the screen. The first `tiles` are tiles; `sy`: the scrolls of the tiles and the list.
pub(super) fn next_win10_sel(items: &[NavItem], tiles: usize, cur: usize, dir: NavDir, sy: (i32, i32)) -> Option<usize> {
    let from = items.iter().find(|it| it.sel == cur.min(items.len().saturating_sub(1)))?;
    let tile = |it: &NavItem| it.sel < tiles;
    let y = |it: &NavItem| it.top - if tile(it) { sy.0 } else { sy.1 };
    let near = items.iter().filter(|it| tile(it) == tile(from));
    let level = |it: &NavItem| it.top < from.bottom && it.bottom > from.top;
    let next = match dir {
        NavDir::Down => near.filter(|it| it.top >= from.bottom).min_by_key(|it| (it.top, it.left.abs_diff(from.left))),
        NavDir::Up => near.filter(|it| it.bottom <= from.top).min_by_key(|it| (-it.bottom, it.left.abs_diff(from.left))),
        NavDir::Left | NavDir::Right => {
            let right = dir == NavDir::Right;
            near.filter(|it| level(it) && if right { it.left >= from.right } else { it.right <= from.left })
                .min_by_key(|it| (if right { it.left } else { -it.right }, it.top.abs_diff(from.top)))
                .or_else(|| {
                    let over = items.iter().filter(|it| tile(it) != tile(from) && tile(from) != right);
                    over.min_by_key(|it| (y(it).abs_diff(y(from)), it.left.abs_diff(from.left)))
                })
        }
    };
    Some(next.unwrap_or(from).sel)
}

/// Selects `next` and scrolls its page, and only that one, to show it.
pub(super) fn show_win10_sel(layout: &StartLayout, split: usize, next: usize) {
    let (nodes, scroll, h) = if next < layout.pin_count { (&layout.nodes[..split], &TILES_Y, layout.tiles_h) } else { (&layout.nodes[split..], &SCROLL_Y, layout.content_h) };
    SEL.set(next);
    scroll.set(super::all_list::scroll_target_for_sel(nodes, layout.pin_count, next, scroll.get(), start_vp_h(), h));
}

/// The letters in four columns in the middle of the list, as Windows 10 has them.
pub(super) fn place_letters(cells: &mut [LetterCell]) {
    let rows = cells.len().div_ceil(4).max(1) as i32;
    let (top, bottom) = (list_y(), start_vp_bottom());
    let step = LETTER.min((bottom - top) / rows).max(8);
    let (x0, y0) = ((STRIP_W + TILES_X - 4 * LETTER) / 2, top + (bottom - top - rows * step) / 2);
    for (i, cell) in cells.iter_mut().enumerate() {
        let (x, y) = (x0 + i as i32 % 4 * LETTER, y0 + i as i32 / 4 * step);
        cell.rect = r(x + 2, y + 2, x + LETTER - 2, y + step - 2);
    }
}

/// What a click can hit on the rail; while it asks or is open, a click beside it is a no.
pub(in crate::fly) fn rail_page_rects(w: i32, h: i32) -> Vec<(RECT, Act)> {
    let beside = (asks_power() || RAIL_OPEN.get()).then(|| (r(0, 0, w, h), Act::PowerMenuClose));
    beside.into_iter().chain(rail_rects(h)).collect()
}

/// The rail's buttons: the one that opens it at the top, the account and the power button at the bottom. While Start
/// asks "really?", the two buttons of the question's card come on top.
pub(in crate::fly) fn rail_rects(h: i32) -> Vec<(RECT, Act)> {
    let w = if RAIL_OPEN.get() { RAIL_OPEN_W } else { STRIP_W };
    let mut v = vec![(r(0, 3, w, 51), Act::StartRail), (r(0, h - 97, w, h - 49), Act::StartUser), (r(0, h - 49, w, h - 1), Act::PowerMenu)];
    if asks_power() {
        let c = STRIP_W + 8;
        v.push((r(c + 12, h - 60, c + 152, h - 20), Act::PowerGo(CONFIRM.get() as u8)));
        v.push((r(c + 160, h - 60, c + 268, h - 20), Act::PowerNo));
    }
    v
}

#[cfg(test)]
pub(in crate::fly) mod tests {
    use super::*;
    use super::super::all_list::nav_items;
    use super::super::tile_size::{TileSize, set_tile_size, tile_key};
    use crate::start_pins::StartItem;

    thread_local!(pub(in crate::fly) static ON: Cell<bool> = const { Cell::new(false) });

    fn pins(names: &[(&str, TileSize)]) -> Vec<StartItem> {
        names.iter().map(|&(n, s)| {
            let it = StartItem::App(format!(r"C:\win10-test\{n}.lnk"));
            set_tile_size(tile_key(&it), s);
            it
        }).collect()
    }

    #[test]
    fn the_list_and_the_tiles_stand_side_by_side_and_scroll_apart() {
        ON.set(true);
        QUERY.set(String::new());
        let w = size(Kind::Start).0;
        assert_eq!(w, WIN10_W);
        let l = start_layout(w);
        let split = l.split.expect("tiles");
        assert!(l.nodes[..split].iter().all(|n| matches!(n, StartNode::PinTile { left, right, .. } if *left >= TILES_X && *right <= w)));
        assert!(l.nodes[split..].iter().all(|n| !matches!(n, StartNode::AppRow { left, right, .. } if *left < STRIP_W || *right > TILES_X)));

        let items = pins(&[("a", TileSize::Large), ("b", TileSize::Medium)]);
        let before = pin_slots(w, &items)[1];
        assert_eq!(pin_cells(w, &items), [(324, 41, 528, 245), (532, 41, 632, 141)]);
        SCROLL_Y.set(400);
        assert_eq!(pin_slots(w, &items)[1].top, before.top, "the list scrolls, the tiles stay");

        QUERY.set("a".into());
        assert_eq!((tiles_on(), size(Kind::Start).0), (false, w), "the window keeps its size while a search is typed");
        assert_eq!(list_span(w), (40, w - 40));
        QUERY.set(String::new());
        ON.set(false);
        assert!(start_layout(560).split.is_none());
    }

    #[test]
    fn arrows_stay_on_the_page_and_cross_at_its_edge() {
        ON.set(true);
        QUERY.set(String::new());
        // Large | Medium
        //       | Medium
        // Wide
        let items = pins(&[("l", TileSize::Large), ("m1", TileSize::Medium), ("m2", TileSize::Medium), ("w", TileSize::Wide)]);
        let mut nodes: Vec<StartNode> = pin_cells(WIN10_W, &items).into_iter().enumerate().map(|(idx, (left, top, right, bottom))| StartNode::PinTile { idx, left, top, right, bottom }).collect();
        nodes.extend((0..20).map(|idx| StartNode::AppRow { idx, left: STRIP_W + 12, top: idx as i32 * LIST_H, right: 300, bottom: (idx as i32 + 1) * LIST_H, tile: false }));
        let items = nav_items(&nodes, 4);
        let go = |cur, dir, sy| next_win10_sel(&items, 4, cur, dir, sy).unwrap();
        assert_eq!([go(0, NavDir::Right, (0, 0)), go(1, NavDir::Right, (0, 0))], [1, 1]);
        assert_eq!([go(1, NavDir::Down, (0, 0)), go(2, NavDir::Down, (0, 0)), go(3, NavDir::Up, (0, 0)), go(2, NavDir::Left, (0, 0))], [2, 3, 0, 0]);
        assert_eq!(go(0, NavDir::Left, (0, 0)), 5, "over to the list, to the row beside it");
        assert_eq!(go(0, NavDir::Left, (0, 400)), 15, "to the row that is level with it now");
        assert_eq!(go(4, NavDir::Right, (0, 0)), 0, "and back");
        assert_eq!([go(4, NavDir::Down, (0, 0)), go(4, NavDir::Up, (0, 0)), go(4, NavDir::Left, (0, 0))], [5, 4, 4]);
        assert_eq!(next_win10_sel(&[], 0, 0, NavDir::Down, (0, 0)), None);
    }

    #[test]
    fn sections_stand_two_by_two_and_a_tile_let_go_below_makes_one() {
        ON.set(true);
        QUERY.set(String::new());
        TILES_Y.set(0);
        let items = pins(&[("s0", TileSize::Medium), ("s1", TileSize::Large), ("s2", TileSize::Small)]);
        super::super::tile_size::move_to_section(&items, 1, 1);
        super::super::tile_size::move_to_section(&items, 2, 2);
        assert_eq!(pin_cells(WIN10_W, &items), [(324, 41, 424, 141), (648, 41, 852, 245), (324, 301, 372, 349)], "a row of sections is as tall as its tallest");
        let slots = pin_slots(WIN10_W, &items);
        let right = slots[1].left + 5;
        assert_eq!(section_at(WIN10_W, &items, (slots[0].right + 9, slots[0].top)), 0);
        assert_eq!(section_at(WIN10_W, &items, (right, slots[1].bottom + 5)), 1);
        assert_eq!(section_at(WIN10_W, &items, (right, slots[2].bottom)), 3);
    }
}
