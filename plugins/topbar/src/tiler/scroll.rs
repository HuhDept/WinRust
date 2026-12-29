//! The strip of the scrolling layout, in the manner of niri: every window is a column with its own width, and the monitor
//! shows a stretch of it. Pure geometry, no calls to Windows.
use super::layout::Rect;

/// The widths the keys step through, in thousandths of the monitor: a third, half, two thirds, all of it.
const PRESETS: [i32; 4] = [333, 500, 667, 1000];
pub(crate) const HALF: i32 = PRESETS[1];
/// How far past the edge a hidden column sits: its shadow must not peek in.
const AWAY: i32 = 32;

/// A column's stretch of the strip: where it starts and where it ends, from the start of the strip.
pub(crate) type Span = (i32, i32);

/// The columns one after another. For each: its share in thousandths and its smallest width (zero: not known).
/// `room` is the visible space between the two margins: no column is wider.
pub(crate) fn spans(columns: &[(i32, i32)], room: i32, gap: i32) -> Vec<Span> {
    let mut start = 0;
    columns.iter().map(|&(share, min)| {
        let width = ((room + gap) * share / 1000 - gap).max(min).clamp(1, room.max(1));
        let span = (start, start + width);
        start = span.1 + gap;
        span
    }).collect()
}

/// The scroll position nearest to `offset` that shows the column `active` in full, with no gaps at the ends of the strip.
pub(crate) fn reveal(spans: &[Span], room: i32, offset: i32, active: Option<usize>) -> i32 {
    let end = spans.last().map_or(0, |s| s.1);
    let shown = match active.and_then(|i| spans.get(i)) {
        Some(&(from, to)) => offset.max(to - room).min(from),
        None => offset,
    };
    shown.clamp(0, (end - room).max(0))
}

/// Each window's part of its column's height until a border is dragged: all equal.
pub(crate) const EVEN: i32 = 1000;
/// Dragging a border makes no window of a column shorter than this.
const LOWEST: i32 = 80;

/// The windows of each column, from the column numbers: the columns in the order of their first windows.
pub(crate) fn group(ids: &[u32]) -> Vec<Vec<usize>> {
    let mut out: Vec<(u32, Vec<usize>)> = Vec::new();
    for (i, &id) in ids.iter().enumerate() {
        match out.iter_mut().find(|c| c.0 == id) {
            Some(c) => c.1.push(i),
            None => out.push((id, vec![i])),
        }
    }
    out.into_iter().map(|c| c.1).collect()
}

/// The order of the windows after the columns `a` and `b` have traded places: place i gets the one that was at `[i]`.
pub(crate) fn traded(ids: &[u32], a: u32, b: u32) -> Vec<usize> {
    let mut out: Vec<usize> = (0..ids.len()).collect();
    let slots: Vec<usize> = out.iter().copied().filter(|&i| ids[i] == a || ids[i] == b).collect();
    let Some(&first) = slots.first() else { return out };
    // the column that came later goes first
    let (behind, ahead): (Vec<usize>, Vec<usize>) = slots.iter().partition(|&&i| ids[i] == ids[first]);
    for (&slot, from) in slots.iter().zip(ahead.into_iter().chain(behind)) {
        out[slot] = from;
    }
    out
}

/// The windows of a column `room` high, from the top. For each: its part of the height and its smallest height (zero: not known).
/// If the minimums do not all fit they do not count: the caller will take a window out.
pub(crate) fn heights(rows: &[(i32, i32)], room: i32, gap: i32) -> Vec<Span> {
    let total = room - gap * (rows.len() as i32 - 1).max(0);
    let respect = rows.iter().map(|r| r.1).sum::<i32>() <= total;
    let mut sizes = vec![0; rows.len()];
    let mut free: Vec<usize> = (0..rows.len()).collect();
    let mut left = total;
    loop {
        let parts: i64 = free.iter().map(|&i| rows[i].0.max(1) as i64).sum();
        for &i in &free {
            sizes[i] = (left as i64 * rows[i].0.max(1) as i64 / parts) as i32;
        }
        // one that would end up below its minimum gets the minimum, the others share the rest
        let Some(at) = free.iter().position(|&i| respect && sizes[i] < rows[i].1) else { break };
        let i = free.remove(at);
        sizes[i] = rows[i].1;
        left -= sizes[i];
    }
    if let Some(last) = free.last().copied().or(rows.len().checked_sub(1)) {
        sizes[last] += total - sizes.iter().sum::<i32>(); // the pixels lost to rounding
    }
    let mut top = 0;
    sizes.iter().map(|&h| {
        let span = (top, top + h.max(1));
        top += h + gap;
        span
    }).collect()
}

