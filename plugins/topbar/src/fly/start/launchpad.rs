//! Start in the Oxid style as a grid of tiles, like the Launchpad: sections (pinned, recent, all apps), each under a
//! caption of its own and beginning a row of its own. Scrolling goes by rows: `SCROLL` is the first one in view.
use super::*;

pub(in crate::fly) const COLS: usize = 6;
pub(in crate::fly) const TILE: i32 = 106; // the icon, and two lines for the name
pub(in crate::fly) const ICON: i32 = 48;
pub(super) const CAP: i32 = 28;
pub(super) const W: i32 = 648;
pub(super) const VIEW: i32 = 4 * TILE + 2 * CAP; // the rows Start is as tall as
const SIDE: i32 = 18;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(in crate::fly) enum Row {
    Cap(u8), // 0 pinned, 1 recent, 2 all apps
    Tiles(usize, usize), // the first app and how many
}

impl Row {
    fn h(self) -> i32 { if matches!(self, Row::Cap(_)) { CAP } else { TILE } }
}

/// The rows of `n` apps of which the ones from `at` on, `recent` of them, are the recent ones; the pinned lead.
fn rows(n: usize, at: usize, recent: usize) -> Vec<Row> {
    let (a, b) = (at.min(n), (at + recent).min(n));
    let mut v = vec![];
    for (part, from, to) in [(0, 0, a), (1, a, b), (2, b, n)] {
        if from < to {
            v.push(Row::Cap(part));
            v.extend((from..to).step_by(COLS).map(|i| Row::Tiles(i, COLS.min(to - i))));
        }
    }
    v
}

/// A row of tiles right under its caption comes with it.
fn with_cap(rows: &[Row], i: usize) -> usize {
    if i > 0 && matches!(rows.get(i - 1), Some(Row::Cap(_))) { i - 1 } else { i }
}

/// The furthest first row: from it on, everything fits into `view`.
fn last(rows: &[Row], view: i32) -> usize {
    let (mut left, mut i) = (view, rows.len());
    while i > 0 && rows[i - 1].h() <= left {
        i -= 1;
        left -= rows[i].h();
    }
    i.min(rows.len().saturating_sub(1))
}

/// `top` moved by `steps` rows of tiles, down when positive.
fn scrolled(rows: &[Row], top: usize, steps: i32, view: i32) -> usize {
    let mut t = top.min(last(rows, view));
    for _ in 0..steps.unsigned_abs().min(200) {
        t = if steps > 0 {
            // past the tiles in front, caption or not
            t + if matches!(rows.get(t), Some(Row::Cap(_))) { 2 } else { 1 }
        } else {
            with_cap(rows, t.saturating_sub(1))
        };
    }
    t.min(last(rows, view))
}

/// The rows in view from `top` on, each with how far down it is.
fn placed(rows: &[Row], top: usize, view: i32) -> Vec<(i32, Row)> {
    let mut y = 0;
    let mut v = vec![];
    for &row in &rows[top.min(last(rows, view)).min(rows.len())..] {
        if y + row.h() > view {
            break;
        }
        v.push((y, row));
        y += row.h();
    }
    if matches!(v.last(), Some((_, Row::Cap(_)))) {
        v.pop(); // a caption with nothing under it
    }
    v
}

/// The app an arrow leads to from app `sel`: along the row, or to the same column of the next row of tiles.
fn arrow(rows: &[Row], sel: usize, key: u16) -> usize {
    let tiles: Vec<(usize, usize)> = rows.iter().filter_map(|r| if let Row::Tiles(i, n) = *r { Some((i, n)) } else { None }).collect();
    let Some(at) = tiles.iter().position(|&(i, n)| (i..i + n).contains(&sel)) else { return 0 };
    let col = sel - tiles[at].0;
    let to = |r: Option<&(usize, usize)>| r.map_or(sel, |&(i, n)| i + col.min(n - 1));
    match key {
        VK_LEFT => sel.saturating_sub(1),
        VK_RIGHT => (sel + 1).min(tiles.last().map_or(0, |&(i, n)| i + n - 1)),
        VK_UP => to(at.checked_sub(1).and_then(|r| tiles.get(r))),
        _ => to(tiles.get(at + 1)),
    }
}

