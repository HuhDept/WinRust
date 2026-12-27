//! Mouse editing in Start. All three layouts paint the field with their own rectangle and font.
use super::*;
use unicode_segmentation::UnicodeSegmentation;

#[derive(Clone, Copy)]
struct View {
    field: RECT,
    origin: i32,
    font: LOGFONTW,
}

#[derive(Clone, Copy)]
enum Action {
    Click, Extend, Word, Words(usize, usize), Line, Context,
}

thread_local! {
    static VIEW: Cell<Option<View>> = const { Cell::new(None) };
    static HELD: Cell<Option<(i32, Action)>> = const { Cell::new(None) };
    static DOUBLE: Cell<Option<(u32, i32, i32)>> = const { Cell::new(None) };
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

/// Return both the nearest caret and the grapheme under the pointer. The right half of a
/// word's last letter places the caret after the word but still belongs to that word.
fn hit(query: &str, x: i32, width: impl Fn(&str) -> i32) -> (usize, Option<usize>) {
    if x < 0 { return (0, None) }
    let stops: Vec<_> = query.grapheme_indices(true).map(|(i, _)| i).chain([query.len()]).collect();
    let n = stops.partition_point(|&i| width(&query[..i]) <= x);
    if n == stops.len() { return (query.len(), None) }
    let (a, b) = (stops[n - 1], stops[n]);
    let caret = if 2 * x < width(&query[..a]) + width(&query[..b]) { a } else { b };
    (caret, Some(a))
}

fn select(view: View, x: i32, action: Action, width: impl Fn(&str) -> i32) -> Action {
    QUERY.with_borrow(|q| {
        let (caret, under) = if x < view.field.left { (0, None) } else if x >= view.field.right { (q.len(), None) } else {
            hit(q, x - view.origin, width)
        };
        let range = |a, b| {
            move_caret(q, a, false);
            move_caret(q, b, true);
        };
        match action {
            Action::Word => {
                if let Some((a, b)) = under.and_then(|i| words::at(q, i)) {
                    range(a, b);
                    return Action::Words(a, b);
                }
                move_caret(q, caret, false);
            }
            Action::Words(a, b) if q.is_char_boundary(a) && q.is_char_boundary(b) => {
                let (left, right) = under.and_then(|i| words::at(q, i)).unwrap_or((caret, caret));
                if left < a || right > b { DOUBLE.set(None); } // a drag breaks the triple-click sequence
                if left < a { range(b, left); } else { range(a, b.max(right)); }
                return action;
            }
            Action::Line => { range(0, q.len()); return action; }
            Action::Context if under.is_some_and(|i| selection(q).is_some_and(|(a, b)| (a..b).contains(&i))) => {}
            _ => move_caret(q, caret, matches!(action, Action::Extend)),
        }
        Action::Extend
    })
}

unsafe fn locate(hw: HWND, view: View, x: i32, action: Action) -> Action {
    let dc = GetDC(hw);
    if dc.is_null() { return action }
    let font = CreateFontIndirectW(&view.font);
    let mut next = action;
    if !font.is_null() {
        let old = SelectObject(dc, font);
        let state = || QUERY.with_borrow(|q| (query_caret(q), selection(q)));
        let before = state();
        next = select(view, x, action, |s| winrust_common::dwrite::measure_text(dc, s, 0, DT_SINGLELINE | DT_NOPREFIX).0);
        SelectObject(dc, old);
        DeleteObject(font);
        if before != state() { InvalidateRect(hw, &view.field, 0); }
    }
    ReleaseDC(hw, dc);
    next
}

pub(in crate::fly) fn inside(x: i32, y: i32) -> bool {
    let Some(View { field: r, .. }) = VIEW.get() else { return false };
    x >= r.left && x < r.right && y >= r.top && y < r.bottom && show_start_search() && OPEN_PIN_GROUP.get().is_none()
}

pub(super) unsafe fn message(hw: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    match msg {
        WM_SETCURSOR if wp == hw as usize && lp as u16 == HTCLIENT as u16 => {
            let mut pt = POINT::default();
            if GetCursorPos(&mut pt) != 0 && ScreenToClient(hw, &mut pt) != 0 && inside(pt.x, pt.y) {
                SetCursor(LoadCursorW(null_mut(), IDC_IBEAM));
                return Some(1);
            }
        }
        WM_CONTEXTMENU if lp == -1 && show_start_search() && OPEN_PIN_GROUP.get().is_none() => {
            history::break_group();
            menu::show(hw, None);
            return Some(0);
        }
        WM_KEYDOWN | WM_CHAR | WM_KILLFOCUS | WM_RBUTTONDOWN | WM_CANCELMODE | WM_IME_STARTCOMPOSITION => {
            DOUBLE.set(None);
            cancel(hw);
        }
        _ => {}
    }
    None
}

pub(in crate::fly) unsafe fn context(hw: HWND, x: i32, y: i32) {
    let Some(view) = VIEW.get() else { return };
    if composing() { return }
    if GetActiveWindow() == hw && GetFocus().is_null() { SetFocus(hw); }
    history::break_group();
    locate(hw, view, x, Action::Context);
    menu::show(hw, Some(POINT { x, y }));
}

pub(in crate::fly) unsafe fn press(hw: HWND, x: i32, y: i32, wp: WPARAM, double: bool) {
    let last = DOUBLE.take();
    if composing() || !inside(x, y) { return }
    let Some(view) = VIEW.get() else { return };
    let now = GetMessageTime() as u32;
    let action = if wp & 4 != 0 { // MK_SHIFT
        Action::Extend
    } else if double {
        DOUBLE.set(Some((now, x, y)));
        Action::Word
    } else if wp & 8 != 0 { // MK_CONTROL
        Action::Word
    } else if last.is_some_and(|(t, a, b)| now.wrapping_sub(t) <= GetDoubleClickTime()
        && (a - x).abs() * 2 <= GetSystemMetrics(SM_CXDOUBLECLK)
        && (b - y).abs() * 2 <= GetSystemMetrics(SM_CYDOUBLECLK)) {
        Action::Line
    } else { Action::Click };
    history::break_group();
    let mode = locate(hw, view, x, action);
    SetCapture(hw);
    HELD.set((GetCapture() == hw).then_some((x, mode)));
}

pub(in crate::fly) unsafe fn drag(hw: HWND, x: i32, held: bool) -> bool {
    let Some((last, mode)) = HELD.get() else { return false };
    if x != last && let Some(view) = VIEW.get() && !composing() {
        let next = locate(hw, view, x, mode);
        HELD.set(Some((x, next)));
    }
    if !held { cancel(hw); }
    true
}

pub(super) fn forget() {
    HELD.set(None);
}

pub(super) unsafe fn cancel(hw: HWND) {
    if HELD.take().is_some() && GetCapture() == hw { ReleaseCapture(); }
}

pub(in crate::fly) unsafe fn close(hw: HWND) {
    cancel(hw);
    DOUBLE.set(None);
    history::clear();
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
    fn double_click_tracks_the_glyph_and_drag_extends_by_whole_words() {
        reset();
        QUERY.set("я go я".into());
        let v = field(20);
        let mode = select(v, 59, Action::Word, width); // last pixel of 'o', caret would be on the space
        let selected = || QUERY.with_borrow(|q| selection(q).map(|(a, b)| q[a..b].to_owned()).unwrap());
        assert_eq!(selected(), "go");
        DOUBLE.set(Some((1, 59, 0)));
        select(v, 22, mode, width);
        assert!(DOUBLE.get().is_none());
        assert_eq!(selected(), "я go");
        select(v, 72, mode, width);
        assert_eq!(selected(), "go я");
        select(v, 45, mode, width);
        assert_eq!(selected(), "go");
        select(v, 45, Action::Line, width);
        assert_eq!(selected(), "я go я");
    }

    #[test]
    fn a_context_click_preserves_selected_graphemes_only_inside_the_range() {
        reset();
        QUERY.set("a 👩‍💻".into());
        let v = field(20);
        select(v, 44, Action::Word, width);
        select(v, 69, Action::Context, width);
        assert_eq!(QUERY.with_borrow(|q| selection(q)), Some((2, "a 👩‍💻".len())));
        select(v, 22, Action::Context, width);
        assert_eq!(QUERY.with_borrow(|q| selection(q)), None);
        assert_eq!(QUERY.with_borrow(|q| query_caret(q)), 0);
    }

    #[test]
    fn drag_across_the_anchor_replaces_only_the_marked_text() {
        reset();
        QUERY.set("iЯ😀Z".into());
        let v = field(20);
        select(v, 33, Action::Click, width); // after Я
        select(v, 44, Action::Extend, width); // right half of the emoji
        assert_eq!(QUERY.with_borrow(|q| selection(q)), Some((3, 7)));
        select(v, 24, Action::Extend, width); // cross the anchor
        assert_eq!(QUERY.with_borrow(|q| selection(q)), Some((1, 3)));
        assert!(query_char('X' as u32));
        assert_eq!(QUERY.with_borrow(Clone::clone), "iX😀Z");
    }

    #[test]
    fn scrolled_click_and_drag_beyond_either_edge() {
        reset();
        QUERY.set("0123456789".into());
        let v = field(-20);
        select(v, 30, Action::Click, width);
        assert_eq!(QUERY.with_borrow(|q| query_caret(q)), 5);
        assert_eq!(scroll(40, 60, 50, || 100), 40);
        select(v, 90, Action::Extend, width);
        assert_eq!(QUERY.with_borrow(|q| selection(q)), Some((5, 10)));
        select(v, -1, Action::Extend, width);
        assert_eq!(QUERY.with_borrow(|q| selection(q)), Some((0, 5)));
        assert_eq!(scroll(40, 60, 0, || 100), 0);
        assert_eq!(scroll(40, 60, 20, || 30), 0);
    }

    #[test]
    fn click_clears_select_all_and_cut_waits_for_the_clipboard() {
        reset();
        QUERY.set("red blue".into());
        query_char(1);
        select(field(20), 50, Action::Click, width);
        assert!(!copy_selection(false, |_| panic!("no selection")));
        select(field(20), 20, Action::Extend, width);
        assert!(!copy_selection(false, |s| { assert_eq!(s, "red"); true }));
        assert!(!copy_selection(true, |_| false));
        assert_eq!(QUERY.with_borrow(|q| selection(q)), Some((0, 3)));
        assert!(copy_selection(true, |s| s == "red"));
        assert_eq!(QUERY.with_borrow(Clone::clone), " blue");
    }
}
