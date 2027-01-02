//! Row heights and where a row sits: the right-click menu's expanded detail lines are shorter and indented.

use crate::*;

/// The height (logical px) of a row: an expanded detail line is shorter than a normal row.
pub(crate) fn row_height(row: &Row) -> i32 {
    match row {
        Row::Detail(_) => DETAIL_H,
        Row::Reveal(key, shown, inner) => ((row_height(inner) as f32) * fx::reveal_progress(*key, *shown)).round() as i32,
        Row::MenuGap => space::GROUP,
        Row::MenuGroup(..) => MENU_GROUP_H,
        _ => ROW_H,
    }
}

/// Keep galleries, screen previews and spaces between groups outside forms.
pub(crate) fn standalone(row: &Row) -> bool {
    matches!(row, Row::Header(_) | Row::Styles(_) | Row::Walls(..) | Row::Swatches(_) | Row::Preview(_) | Row::Arrange(_) | Row::BarPreview(..) | Row::BarPosition(_) | Row::MenuGap)
}

/// A gap belongs to the surface, never to a clickable row. Treat the page edges
/// as boundaries as well. Each adjacent pair of ordinary rows still shares one rule.
fn positions(rows: &[Row]) -> impl Iterator<Item = i32> + '_ {
    let (mut y, mut inside) = (0, false);
    (0..=rows.len()).map(move |i| {
        let row = rows.get(i);
        let next = row.is_some_and(|r| !standalone(r));
        if inside != next { y += GROUP_EDGE; }
        inside = next;
        let top = y;
        if let Some(r) = row { y += row_height(r); }
        top
    })
}

pub(crate) fn row_tops(rows: &[Row]) -> Vec<i32> {
    positions(rows).collect()
}

pub(crate) fn row_top(rows: &[Row], i: usize) -> i32 {
    positions(rows).nth(i.min(rows.len())).unwrap_or(0)
}

/// The row under `y` (device px), scrolled by `scroll` (device px), when the rows start at `top` (device px).
pub(crate) fn row_at(rows: &[Row], y: i32, top: i32, scroll: i32, p: &dyn Fn(i32) -> i32) -> Option<usize> {
    if y < top {
        return None;
    }
    let y = y + scroll - top;
    let tops = row_tops(rows);
    let i = tops.partition_point(|&t| p(t) <= y).checked_sub(1)?;
    let row = rows.get(i)?;
    (!matches!(row, Row::MenuGap) && y < p(tops[i] + row_height(row))).then_some(i)
}

/// The most the rows of a page can be scrolled (logical px) in a client area `ch` px high (logical px).
pub(crate) fn max_scroll(rows: &[Row], ch: i32) -> i32 {
    let total = row_top(rows, rows.len());
    (ROWS_TOP + total + space::PAGE - ch).max(0)
}