/// The upper (`top`) or lower border of the window `i` has moved away by `by`: its neighbour on that side gives up the space.
pub(crate) fn pull(sizes: &mut [i32], i: usize, top: bool, by: i32) {
    let Some(j) = (if top { i.checked_sub(1) } else { Some(i + 1) }).filter(|&j| j < sizes.len()) else { return };
    let (least, most) = (LOWEST - sizes[i], sizes[j] - LOWEST);
    if least <= most {
        let by = by.clamp(least, most);
        sizes[i] += by;
        sizes[j] -= by;
    }
}

/// What a window dropped on another one does, by the point where it is dropped.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Drop {
    /// In the middle: the two trade places.
    Swap,
    /// On the upper or lower edge: it joins that column, above or below the other.
    Above,
    Below,
    /// On the left or right edge: it becomes a column, before or after the other's.
    Before,
    After,
}

/// The zone of `tile` the point falls in. The top and bottom bands, as wide as the window, come before the side ones.
pub(crate) fn zone(tile: Rect, (x, y): (i32, i32)) -> Drop {
    let (across, down) = ((x - tile[0]) * 100 / (tile[2] - tile[0]).max(1), (y - tile[1]) * 100 / (tile[3] - tile[1]).max(1));
    match (across, down) {
        (_, ..30) => Drop::Above,
        (_, 70..) => Drop::Below,
        (..25, _) => Drop::Before,
        (75.., _) => Drop::After,
        _ => Drop::Swap,
    }
}

/// What the preview shows: half the window for a stack, a band as high as the column for a new column.
pub(crate) fn preview(tile: Rect, column: Rect, drop: Drop) -> Rect {
    let [left, top, right, bottom] = tile;
    let (middle, quarter) = ((top + bottom) / 2, (right - left) / 4);
    match drop {
        Drop::Swap => tile,
        Drop::Above => [left, top, right, middle],
        Drop::Below => [left, middle, right, bottom],
        Drop::Before => [left, column[1], left + quarter, column[3]],
        Drop::After => [right - quarter, column[1], right, column[3]],
    }
}

/// The place of each column, with the strip scrolled by `offset` inside `inner` (the area without the margins).
pub(crate) fn rects(spans: &[Span], inner: Rect, offset: i32) -> Vec<Rect> {
    spans.iter().map(|&(from, to)| [inner[0] + from - offset, inner[1], inner[0] + to - offset, inner[3]]).collect()
}

pub(crate) fn overlap(a: Rect, b: Rect) -> bool {
    a[0] < b[2] && b[0] < a[2] && a[1] < b[3] && b[1] < a[3]
}

/// Where a column of the monitor `screen` really goes: those out of view stay just past the edge, and if another monitor
/// is there they go below all of them. One that sticks out by less than `sliver` counts as out of view.
pub(crate) fn tucked(column: Rect, screen: Rect, screens: &[Rect], sliver: i32) -> Rect {
    let [mut left, top, right, bottom] = column;
    let width = right - left;
    if right <= screen[0] + sliver {
        left = screen[0] - AWAY - width;
    } else if left >= screen[2] - sliver {
        left = screen[2] + AWAY;
    }
    let place = [left, top, left + width, bottom];
    if !screens.iter().any(|&s| s != screen && overlap(place, s)) {
        return place;
    }
    let below = screens.iter().map(|s| s[3]).max().unwrap_or(screen[3]) + AWAY;
    [screen[0], below, screen[0] + width, below + bottom - top]
}

/// Would a window on its way from `from` to `to` cross more than one monitor? Then it goes there without the animation.
pub(crate) fn crosses(from: Rect, to: Rect, screens: &[Rect]) -> bool {
    let path = [from[0].min(to[0]), from[1].min(to[1]), from[2].max(to[2]), from[3].max(to[3])];
    screens.iter().filter(|&&s| overlap(path, s)).count() > 1
}

/// The next preset width, wider or narrower.
pub(crate) fn step(share: i32, wider: bool) -> i32 {
    let next = if wider { PRESETS.iter().find(|&&p| p > share) } else { PRESETS.iter().rev().find(|&&p| p < share) };
    next.copied().unwrap_or(share)
}

