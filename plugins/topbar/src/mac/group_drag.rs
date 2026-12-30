//! topbar: an icon of the Oxid dock dragged onto another. Past it, the two change places; held over it for a moment, they
//! become a group when it is let go.
use super::*;

const HOLD_MS: u64 = 380;
const PAST: f32 = 0.7; // this far into the next one's cell, the icon in hand takes its place

thread_local! { static ONTO: RefCell<Option<(DragButton, u64)>> = const { RefCell::new(None) }; } // the icon under the one in hand, since when

/// What the icon of cell `from` does with its middle at `u` of cell `to`: the cell it moves to, and whether it is over `to`.
fn step(from: i32, to: i32, u: f32) -> (Option<i32>, bool) {
    if from == to {
        return (None, false);
    }
    let dir = (to - from).signum();
    let into = if dir > 0 { u } else { 1.0 - u };
    let at = if into >= PAST { to } else { to - dir };
    ((at != from).then_some(at), into < PAST)
}

/// The icon `key` is at `x` now: the button whose place it takes, if any.
pub(crate) unsafe fn track(bar: HWND, key: &DragButton, x: i32, y: i32, grab: i32) -> Option<DragButton> {
    let l = bar_layout(bar);
    let x = x - grab + l.bw / 2; // by its middle, not by where it was taken
    let hit = drag_target(bar, x, y);
    if !groups::on() {
        return hit;
    }
    let place = |k: &DragButton| (1..primary_n() as i32).find(|&i| button_key(i).as_ref() == Some(k));
    let found = hit.and_then(|to| Some((place(key)?, place(&to)?)));
    let Some((from, to)) = found else {
        ONTO.set(None);
        return None;
    };
    let (go, over) = step(from, to, (x - l.btn_pos(to)) as f32 / l.bw.max(1) as f32);
    let onto = button_key(to).filter(|_| over && go.is_none() && !groups::is_group(key));
    ONTO.with_borrow_mut(|o| if o.as_ref().map(|o| &o.0) != onto.as_ref() { *o = onto.map(|k| (k, now_ms())) });
    go.and_then(button_key)
}

/// Nothing is in hand any more: the icon it was over, and whether long enough to make a group.
pub(crate) unsafe fn drop() -> Option<(DragButton, bool)> {
    let (key, since) = ONTO.take()?;
    Some((key, now_ms().saturating_sub(since) >= HOLD_MS))
}

/// How far the plate behind `key` has grown (0..1): it shows that letting go makes a group.
pub(super) unsafe fn ring(key: &Option<DragButton>) -> f32 {
    ONTO.with_borrow(|o| {
        let Some((k, since)) = o.as_ref().filter(|_| !second::lent()) else { return 0.0 };
        if Some(k) != key.as_ref() {
            return 0.0;
        }
        let t = (now_ms().saturating_sub(*since) as f32 - HOLD_MS as f32) / 160.0;
        if t < 1.0 { BUSY.set(true); }
        if winrust_common::motion::enabled() { let u = 1.0 - t.clamp(0.0, 1.0); 1.0 - u * u * u } else { (t >= 0.0) as i32 as f32 }
    })
}

#[test]
fn an_icon_moves_past_another_or_waits_over_it() {
    assert_eq!(step(2, 2, 0.9), (None, false)); // its own place
    assert_eq!(step(2, 3, 0.1), (None, true)); // over the next one
    assert_eq!(step(2, 3, 0.75), (Some(3), false)); // past it
    assert_eq!(step(2, 1, 0.9), (None, true)); // the same to the left
    assert_eq!(step(2, 1, 0.2), (Some(1), false));
    assert_eq!(step(2, 5, 0.3), (Some(4), true)); // a quick move: up to the one it is over, then it waits there
    assert_eq!(step(5, 2, 0.6), (Some(3), true));
    // and having moved, it stays: no flutter between two places
    assert_eq!(step(3, 3, 0.75), (None, false));
}