/// The scroll (logical px) that shows the expanded right-click menu entry and its detail lines in a page `ch` high.
pub(crate) fn reveal_open_menu(rows: &[Row], scroll: i32, ch: i32) -> i32 {
    let Some(start) = rows.iter().position(|r| matches!(r, Row::Menu(e) if menu::is_open(&e.clsid))) else { return scroll };
    let mut end = start + 1;
    while matches!(rows.get(end), Some(Row::Detail(_))) {
        end += 1;
    }
    let (top, bottom) = (row_top(rows, start), row_top(rows, end));
    let view = (ch - ROWS_TOP).max(0);
    let mut s = scroll;
    if bottom + 12 > s + view {
        s = bottom + 12 - view; // bring the bottom of the details into view when they run past it
    }
    if top < s {
        s = top; // longer than the view: show the entry from its top
    }
    s.clamp(0, max_scroll(rows, ch))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rows() -> Vec<Row> {
        let d = |s: &str| Row::Detail(menu::Detail::Info(s.into(), String::new()));
        vec![Row::Header("H".into()), d("a"), d("b"), Row::Info("x".into(), String::new())]
    }

    #[test]
    fn outer_padding_is_not_clickable_and_does_not_split_rows() {
        let rows = vec![Row::Header("Sound".into()), Row::Info("A".into(), String::new()), Row::Info("B".into(), String::new()), Row::Header("Input".into())];
        assert_eq!(row_tops(&rows), [0, 60, 112, 172, 224]);
        for dpi in [96, 120, 144, 192] {
            let p = |v| v * dpi / 96;
            for (y, hit) in [(53, None), (60, Some(1)), (111, Some(1)), (112, Some(2)), (165, None), (172, Some(3))] {
                assert_eq!(row_at(&rows, p(y), 0, 0, &p), hit);
            }
        }
    }

    #[test]
    fn detail_rows_are_shorter_and_hit_by_their_own_height() {
        let rows = rows();
        assert_eq!(row_height(&rows[0]), ROW_H);
        assert_eq!(row_height(&rows[1]), DETAIL_H);
        let start = ROW_H + GROUP_EDGE;
        assert_eq!(row_tops(&rows), [0, start, start + DETAIL_H, start + 2 * DETAIL_H, 2 * start + 2 * DETAIL_H]);
        let p = |v: i32| v;
        assert_eq!(row_at(&rows, ROW_H - 1, 0, 0, &p), Some(0));
        assert_eq!(row_at(&rows, start, 0, 0, &p), Some(1));
        assert_eq!(row_at(&rows, start + 2 * DETAIL_H, 0, 0, &p), Some(3));
        assert_eq!(row_at(&rows, 2 * start + 2 * DETAIL_H, 0, 0, &p), None);
        assert_eq!(row_at(&rows, 0, ROW_H, 0, &p), None);
    }

    #[test]
    fn hidden_reveal_rows_take_no_space_and_shown_ones_match_their_row() {
        let hidden = Row::Reveal(424242, false, Box::new(Row::Info("x".into(), "y".into())));
        let shown = Row::Reveal(424242, true, Box::new(Row::Info("x".into(), "y".into())));
        assert_eq!(row_height(&hidden), 0);
        assert_eq!(row_height(&shown), ROW_H);
        let rows = [hidden, shown];
        assert_eq!(row_tops(&rows), [GROUP_EDGE, GROUP_EDGE, ROW_H + 2 * GROUP_EDGE]);
        assert_eq!(row_at(&rows, GROUP_EDGE, 0, 0, &|v| v), Some(1));
    }

    #[test]
    fn max_scroll_counts_the_shorter_detail_rows() {
        let rows = rows();
        assert!(max_scroll(&rows, 620) == 0);
        assert_eq!(max_scroll(&rows, 100), ROWS_TOP + 2 * (ROW_H + GROUP_EDGE) + 2 * DETAIL_H + space::PAGE - 100);
    }

    #[test]
    fn opening_an_entry_scrolls_its_details_into_view() {
        let entry = |i: usize| Row::Menu(menu::Entry {
            name: format!("m{i}"), registered: String::new(),
            subtitle: String::new(),
            clsid: format!("{{{i:08X}-0000-0000-0000-000000000000}}"),
            on: true,
            cloud: false,
            builtin: false,
            placement: None,
            details: vec![],
        });
        let mut rows: Vec<Row> = (0..30).map(entry).collect();
        let clsid = match &rows[20] { Row::Menu(e) => e.clsid.clone(), _ => unreachable!() };
        rows.insert(21, Row::Detail(menu::Detail::Info("x".into(), String::new())));
        rows.insert(22, Row::Detail(menu::Detail::Info("y".into(), String::new())));
        menu::toggle_open(&clsid);
        // Entry 20, its two detail rows and the bottom margin should just fit.
        let end = ROWS_TOP + GROUP_EDGE + 21 * ROW_H + 2 * DETAIL_H + 12;
        assert_eq!(reveal_open_menu(&rows, 0, 620), end - 620);
        assert_eq!(reveal_open_menu(&rows, 900, 620), 900, "already fully in view");
        assert_eq!(reveal_open_menu(&rows, 1200, 620), GROUP_EDGE + 1040, "the entry itself came closer, its top comes back");
        menu::toggle_open(&clsid);
    }
}