/// The share of a column dragged to the width `width`.
pub(crate) fn share_of(width: i32, room: i32, gap: i32) -> i32 {
    let whole = (room + gap).max(1);
    (((width + gap) * 1000 + whole / 2) / whole).clamp(150, 1000)
}

#[cfg(test)]
mod tests {
    use super::*;

    const SCREEN: Rect = [0, 0, 1920, 1080];
    const ROOM: i32 = 1900;

    #[test]
    fn a_new_column_does_not_shrink_the_others() {
        let two = spans(&[(500, 0); 2], ROOM, 10);
        let five = spans(&[(500, 0); 5], ROOM, 10);
        assert_eq!(two, five[..2]);
        assert_eq!(two, [(0, 945), (955, 1900)]); // two halves fill the screen
        assert!(five.windows(2).all(|p| p[1].0 - p[0].1 == 10));
    }

    #[test]
    fn a_column_respects_its_minimum_but_never_exceeds_the_screen() {
        assert_eq!(spans(&[(333, 800)], ROOM, 10), [(0, 800)]);
        assert_eq!(spans(&[(333, 5000)], ROOM, 10), [(0, ROOM)]);
    }

    #[test]
    fn the_strip_scrolls_only_as_far_as_needed() {
        let s = spans(&[(500, 0); 4], ROOM, 10);
        assert_eq!(reveal(&s, ROOM, 0, Some(1)), 0); // already in view
        assert_eq!(reveal(&s, ROOM, 0, Some(2)), s[2].1 - ROOM);
        assert_eq!(reveal(&s, ROOM, s[2].0, Some(1)), s[1].0);
        for offset in [-500, 0, 700, 9000] {
            for (i, &(from, to)) in s.iter().enumerate() {
                let o = reveal(&s, ROOM, offset, Some(i));
                assert!(from >= o && to <= o + ROOM, "{i} {offset} {o}");
            }
        }
    }

    #[test]
    fn closing_columns_leaves_no_hole_at_the_end() {
        let s = spans(&[(500, 0); 2], ROOM, 10);
        assert_eq!(reveal(&s, ROOM, 1900, None), 0);
        assert_eq!(reveal(&[], ROOM, 1900, None), 0);
    }

    #[test]
    fn hidden_columns_never_show_on_another_monitor() {
        let right = [1920, 0, 3840, 1080];
        let left = [-1920, 0, 0, 1080];
        let below = [0, 1080, 1920, 2160];
        let columns = rects(&spans(&[(500, 0); 7], ROOM, 10), [10, 10, 1910, 1070], 2865);
        for screens in [vec![SCREEN], vec![SCREEN, right], vec![SCREEN, left], vec![left, SCREEN, right, below]] {
            for &c in &columns {
                let to = tucked(c, SCREEN, &screens, 10);
                assert_eq!((to[2] - to[0], to[3] - to[1]), (c[2] - c[0], c[3] - c[1]));
                assert!(screens.iter().all(|&s| s == SCREEN || !overlap(to, s)), "{c:?} {to:?}");
            }
        }
        // fully in view: left alone
        assert_eq!(tucked([10, 10, 955, 1070], SCREEN, &[left, SCREEN, right], 10), [10, 10, 955, 1070]);
    }

    #[test]
    fn a_column_cut_by_the_edge_shows_only_without_a_monitor_there() {
        let cut = [1500, 10, 2400, 1070];
        assert_eq!(tucked(cut, SCREEN, &[SCREEN], 10), cut);
        assert!(!overlap(tucked(cut, SCREEN, &[SCREEN, [1920, 0, 3840, 1080]], 10), SCREEN));
        // a sliver of a few pixels does not stay in view
        assert!(!overlap(tucked([1915, 10, 2860, 1070], SCREEN, &[SCREEN], 10), SCREEN));
    }

    #[test]
    fn a_path_over_two_monitors_is_told() {
        let screens = [SCREEN, [1920, 0, 3840, 1080]];
        assert!(!crosses([10, 10, 900, 1070], [910, 10, 1800, 1070], &screens));
        assert!(crosses([10, 10, 900, 1070], [2000, 10, 2900, 1070], &screens));
        assert!(!crosses([10, 10, 900, 1070], [2000, 10, 2900, 1070], &screens[..1]));
    }

    #[test]
    fn widths_step_and_stop_at_the_ends() {
        assert_eq!((step(333, true), step(500, true), step(667, true), step(1000, true)), (500, 667, 1000, 1000));
        assert_eq!(step(1000, false), 667);
        assert_eq!(spans(&[(1000, 0)], ROOM, 10), [(0, ROOM)]); // at full width it fills the screen between the margins
        assert_eq!((step(667, false), step(500, false), step(333, false)), (500, 333, 333));
        assert_eq!((step(420, true), step(420, false)), (500, 333)); // after a resize by hand
    }