/// The first row to show so that app `sel` is in view, moving no further than needed.
fn reveal(rows: &[Row], top: usize, sel: usize, view: i32) -> usize {
    let Some(at) = rows.iter().position(|r| matches!(*r, Row::Tiles(i, n) if (i..i + n).contains(&sel))) else { return 0 };
    if at <= top {
        return with_cap(rows, at);
    }
    (top..=at).find(|&t| rows[t..=at].iter().map(|r| r.h()).sum::<i32>() <= view).unwrap_or(at)
}

/// Start is the Launchpad, a search typed or not.
pub(in crate::fly) fn on() -> bool {
    crate::start_mac() && crate::start_prefs::grid()
}

/// The room at the right for the places and tools; none when they are switched off.
pub(in crate::fly) fn side() -> i32 { if i18n::style::glass_cfg().links != 0 { SIDE_W } else { 0 } }

fn view() -> i32 { start_h() - list_y() - foot() }

fn now() -> Vec<Row> {
    let n = filtered().len(); // it sets SEG
    let seg = SEG.get();
    rows(n, seg.at, seg.n)
}

/// The rows in view, each with its top in logical px.
pub(in crate::fly) fn shown() -> Vec<(i32, Row)> {
    let y0 = list_y();
    placed(&now(), SCROLL.get(), view()).into_iter().map(|(y, r)| (y0 + y, r)).collect()
}

/// Where tile `col` of the row at `y` is, in a panel `w` wide.
fn tile(w: i32, y: i32, col: usize) -> RECT {
    let x = |c: usize| SIDE + (w - 2 * SIDE) * c as i32 / COLS as i32;
    r(x(col), y, x(col + 1), y + TILE)
}

/// The tiles in view, each with its place in the list.
pub(in crate::fly) fn tiles(w: i32) -> Vec<(RECT, usize)> {
    let w = w - side();
    let mut v = vec![];
    for (y, row) in shown() {
        if let Row::Tiles(i, n) = row {
            v.extend((0..n).map(|c| (tile(w, y, c), i + c)));
        }
    }
    v
}

/// The furthest first row, and how many rows are in view there.
pub(super) fn span() -> (usize, usize) {
    let rows = now();
    let max = last(&rows, view());
    (max, rows.len() - max)
}

/// The wheel or a finger moved the grid by `steps` rows. Whether it moved.
pub(in crate::fly) fn scroll(steps: i32) -> bool {
    let next = scrolled(&now(), SCROLL.get(), steps, view());
    SCROLL.replace(next) != next
}

/// An arrow key: the tile it leads to is chosen and comes into view.
pub(in crate::fly) fn key(k: u16) {
    let rows = now();
    if rows.is_empty() {
        return;
    }
    // the first press only shows where one is
    let sel = if CHOSEN.replace(true) { arrow(&rows, SEL.get(), k) } else { 0 };
    SEL.set(sel);
    SCROLL.set(reveal(&rows, SCROLL.get().min(rows.len() - 1), sel, view()));
}

