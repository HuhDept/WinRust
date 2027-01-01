//! Oxid Start pinned-tile drag: hit to pin resolution and top-level reorder.

use super::*;
use crate::start_pins::StartItem;

/// The pin a Start hit stands for, matched by path rather than by row number or tile index.
pub(in crate::fly) fn pin_at(hit: Option<(RECT, Act)>, seg_at: usize, query_empty: bool) -> Option<usize> {
    if !query_empty {
        return None;
    }
    let path = match hit.map(|(_, a)| a)? {
        Act::Fav(i) => APPS.lock().unwrap().get(i).map(|e| e.path_str.clone())?,
        Act::App(i) if i < seg_at => {
            let f = filtered();
            APPS.lock().unwrap().get(*f.get(i)?).map(|e| e.path_str.clone())?
        }
        _ => return None,
    };
    lock_pins()
        .items
        .iter()
        .position(|it| matches!(it, StartItem::App(p) if p.eq_ignore_ascii_case(&path)))
}

#[derive(Clone, Copy)]
pub(in crate::fly) struct Drag {
    pub hw: HWND,
    pub from: usize,
    pub act: Act,
    pub rc: RECT,
    pub down: (i32, i32),
    pub cur: (i32, i32),
    pub active: bool,
}

thread_local! { static DRAG: Cell<Option<Drag>> = const { Cell::new(None) }; }

pub(in crate::fly) fn get() -> Option<Drag> {
    DRAG.get()
}

pub(in crate::fly) fn take() -> Option<Drag> {
    DRAG.take()
}

fn release(hw: HWND) {
    unsafe {
        if !hw.is_null() && GetCapture() == hw {
            ReleaseCapture();
        }
    }
}

/// Clears the drag and its capture without committing or launching.
pub(in crate::fly) fn cancel() {
    if let Some(d) = DRAG.take() {
        release(d.hw);
    }
}

/// Starts a drag on a pinned tile or "Pinned" row; None leaves the click to launch immediately.
pub(in crate::fly) fn down(hit: Option<(RECT, Act)>, hw: HWND, x: i32, y: i32) -> Option<Drag> {
    if !crate::start_mac() {
        return None;
    }
    let (rc, act) = hit?;
    let from = pin_at(hit, SEG.get().at, QUERY.with_borrow(|q| q.is_empty()))?;
    let d = Drag { hw, from, act, rc, down: (x, y), cur: (x, y), active: false };
    DRAG.set(Some(d));
    unsafe { SetCapture(hw) };
    Some(d)
}

/// Returns true when this move crossed the drag threshold.
pub(in crate::fly) fn moved(d: &mut Drag, x: i32, y: i32) -> bool {
    d.cur = (x, y);
    let started = !d.active && drag_crossed(d.down, d.cur);
    d.active |= started;
    DRAG.set(Some(*d)); // keep the cursor current for the drop highlight
    started
}

/// Reorders the pins for a drag released at `(x, y)`; returns true when the order changed.
pub(in crate::fly) fn commit(d: Drag, x: i32, y: i32) -> bool {
    if !d.active {
        return false;
    }
    let drop = pin_at(act_at(Kind::Start, x, y), SEG.get().at, QUERY.with_borrow(|q| q.is_empty()));
    let Some(to) = drop.filter(|&to| to != d.from) else { return false };
    let mut layout = lock_pins();
    let changed = layout.reorder_top(d.from, to);
    if changed {
        crate::fly::PINNED_GEN.set(crate::fly::PINNED_GEN.get().wrapping_add(1));
    }
    changed
}

/// Commits and persists the reordered pins.
pub(in crate::fly) fn up(d: Drag, x: i32, y: i32) -> bool {
    if !commit(d, x, y) {
        return false;
    }
    // shortcut: unit tests keep the reorder in memory; save_pins is covered by pins_io tests
    #[cfg(not(test))]
    save_pins(&lock_pins());
    true
}

pub(in crate::fly) fn on_move(mut d: Drag, wp: WPARAM, x: i32, y: i32) {
    if (wp & 1) == 0 {
        cancel(); // no click when the button is lost
        if d.active {
            up(d, x, y);
        }
    } else if moved(&mut d, x, y) || d.active {
        unsafe { InvalidateRect(d.hw, null(), 0) }; // capture is already held from down
    }
}

pub(in crate::fly) fn on_up(d: Drag, hw: HWND, x: i32, y: i32) {
    cancel(); // clear before ReleaseCapture so WM_CAPTURECHANGED cannot finish twice
    release(hw);
    if d.active {
        up(d, x, y);
    } else {
        unsafe { run_act(d.act, d.rc, x) };
    }
    if FLY.get().is_some() {
        unsafe { InvalidateRect(hw, null(), 0) };
    }
}

/// Rect of the pin under an active drag, for the drop highlight.
pub(in crate::fly) fn target_rc() -> Option<RECT> {
    let d = get()?;
    if !d.active {
        return None;
    }
    let hit = act_at(Kind::Start, d.cur.0, d.cur.1)?;
    pin_at(Some(hit), SEG.get().at, QUERY.with_borrow(|q| q.is_empty()))?;
    Some(hit.0)
}
