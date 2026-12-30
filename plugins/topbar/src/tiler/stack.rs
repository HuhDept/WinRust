//! Several windows in one column of the scrolling layout, as in niri: joining the next column, leaving it, moving it whole.
//! A column is the windows of one monitor with the same `Win::column`, in the order they have in `State::order`.
use super::*;
use super::places::{Area, areas};
use windows_sys::Win32::System::SystemInformation::GetTickCount64;

impl State {
    /// A column number never used before.
    pub(super) fn fresh_column(&mut self) -> u32 {
        self.columns += 1;
        self.columns
    }
}

/// The columns of a monitor, from the left; in each the windows from the top.
pub(super) fn columns(area: &Area) -> Vec<Vec<usize>> {
    scroll::group(&area.wins.iter().map(|t| t.column).collect::<Vec<_>>())
}

/// The monitor of `w`, its columns, and the column and row of `w`.
pub(super) unsafe fn find(s: &State, open: &[HWND], w: HWND) -> Option<(Area, Vec<Vec<usize>>, usize, usize)> {
    let area = areas(s, open).into_iter().find(|a| a.wins.iter().any(|t| t.w == w))?;
    let columns = columns(&area);
    let (c, r) = columns.iter().enumerate().find_map(|(c, rows)| Some((c, rows.iter().position(|&i| area.wins[i].w == w)?)))?;
    Some((area, columns, c, r))
}

/// The window reached from `w`: above or below it in the column, or in the next column the one used last.
pub(super) unsafe fn beside(s: &State, open: &[HWND], w: HWND, dir: Dir) -> Option<HWND> {
    let (area, columns, c, r) = find(s, open, w)?;
    let i = match dir {
        Dir::Up => *columns[c].get(r.checked_sub(1)?)?,
        Dir::Down => *columns[c].get(r + 1)?,
        Dir::Left => last_used(&area, columns.get(c.checked_sub(1)?)?)?,
        Dir::Right => last_used(&area, columns.get(c + 1)?)?,
    };
    Some(area.wins[i].w)
}

fn last_used(area: &Area, rows: &[usize]) -> Option<usize> {
    // on a tie (never used) the top one
    rows.iter().rev().copied().max_by_key(|&i| area.wins[i].focused)
}

fn column_of(s: &State, w: HWND) -> Option<u32> {
    s.order.iter().find(|o| o.w == w).map(|o| o.column)
}

fn shared(s: &State, column: u32) -> bool {
    s.order.iter().filter(|o| o.column == column).count() > 1
}

/// The columns of `a` and `b` trade places, whole.
pub(super) fn swap_columns(s: &mut State, a: HWND, b: HWND) {
    let (Some(a), Some(b)) = (column_of(s, a), column_of(s, b)) else { return };
    let ids: Vec<u32> = s.order.iter().map(|o| o.column).collect();
    let mut all: Vec<Option<Win>> = std::mem::take(&mut s.order).into_iter().map(Some).collect();
    s.order = scroll::traded(&ids, a, b).into_iter().filter_map(|i| all[i].take()).collect();
}

/// Two windows of different columns have been swapped: if one was stacked, each takes the other's place in its column.
/// Two columns of a single window move with their widths instead.
pub(super) fn trade_slots(s: &mut State, i: usize, j: usize) {
    let (a, b) = (s.order[i].column, s.order[j].column);
    if a == b || !(shared(s, a) || shared(s, b)) {
        return;
    }
    let slot = |o: &Win| (o.column, o.share, o.part);
    let (one, two) = (slot(&s.order[i]), slot(&s.order[j]));
    (s.order[i].column, s.order[i].share, s.order[i].part) = two;
    (s.order[j].column, s.order[j].share, s.order[j].part) = one;
}

/// Puts the window `w` in a column of its own, right before or after that of `near`.
fn alone(s: &mut State, w: HWND, near: Option<HWND>, before: bool) {
    let column = s.fresh_column();
    let Some(from) = s.order.iter().position(|o| o.w == w) else { return };
    let mut win = s.order.remove(from);
    (win.column, win.part) = (column, scroll::EVEN);
    let near = near.and_then(|n| column_of(s, n)).and_then(|c| s.order.iter().position(|o| o.column == c));
    // next to the first of the column: the columns are in the order of their first windows
    let at = near.map_or(from, |i| if before { i } else { i + 1 });
    s.order.insert(at, win);
}

/// The key: a window alone in its column joins the bottom of the next one; a stacked one leaves on that side.
pub(super) unsafe fn join_or_leave(left: bool) {
    let (open, front) = (open_windows(), GetForegroundWindow());
    let done = STATE.with_borrow_mut(|s| {
        let (area, columns, c, _) = find(s, &open, front)?;
        if let Some(&other) = columns[c].iter().find(|&&i| area.wins[i].w != front) {
            alone(s, front, Some(area.wins[other].w), left);
            return Some(());
        }
        let next = columns.get(if left { c.checked_sub(1)? } else { c + 1 })?;
        stack_on(s, front, area.wins[*next.last()?].w, true);
        Some(())
    });
    if done.is_some() {
        relay();
    }
}

/// Where a window that has just opened goes: next to the active column, not into it.
pub(super) fn next_to_framed(s: &State) -> Option<usize> {
    let column = column_of(s, s.framed)?;
    s.order.iter().position(|o| o.column == column).map(|i| i + 1)
}