/// `name` on two lines `w` px wide at most, broken between words (the second is cut by the caller).
pub(in crate::fly) fn two_lines(name: &str, w: i32, width: impl Fn(&str) -> i32) -> (String, String) {
    if width(name) <= w {
        return (name.to_string(), String::new());
    }
    let cut = name.match_indices(' ').map(|(i, _)| i).take_while(|&i| width(&name[..i]) <= w).last();
    match cut {
        Some(i) => (name[..i].to_string(), name[i..].trim_start().to_string()),
        None => (name.to_string(), String::new()), // one long word: it is cut
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_section_begins_a_row_under_its_caption() {
        assert_eq!(rows(20, 7, 3), [Row::Cap(0), Row::Tiles(0, 6), Row::Tiles(6, 1), Row::Cap(1), Row::Tiles(7, 3), Row::Cap(2), Row::Tiles(10, 6), Row::Tiles(16, 4)]);
        assert_eq!(rows(2, 0, 0), [Row::Cap(2), Row::Tiles(0, 2)]);
        assert!(rows(0, 0, 0).is_empty());
        assert_eq!(rows(3, 5, 6), [Row::Cap(0), Row::Tiles(0, 3)]); // a list that got shorter
    }

    #[test]
    fn scrolling_reaches_both_ends_and_shows_every_app() {
        for n in [1, 6, 7, 40, 133] {
            let rows = rows(n, 4, 6);
            let mut top = 0;
            let mut seen = std::collections::BTreeSet::new();
            for _ in 0..60 {
                let p = placed(&rows, top, VIEW);
                assert!(p.iter().all(|&(y, r)| y + r.h() <= VIEW));
                seen.extend(p.iter().filter_map(|r| if let Row::Tiles(i, n) = r.1 { Some(i..i + n) } else { None }).flatten());
                top = scrolled(&rows, top, 1, VIEW);
            }
            assert_eq!(seen.len(), n);
            assert_eq!(top, last(&rows, VIEW));
            assert_eq!(scrolled(&rows, top, -60, VIEW), 0);
        }
        assert_eq!(scrolled(&[], 3, 1, VIEW), 0);
        assert!(placed(&[], 3, VIEW).is_empty());
    }

    #[test]
    fn arrows_keep_their_column_and_the_tile_stays_in_view() {
        let rows = rows(60, 8, 6);
        assert_eq!(arrow(&rows, 5, VK_DOWN), 7); // the row under it is shorter
        assert_eq!(arrow(&rows, 7, VK_DOWN), 9); // the recent ones, second column
        assert_eq!(arrow(&rows, 9, VK_UP), 7);
        assert_eq!(arrow(&rows, 0, VK_UP), 0);
        assert_eq!(arrow(&rows, 0, VK_LEFT), 0);
        assert_eq!(arrow(&rows, 59, VK_RIGHT), 59);
        let (mut sel, mut top) = (0, 0);
        for key in [VK_DOWN; 14].into_iter().chain([VK_UP; 14]) {
            sel = arrow(&rows, sel, key);
            top = reveal(&rows, top, sel, VIEW);
            assert!(placed(&rows, top, VIEW).iter().any(|r| matches!(r.1, Row::Tiles(i, n) if (i..i + n).contains(&sel))), "{sel} from {top}");
        }
        assert_eq!((sel, top), (0, 0));
    }

    #[test]
    fn tiles_stand_side_by_side() {
        for c in 1..COLS {
            assert_eq!(tile(W, 0, c - 1).right, tile(W, 0, c).left);
        }
        assert!(tile(W, 0, 0).left > 0 && tile(W, 0, COLS - 1).right < sc(W));
    }

    #[test]
    fn long_names_go_on_two_lines() {
        let w = |s: &str| s.chars().count() as i32 * 7;
        assert_eq!(two_lines("Notepad", 90, w), ("Notepad".into(), "".into()));
        assert_eq!(two_lines("Visual Studio Code Insiders", 90, w), ("Visual".into(), "Studio Code Insiders".into()));
        assert_eq!(two_lines("DaVinciResolveControlPanels", 90, w), ("DaVinciResolveControlPanels".into(), "".into()));
    }

    #[test]
    fn the_places_have_a_column_of_their_own_beside_the_tiles() {
        i18n::style::set_own_style(i18n::style::OwnStyle::Fixed(i18n::style::Style::Mac));
        if !on() { return; } // Start is a list on this PC
        for i in [0, COLS as i32 - 1] {
            let t = tile(W, 0, i as usize);
            assert!(t.left >= sc(SIDE) - 1 && t.right <= sc(W - SIDE) + 1);
        }
        assert_eq!(start_w(), W + side());
        assert_eq!(links_on(), side() > 0);
        if !links_on() { return; }
        let hits = rects(Kind::Start);
        let links: Vec<RECT> = hits.iter().filter(|(_, a)| matches!(a, Act::Link(_))).map(|h| h.0).collect();
        assert_eq!(links.len(), super::super::layout::links().len());
        assert!(links.iter().all(|l| l.left >= sc(W) && l.right <= sc(start_w())));
        assert!(hits.iter().filter(|(_, a)| matches!(a, Act::App(_))).all(|(r, _)| r.right <= sc(W)));
    }
}
