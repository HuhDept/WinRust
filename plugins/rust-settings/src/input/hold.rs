//! Switches and choices in the hand (Oxid glass): they act when they are let go, so they can be dragged as well as clicked.

use super::*;
use glass::drops::{self, HELD, Held, Kind};

thread_local! {
    static PRESSED: std::cell::Cell<Option<(LPARAM, i32)>> = const { std::cell::Cell::new(None) }; // where it was pressed
    static LET_GO: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub(crate) fn on() -> bool { HELD.get().is_some() }

/// The button went down: true when it took hold of a control.
pub(crate) unsafe fn press(hwnd: HWND, lp: LPARAM) -> bool {
    let (x, y) = (lp as i16 as i32, (lp >> 16) as i16 as i32);
    if LET_GO.get() { return false; }
    if y < APP.with_borrow(|a| HEAD * a.dpi / 96) { return false; } // the header covers what was scrolled under it
    let Some((id, _)) = drops::spot_at(x, y) else { return false };
    HELD.set(Some(Held { id, x, moved: false }));
    PRESSED.set(Some((lp, x)));
    unsafe {
        SetCapture(hwnd);
        InvalidateRect(hwnd, null(), 0);
    }
    true
}

/// The pointer moved: true while a control is in the hand.
pub(crate) unsafe fn drag(hwnd: HWND, x: i32) -> bool {
    let (Some(h), Some((_, from))) = (HELD.get(), PRESSED.get()) else { return false };
    HELD.set(Some(Held { x, moved: h.moved || (x - from).abs() > unsafe { GetSystemMetrics(SM_CXDRAG) }, ..h }));
    unsafe { InvalidateRect(hwnd, null(), 0) };
    true
}

/// What letting go at `x` does to a control: `Some(i)` picks choice `i`, for a switch any number turns it.
fn outcome(kind: Kind, at: RECT, x: i32, moved: bool) -> Option<usize> {
    match kind {
        Kind::Switch(on) => (!moved || (x > (at.left + at.right) / 2) != on).then_some(0),
        Kind::Choice(n, cur) => Some(drops::cell(at, n, x)).filter(|i| Some(*i) != cur),
    }
}

/// The button went up: true when a control was in the hand.
pub(crate) unsafe fn release(hwnd: HWND) -> bool {
    let (Some(h), Some((lp, _))) = (HELD.take(), PRESSED.take()) else { return false };
    unsafe {
        ReleaseCapture();
        if let Some((s, i)) = drops::spot(h.id).and_then(|s| Some((s, outcome(s.kind, s.at, h.x, h.moved)?))) {
            if matches!(s.kind, Kind::Switch(_)) {
                LET_GO.set(true);
                on_lbuttondown(hwnd, lp); // the row does what a click on it always did
                LET_GO.set(false);
            } else {
                pick(hwnd, h.id, i);
            }
        }
        InvalidateRect(hwnd, null(), 0);
    }
    true
}

pub(crate) fn lost() -> bool { PRESSED.take(); HELD.take().is_some() }

/// A key on the choices of row `i`: Left and Right go to the next one, Enter and Space round them. False: it has none.
pub(crate) unsafe fn key(hwnd: HWND, i: usize, k: VIRTUAL_KEY) -> bool {
    let Some(Kind::Choice(n, cur)) = drops::spot(i).map(|s| s.kind) else { return false };
    let to = match (k, cur) {
        (VK_LEFT, Some(c)) => c.saturating_sub(1),
        (VK_RIGHT, Some(c)) => (c + 1).min(n - 1),
        (VK_RETURN | VK_SPACE, Some(c)) => (c + 1) % n,
        (VK_TAB, _) => return false,
        _ => 0,
    };
    if Some(to) != cur { unsafe { pick(hwnd, i, to) } }
    true
}

unsafe fn pick(hwnd: HWND, row: usize, i: usize) {
    let op = APP.with_borrow(|a| match a.pages.get(a.page)?.rows.get(row)? {
        Row::Cycle(_, _, op) => Some(*op),
        Row::Hint(inner, _) => if let Row::Cycle(_, _, op) = inner.as_ref() { Some(*op) } else { None },
        _ => None,
    });
    if let Some(op) = op { unsafe { choose(hwnd, op, i) } }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_click_turns_a_switch_once_and_a_drag_only_to_the_other_side() {
        let at = RECT { left: 100, top: 0, right: 142, bottom: 24 };
        for on in [false, true] {
            let (here, there) = if on { (135, 105) } else { (105, 135) };
            for x in [here, there] { assert_eq!(outcome(Kind::Switch(on), at, x, false), Some(0)); }
            assert_eq!(outcome(Kind::Switch(on), at, there, true), Some(0));
            assert_eq!(outcome(Kind::Switch(on), at, here, true), None, "brought back: nothing changes");
        }
    }

    #[test]
    fn letting_go_on_the_chosen_one_changes_nothing() {
        let at = RECT { left: 100, top: 0, right: 400, bottom: 34 };
        let k = Kind::Choice(3, Some(1));
        assert_eq!([150, 250, 350, 900].map(|x| outcome(k, at, x, true)), [Some(0), None, Some(2), Some(2)]);
    }
}