/// Where the window `w` would end up if dropped under the pointer: next to which one and how, and what the preview shows.
pub(super) unsafe fn spot(s: &State, open: &[HWND], w: HWND) -> Option<(HWND, scroll::Drop, Rect)> {
    let (x, y) = pointer()?;
    let inside = |r: Rect| x >= r[0] && x < r[2] && y >= r[1] && y < r[3];
    let area = areas(s, open).into_iter().find(|a| inside(a.screen))?;
    let (places, columns) = (strip::lay(s, &area), columns(&area));
    // of a column cut off by the edge only the visible part counts
    let shown = |r: Rect| [r[0].max(area.screen[0]), r[1], r[2].min(area.screen[2]), r[3]];
    let whole = |rows: &[usize]| {
        let (first, last) = (places[rows[0]], places[*rows.last().unwrap_or(&rows[0])]);
        shown([first[0], first[1], first[2], last[3]])
    };
    if let Some(i) = places.iter().position(|&r| inside(r)) {
        if area.wins[i].w == w {
            return None; // over its own place: it goes back there
        }
        let (tile, rows) = (shown(places[i]), columns.iter().find(|rows| rows.contains(&i))?);
        let drop = scroll::zone(tile, (x, y));
        return Some((area.wins[i].w, drop, scroll::preview(tile, whole(rows), drop)));
    }
    // in the empty space after the last column: it becomes a column at the end
    let rows = columns.last()?;
    let (last, room) = (whole(rows), layout::inset(area.work, area.gap));
    let near = rows.iter().map(|&i| area.wins[i].w).find(|&o| o != w)?;
    let free = [last[2] + area.gap, room[1], room[2], room[3]];
    (x >= last[2] && free[0] < free[2]).then_some((near, scroll::Drop::After, free))
}

/// `w` was dragged and dropped in `spot`, or where there is nothing: then it stays, at most on the monitor it ended up on.
pub(super) unsafe fn dropped_on(w: HWND, spot: Option<(HWND, scroll::Drop)>) {
    use scroll::Drop;
    STATE.with_borrow_mut(|s| {
        let at = |s: &State, w: HWND| s.order.iter().position(|o| o.w == w);
        let Some(i) = at(s, w) else { return };
        let target = spot.and_then(|(o, drop)| Some((o, at(s, o)?, drop)));
        let home = target.and_then(|(_, j, _)| s.order[j].home).or_else(|| Some(monitor(w)?.0));
        let moved = home != s.order[i].home;
        match target {
            Some((_, j, Drop::Swap)) if !moved => {
                s.order.swap(i, j);
                trade_slots(s, i, j);
            }
            Some((other, _, drop @ (Drop::Above | Drop::Below))) => stack_on(s, w, other, drop == Drop::Below),
            Some((other, _, drop)) => alone(s, w, Some(other), drop == Drop::Before),
            None if moved => alone(s, w, None, false),
            None => {}
        }
        if let Some(i) = at(s, w) {
            s.order[i].home = home;
        }
        s.moved_at = GetTickCount64();
    });
}

/// Stacks `w` in the column of `other`, right above or below it.
fn stack_on(s: &mut State, w: HWND, other: HWND, below: bool) {
    let Some(from) = s.order.iter().position(|o| o.w == w) else { return };
    let win = s.order.remove(from);
    let Some(at) = s.order.iter().position(|o| o.w == other) else { return s.order.insert(from, win) };
    let (column, share, entering) = (s.order[at].column, s.order[at].share, win.column != s.order[at].column);
    s.order.insert(if below { at + 1 } else { at }, Win { column, share, ..win });
    if entering {
        // the column is split into equal parts again
        s.order.iter_mut().filter(|o| o.column == column).for_each(|o| o.part = scroll::EVEN);
    }
}

/// A stacked window that does not fit its column gets one of its own instead of leaving the strip. False if it is alone.
pub(super) fn leave_if_stacked(s: &mut State, i: usize) -> bool {
    let stacked = strip::scrolling(s) && shared(s, s.order[i].column);
    if stacked {
        s.order[i].column = s.fresh_column();
    }
    stacked
}

/// Keeps the width and height given to the window `w` by hand; `was` is the place it had.
pub(super) unsafe fn keep_size(s: &mut State, open: &[HWND], w: HWND, was: Rect, now: Rect) {
    let Some((area, columns, c, r)) = find(s, open, w) else { return };
    let inner = layout::inset(area.work, area.gap);
    let width = now[2] - now[0];
    if width != was[2] - was[0] {
        let share = scroll::share_of(width, inner[2] - inner[0], area.gap);
        set_share(s, w, |_| share);
    }
    let rows: Vec<(i32, i32)> = columns[c].iter().map(|&i| (area.wins[i].part, area.wins[i].min[1])).collect();
    let mut sizes: Vec<i32> = scroll::heights(&rows, inner[3] - inner[1], area.gap).iter().map(|h| h.1 - h.0).collect();
    if rows.len() < 2 || now[3] - now[1] == was[3] - was[1] {
        return;
    }
    scroll::pull(&mut sizes, r, true, was[1] - now[1]);
    scroll::pull(&mut sizes, r, false, now[3] - was[3]);
    for (&i, size) in columns[c].iter().zip(sizes) {
        if let Some(o) = s.order.iter_mut().find(|o| o.w == area.wins[i].w) {
            o.part = size;
        }
    }
}

/// Changes the width of the whole column of `w`.
pub(super) fn set_share(s: &mut State, w: HWND, f: impl Fn(i32) -> i32) {
    let Some((column, share)) = s.order.iter().find(|o| o.w == w).map(|o| (o.column, f(o.share))) else { return };
    s.order.iter_mut().filter(|o| o.column == column).for_each(|o| o.share = share);
}
