//! Dragging a window's card onto a desktop tile sends the window there.

use super::*;

#[derive(Clone, Copy)]
struct Drag {
    w: HWND,
    from: (i32, i32),
    moving: bool,
}

thread_local! {
    static DRAG: Cell<Option<Drag>> = const { Cell::new(None) };
}

/// Where a card dropped on `hit` goes: another desktop, or a new one (`count`).
pub(super) fn target(hit: Option<Hit>, cur: usize, count: usize) -> Option<usize> {
    match hit? {
        Hit::Desk(i) | Hit::Close(i) if i != cur => Some(i),
        Hit::New => Some(count),
        _ => None,
    }
}

fn far(a: (i32, i32), b: (i32, i32), slack: i32) -> bool { (a.0 - b.0).abs() > slack || (a.1 - b.1).abs() > slack }

pub(super) unsafe fn press(sw: HWND, x: i32, y: i32) {
    let card = SW_CARDS.with_borrow(|(r, _)| thumbs::card_at(r, x, y).filter(|&k| !strip::inside(&thumbs::close_rect(&r[k]), x, y)));
    let w = card.and_then(|k| SW.with_borrow(|(v, _)| v.get(k).copied()));
    DRAG.set(w.map(|w| Drag { w, from: (x, y), moving: false }));
    if w.is_some() { SetCapture(sw); }
}

/// True while a card is being dragged.
pub(super) unsafe fn moved(sw: HWND, x: i32, y: i32) -> bool {
    let Some(mut d) = DRAG.get() else { return false };
    if !d.moving && far(d.from, (x, y), sc(8)) {
        d.moving = true;
        DRAG.set(Some(d));
        switcher_hover::cancel(sw);
    }
    if d.moving { SetCursor(LoadCursorW(null_mut(), IDC_SIZEALL)); }
    d.moving
}

pub(super) fn moving() -> bool { DRAG.get().is_some_and(|d| d.moving) }

/// Ends a drag; true when a card was dragged, so the release is no click.
pub(super) unsafe fn release(sw: HWND, x: i32, y: i32) -> bool {
    let Some(d) = DRAG.take() else { return false };
    if GetCapture() == sw { ReleaseCapture(); }
    if !d.moving { return false; }
    let (cur, count) = desks::state();
    let to = target(hit(x, y), cur, count).and_then(|i| if i == count { desks::add() } else { Some(i) });
    if let Some(i) = to {
        desks::send(d.w, i);
        reload(sw);
    } else {
        repaint(sw);
    }
    true
}

pub(super) unsafe fn cancel() {
    if DRAG.take().is_some() && GetCapture() == SWWND.get() { ReleaseCapture(); }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_card_drops_on_another_or_a_new_desktop() {
        assert_eq!(target(Some(Hit::Desk(1)), 0, 2), Some(1));
        assert_eq!(target(Some(Hit::Close(1)), 0, 2), Some(1));
        assert_eq!(target(Some(Hit::Desk(0)), 0, 2), None);
        assert_eq!(target(Some(Hit::New), 0, 2), Some(2));
        assert_eq!(target(None, 0, 2), None);
        assert!(!far((0, 0), (5, 5), 8) && far((0, 0), (0, 9), 8));
    }
}