    #[test]
    fn windows_of_a_column_need_not_be_neighbours_in_the_order() {
        assert_eq!(group(&[7, 3, 7, 5]), [vec![0, 2], vec![1], vec![3]]);
        assert!(group(&[]).is_empty());
    }

    #[test]
    fn columns_trade_places_whole() {
        let after = |ids: &[u32], a, b| traded(ids, a, b).into_iter().map(|i| ids[i]).collect::<Vec<_>>();
        assert_eq!(after(&[1, 1, 2, 3], 1, 2), [2, 1, 1, 3]);
        assert_eq!(after(&[1, 1, 2, 3], 2, 1), [2, 1, 1, 3]);
        assert_eq!(after(&[1, 2, 1, 3], 1, 2), [2, 1, 1, 3]);
        assert_eq!(traded(&[1, 1, 2, 2], 1, 2), [2, 3, 0, 1]); // the order inside each stays
        assert_eq!(traded(&[1, 2], 1, 1), [0, 1]);
    }

    #[test]
    fn a_column_is_filled_to_the_last_pixel() {
        for n in 1..6 {
            for room in [1060, 1061, 1383] {
                let h = heights(&vec![(EVEN, 0); n], room, 10);
                assert_eq!((h.len(), h[0].0, h[n - 1].1), (n, 0, room));
                assert!(h.windows(2).all(|p| p[1].0 - p[0].1 == 10));
            }
        }
    }

    #[test]
    fn a_low_window_gets_its_minimum_and_the_rest_is_shared() {
        assert_eq!(heights(&[(EVEN, 0), (EVEN, 600), (EVEN, 0)], 1020, 10), [(0, 200), (210, 810), (820, 1020)]);
        // they do not fit: equal parts
        assert_eq!(heights(&[(EVEN, 800), (EVEN, 800)], 1010, 10), [(0, 500), (510, 1010)]);
        assert_eq!(heights(&[(EVEN, 500), (EVEN, 500)], 1010, 10), [(0, 500), (510, 1010)]);
    }

    #[test]
    fn a_dragged_edge_moves_only_the_neighbour() {
        let mut v = [300, 300, 300];
        pull(&mut v, 1, false, 100);
        assert_eq!(v, [300, 400, 200]);
        pull(&mut v, 1, true, -50);
        assert_eq!(v, [350, 350, 200]);
        pull(&mut v, 1, false, 5000);
        assert_eq!(v, [350, 470, 80]);
        pull(&mut v, 0, true, 40); // the edge of the screen
        pull(&mut v, 2, false, 40);
        assert_eq!(v, [350, 470, 80]);
        // heights set by hand come back the same
        let rows: Vec<(i32, i32)> = v.iter().map(|&h| (h, 0)).collect();
        assert_eq!(heights(&rows, 920, 10).iter().map(|h| h.1 - h.0).collect::<Vec<_>>(), v);
    }

    #[test]
    fn where_a_window_is_dropped_decides_what_happens() {
        let tile = [1000, 100, 2000, 1100];
        let at = |x, y| zone(tile, (1000 + x, 100 + y));
        assert_eq!((at(500, 50), at(500, 950), at(500, 500)), (Drop::Above, Drop::Below, Drop::Swap));
        assert_eq!((at(50, 500), at(950, 500)), (Drop::Before, Drop::After));
        assert_eq!((at(5, 5), at(995, 995)), (Drop::Above, Drop::Below)); // the corners stack
        // the preview always lies inside the column
        let column = [1000, 0, 2000, 1400];
        for drop in [Drop::Swap, Drop::Above, Drop::Below, Drop::Before, Drop::After] {
            let p = preview(tile, column, drop);
            assert!(p[0] >= column[0] && p[1] >= column[1] && p[2] <= column[2] && p[3] <= column[3] && p[0] < p[2] && p[1] < p[3], "{drop:?} {p:?}");
        }
    }

    #[test]
    fn a_width_set_by_hand_is_kept() {
        for width in [400, 945, 1200, 1900] {
            let (from, to) = spans(&[(share_of(width, ROOM, 10), 0)], ROOM, 10)[0];
            assert!((to - from - width).abs() <= 2, "{width} {}", to - from);
        }
    }
}
