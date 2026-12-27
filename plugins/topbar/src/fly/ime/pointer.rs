//! Mouse editing in Start. All three layouts paint the field with their own rectangle and font.
use super::*;

#[derive(Clone, Copy)]
struct View {
    field: RECT,
    origin: i32,
    font: LOGFONTW,
}

thread_local! {
    static VIEW: Cell<Option<View>> = const { Cell::new(None) };
    static DRAG_X: Cell<Option<i32>> = const { Cell::new(None) };
}

/// Keep the visible text still when clicking in a long, horizontally scrolled query.
fn scroll(previous: i32, room: i32, caret: i32, full_width: impl FnOnce() -> i32) -> i32 {
    if caret > previous + room { return caret - room }
    if previous == 0 { return 0 }
    previous.min(caret).min((full_width() - room).max(0))
}

pub(super) unsafe fn origin(dc: HDC, field: RECT, caret: i32, full_width: impl FnOnce() -> i32) -> i32 {
    let previous = VIEW.get().map_or(0, |v| v.field.left - v.origin);
    let room = (field.right - field.left - sc(2)).max(0);
    let origin = field.left - scroll(previous, room, caret, full_width);
    // The Mac layout deletes its font after painting. Keep the description, never the handle.
    let mut font = LOGFONTW::default();
    let got = GetObjectW(GetCurrentObject(dc, OBJ_FONT as u32), size_of::<LOGFONTW>() as i32, (&mut font as *mut LOGFONTW).cast());
    VIEW.set((got != 0).then_some(View { field, origin, font }));
    origin
}

/// Find the nearest caret stop using the same prefix widths as the painted caret.
fn hit(query: &str, x: i32, width: impl Fn(&str) -> i32) -> usize {
    let (mut lo, mut hi) = (0, query.len());
    while lo < hi {
        let i = query.floor_char_boundary(lo + (hi - lo) / 2);
        let j = next_boundary(query, i);
        if 2 * x < width(&query[..i]) + width(&query[..j]) { hi = i } else { lo = j }
    }
    lo
}

fn select(view: View, x: i32, extend: bool, width: impl Fn(&str) -> i32) -> bool {
    QUERY.with_borrow(|query| {
        let pos = if x < view.field.left { 0 } else if x >= view.field.right { query.len() } else {
            hit(query, x - view.origin, width)
        };
        let changed = pos != query_caret(query) || (!extend && selection(query).is_some());
        move_caret(query, pos, extend);
        changed
    })
}

unsafe fn locate(hw: HWND, view: View, x: i32, extend: bool) {
    let dc = GetDC(hw);
    if dc.is_null() { return }
    let font = CreateFontIndirectW(&view.font);
    if !font.is_null() {
        let old = SelectObject(dc, font);
        let changed = select(view, x, extend, |s| winrust_common::dwrite::measure_text(dc, s, 0, DT_SINGLELINE | DT_NOPREFIX).0);
        SelectObject(dc, old);
        DeleteObject(font);
        if changed { InvalidateRect(hw, &view.field, 0); }
    }
    ReleaseDC(hw, dc);
}

pub(in crate::fly) unsafe fn press(hw: HWND, x: i32, y: i32, shift: bool) {
    let Some(view) = VIEW.get() else { return };
    let r = view.field;
    if composing() || !show_start_search() || x < r.left || x >= r.right || y < r.top || y >= r.bottom { return }
    locate(hw, view, x, shift);
    SetCapture(hw);
    DRAG_X.set((GetCapture() == hw).then_some(x));
}

pub(in crate::fly) unsafe fn drag(hw: HWND, x: i32, held: bool) -> bool {
    let Some(last) = DRAG_X.get() else { return false };
    if x != last && let Some(view) = VIEW.get() && !composing() {
        DRAG_X.set(Some(x));
        locate(hw, view, x, true);
    }
    if !held { cancel(hw); }
    true
}

pub(super) fn forget() {
    DRAG_X.set(None);
}

pub(super) unsafe fn cancel(hw: HWND) {
    if DRAG_X.take().is_some() && GetCapture() == hw { ReleaseCapture(); }
}

pub(in crate::fly) unsafe fn close(hw: HWND) {
    cancel(hw);
    VIEW.set(None);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn field(origin: i32) -> View {
        View { field: RECT { left: 20, right: 80, top: 0, bottom: 30 }, origin, font: LOGFONTW::default() }
    }

    fn width(s: &str) -> i32 {
        s.chars().map(|c| match c { 'i' => 4, '😀' => 18, _ => 10 }).sum()
    }

    #[test]
    fn drag_across_the_anchor_replaces_only_the_marked_text() {
        reset();
        QUERY.set("iЯ😀Z".into());
        let v = field(20);
        select(v, 33, false, width); // after Я
        select(v, 44, true, width); // right half of the emoji
        assert_eq!(QUERY.with_borrow(|q| selection(q)), Some((3, 7)));
        select(v, 24, true, width); // cross the anchor
        assert_eq!(QUERY.with_borrow(|q| selection(q)), Some((1, 3)));
        assert!(query_char('X' as u32));
        assert_eq!(QUERY.with_borrow(Clone::clone), "iX😀Z");
    }

    #[test]
    fn scrolled_click_and_drag_beyond_either_edge() {
        reset();
        QUERY.set("0123456789".into());
        let v = field(-20);
        select(v, 30, false, width);
        assert_eq!(QUERY.with_borrow(|q| query_caret(q)), 5);
        assert_eq!(scroll(40, 60, 50, || 100), 40);
        select(v, 90, true, width);
        assert_eq!(QUERY.with_borrow(|q| selection(q)), Some((5, 10)));
        select(v, -1, true, width);
        assert_eq!(QUERY.with_borrow(|q| selection(q)), Some((0, 5)));
        assert_eq!(scroll(40, 60, 0, || 100), 0);
        assert_eq!(scroll(40, 60, 20, || 30), 0);
    }

    #[test]
    fn click_clears_select_all_and_cut_waits_for_the_clipboard() {
        reset();
        QUERY.set("red blue".into());
        query_char(1);
        select(field(20), 50, false, width);
        assert!(!copy_selection(false, |_| panic!("no selection")));
        select(field(20), 20, true, width);
        assert!(!copy_selection(false, |s| { assert_eq!(s, "red"); true }));
        assert!(!copy_selection(true, |_| false));
        assert_eq!(QUERY.with_borrow(|q| selection(q)), Some((0, 3)));
        assert!(copy_selection(true, |s| s == "red"));
        assert_eq!(QUERY.with_borrow(Clone::clone), " blue");
    }
}
