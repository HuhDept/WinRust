//! Dragging a window card onto a desktop tile: the ghost, the drop/cancel glide and the pointer handlers.

use super::vd::{VD_KEY, move_window, read_guid};
use super::*;

const DROP_MS: f32 = 110.0; // the ghost landing on a desktop tile
const RETURN_MS: f32 = 90.0; // a cancelled drag gliding back to where the card rests

#[derive(Clone, Copy)]
pub(super) struct Drag {
    pub(super) card: usize,
    pub(super) grab: (i32, i32), // where the pointer held the card at the press
    pub(super) from: (i32, i32), // pointer at the press, for the small move threshold
    pub(super) over: Option<usize>, // desktop tile under the pointer that would take the card
    pub(super) moved: bool, // past the threshold: a drag, not a click
    pub(super) ghost: RECT, // the rect the card is drawn at now
    pub(super) thumb0: Option<RECT>, // where the live preview rested before the drag
    pub(super) drop: Option<Drop>, // release animation under way: landing on a tile, or gliding back
}

#[derive(Clone, Copy)]
pub(super) enum DropKind {
    Move(usize),
    Cancel,
}

#[derive(Clone, Copy)]
pub(super) struct Drop {
    pub(super) kind: DropKind,
    pub(super) t0: u64,
    pub(super) from: RECT,
    pub(super) to: RECT,
    pub(super) from_thumb: Option<RECT>,
    pub(super) to_thumb: Option<RECT>,
}

pub(super) fn ease_drop(p: f32) -> f32 {
    1.0 - (1.0 - p).powi(3)
}

pub(super) fn lerp_rect(a: RECT, b: RECT, t: f32) -> RECT {
    let l = |x: i32, y: i32| (x as f32 + (y - x) as f32 * t).round() as i32;
    RECT { left: l(a.left, b.left), top: l(a.top, b.top), right: l(a.right, b.right), bottom: l(a.bottom, b.bottom) }
}

/// Keeps a live preview at the same relative place when its card is drawn with another rect (a moved or resized ghost).
pub(super) fn map_thumb(dest: RECT, from: RECT, to: RECT) -> RECT {
    let scale = |v: i32, a: i32, b: i32, c: i32, d: i32| {
        let out = c as f32 + (v - a) as f32 * (d - c) as f32 / (b - a).max(1) as f32;
        out.round() as i32
    };
    RECT {
        left: scale(dest.left, from.left, from.right, to.left, to.right),
        top: scale(dest.top, from.top, from.bottom, to.top, to.bottom),
        right: scale(dest.right, from.left, from.right, to.left, to.right),
        bottom: scale(dest.bottom, from.top, from.bottom, to.top, to.bottom),
    }
}

fn same_rect(a: RECT, b: RECT) -> bool {
    (a.left, a.top, a.right, a.bottom) == (b.left, b.top, b.right, b.bottom)
}

pub(super) fn inset_rect(r: RECT, d: i32) -> RECT {
    RECT {
        left: r.left + d,
        top: r.top + d,
        right: (r.right - d).max(r.left + d + 1),
        bottom: (r.bottom - d).max(r.top + d + 1),
    }
}

/// True once the pointer moved at least `threshold` pixels from the press in either axis: a drag, not a click.
pub(super) fn past_drag_threshold(from: (i32, i32), x: i32, y: i32, threshold: i32) -> bool {
    (x - from.0).abs() >= threshold || (y - from.1).abs() >= threshold
}

/// The desktop tile under the pointer that can take the card; the source desktop never takes its own card.
pub(super) fn drop_target(over: Option<usize>, src: Option<usize>) -> Option<usize> {
    over.filter(|&p| Some(p) != src)
}

/// The card ghost: it follows the pointer 1:1 and stays wholly inside `client` with `margin`.
pub(super) fn ghost_rect(r0: RECT, client: RECT, grab: (i32, i32), x: i32, y: i32, margin: i32) -> RECT {
    let (card_w, card_h) = (r0.right - r0.left, r0.bottom - r0.top);
    let min_ox = margin - r0.left;
    let max_ox = (client.right - margin - card_w).max(margin) - r0.left;
    let min_oy = margin - r0.top;
    let max_oy = (client.bottom - margin - card_h).max(margin) - r0.top;
    let ox = (x - r0.left - grab.0).clamp(min_ox, max_ox);
    let oy = (y - r0.top - grab.1).clamp(min_oy, max_oy);
    RECT { left: r0.left + ox, top: r0.top + oy, right: r0.right + ox, bottom: r0.bottom + oy }
}

fn card_thumb0(k: usize) -> Option<RECT> {
    SW_CARDS.with_borrow(|(_, ids)| ids.get(k).and_then(|t| t.as_ref()).map(|t| t.destination))
}

fn place_drag_thumb(k: usize, dest: Option<RECT>) {
    SW_CARDS.with_borrow_mut(|(_, ids)| {
        if let Some(t) = ids.get_mut(k) {
            unsafe { thumbs::place_thumb(t, dest) };
        }
    });
}

/// A live preview that arrives mid-drag goes to the dragged card's ghost, not to its resting rect.
pub(crate) unsafe fn sync_drag_thumb(k: usize) {
    let Some(d) = DRAG.get() else { return };
    if d.card != k || !d.moved || d.drop.is_some() {
        return;
    }
    let Some(r0) = SW_CARDS.with_borrow(|(rects, _)| rects.get(k).copied()) else { return };
    place_drag_thumb(k, card_thumb0(k).map(|t| map_thumb(t, r0, d.ghost)));
}

pub(crate) unsafe fn on_lbutton_down(sw: HWND, card: Option<usize>, panel: Option<usize>, x: i32, y: i32) {
    SW_CLOSE_PRESS.set(None);
    if gliding() {
        return;
    }
    if let Some(k) = card {
        let Some(r0) = SW_CARDS.with_borrow(|(rects, _)| rects.get(k).copied()) else {
            DRAG.set(None);
            return;
        };
        DRAG.set(Some(Drag {
            card: k,
            grab: (x - r0.left, y - r0.top),
            from: (x, y),
            over: None,
            moved: false,
            ghost: r0,
            thumb0: card_thumb0(k),
            drop: None,
        }));
        SetCapture(sw);
        InvalidateRect(sw, null(), 0);
    } else {
        DRAG.set(None);
        PANEL_PRESS.set(panel);
    }
}

pub(crate) unsafe fn on_mouse_move(sw: HWND, x: i32, y: i32) {
    let Some(mut d) = DRAG.get() else { return };
    if d.drop.is_some() {
        return;
    }
    if !d.moved {
        if !past_drag_threshold(d.from, x, y, sc(6)) {
            return;
        }
        d.moved = true;
        if d.thumb0.is_none() {
            d.thumb0 = card_thumb0(d.card);
        }
    }
    let Some(r0) = SW_CARDS.with_borrow(|(rects, _)| rects.get(d.card).copied()) else { return };
    let mut client: RECT = zeroed();
    GetClientRect(sw, &mut client);
    d.ghost = ghost_rect(r0, client, d.grab, x, y, sc(4));
    place_drag_thumb(d.card, d.thumb0.map(|t| map_thumb(t, r0, d.ghost)));
    let src = CARD_DESK.with_borrow(|c| c.get(d.card).copied());
    d.over = drop_target(panel_at(x, y), src);
    DRAG.set(Some(d));
    InvalidateRect(sw, null(), 0);
}

pub(crate) unsafe fn on_lbutton_up(sw: HWND, x: i32, y: i32) {
    let drag = DRAG.take();
    let press = PANEL_PRESS.take();
    if GetCapture() == sw {
        ReleaseCapture();
    }
    if let Some(d) = drag {
        if d.drop.is_some() {
            DRAG.set(Some(d));
            return;
        }
        if d.moved {
            let r0 = SW_CARDS.with_borrow(|(rects, _)| rects.get(d.card).copied()).unwrap_or(d.ghost);
            let src = CARD_DESK.with_borrow(|c| c.get(d.card).copied());
            let over = drop_target(panel_at(x, y), src);
            let now = now_ms();
            let from_thumb = d.thumb0.map(|t| map_thumb(t, r0, d.ghost));
            let to_preview = over.and_then(|to| PANELS.with_borrow(|ps| ps.get(to).map(|q| q.preview)));
            let mut d2 = d;
            match (over, to_preview) {
                (Some(to), Some(preview)) => {
                    let to_rect = inset_rect(preview, sc(3));
                    let to_thumb = d.thumb0.map(|t| map_thumb(t, r0, to_rect));
                    d2.over = Some(to);
                    d2.drop = Some(Drop { kind: DropKind::Move(to), t0: now, from: d.ghost, to: to_rect, from_thumb, to_thumb });
                }
                _ => {
                    d2.over = None;
                    d2.drop = Some(Drop { kind: DropKind::Cancel, t0: now, from: d.ghost, to: r0, from_thumb, to_thumb: d.thumb0 });
                }
            }
            DRAG.set(Some(d2));
            SetTimer(sw, ANIM_TIMER, 16, None);
            InvalidateRect(sw, null(), 0);
            return;
        }
        // a click, not a drag: open the card
        KillTimer(sw, ANIM_TIMER);
        activate(d.card);
        return;
    }
    if let Some(p) = press {
        if panel_at(x, y) == Some(p) {
            let cur = PANELS.with_borrow(|ps| ps.iter().position(|q| q.current)).unwrap_or(p);
            if p != cur {
                // Switch desktop with the bar's own shortcut, then refresh once Windows has moved.
                SWITCHING.store(false, Relaxed);
                let want = PANELS.with_borrow(|ps| ps.get(p).map(|q| q.id));
                crate::run::step_desktops(p as isize - cur as isize);
                let bar = BAR.load(Relaxed);
                let _ = thread::Builder::new().name("deskview-switch".into()).spawn(move || {
                    let end = std::time::Instant::now() + std::time::Duration::from_millis(1600);
                    loop {
                        thread::sleep(std::time::Duration::from_millis(80));
                        let now = read_guid(VD_KEY, "CurrentVirtualDesktop");
                        if want.is_some() && now == want || std::time::Instant::now() >= end {
                            break;
                        }
                    }
                    PostMessageW(bar as HWND, REFRESH, 0, 0);
                });
            }
        }
    } else {
        // a click on the empty background leaves Task View, like Esc
        SWITCHING.store(false, Relaxed);
        alt_done(true);
    }
}

pub(crate) unsafe fn on_capture_changed(sw: HWND) {
    let Some(d) = DRAG.get() else { return };
    if d.drop.is_some() {
        return;
    }
    if d.moved {
        let r0 = SW_CARDS.with_borrow(|(rects, _)| rects.get(d.card).copied()).unwrap_or(d.ghost);
        let from_thumb = d.thumb0.map(|t| map_thumb(t, r0, d.ghost));
        let mut d2 = d;
        d2.over = None;
        d2.drop = Some(Drop { kind: DropKind::Cancel, t0: now_ms(), from: d.ghost, to: r0, from_thumb, to_thumb: d.thumb0 });
        DRAG.set(Some(d2));
        SetTimer(sw, ANIM_TIMER, 16, None);
    } else {
        DRAG.set(None);
        KillTimer(sw, ANIM_TIMER);
    }
    PANEL_PRESS.set(None);
    InvalidateRect(sw, null(), 0);
}

/// Advances the drop or cancel glide, about once per frame. While dragging, the ghost follows the pointer directly.
pub(crate) unsafe fn animate(sw: HWND) {
    let Some(mut d) = DRAG.get() else {
        KillTimer(sw, ANIM_TIMER);
        InvalidateRect(sw, null(), 0);
        return;
    };
    let now = now_ms();
    let Some(r0) = SW_CARDS.with_borrow(|(rects, _)| rects.get(d.card).copied()) else {
        DRAG.set(None);
        KillTimer(sw, ANIM_TIMER);
        InvalidateRect(sw, null(), 0);
        return;
    };
    if d.thumb0.is_none() && same_rect(d.ghost, r0) {
        d.thumb0 = card_thumb0(d.card);
    }
    let Some(drop) = d.drop else {
        DRAG.set(Some(d));
        KillTimer(sw, ANIM_TIMER);
        return;
    };
    let dur = match drop.kind { DropKind::Move(_) => DROP_MS, DropKind::Cancel => RETURN_MS };
    let p = ((now.saturating_sub(drop.t0) as f32) / dur).clamp(0.0, 1.0);
    let e = ease_drop(p);
    d.ghost = lerp_rect(drop.from, drop.to, e);
    place_drag_thumb(d.card, drop.from_thumb.zip(drop.to_thumb).map(|(a, b)| lerp_rect(a, b, e)));
    if p >= 1.0 {
        match drop.kind {
            DropKind::Move(to) => {
                let w = SW.with_borrow(|(v, _)| v.get(d.card).copied());
                let target = PANELS.with_borrow(|ps| ps.get(to).map(|q| q.id));
                let src = CARD_DESK.with_borrow(|c| c.get(d.card).copied());
                DRAG.set(None);
                KillTimer(sw, ANIM_TIMER);
                let moved = match (w, src, target) {
                    (Some(w), Some(src), Some(target)) if src != to => move_window(w, &target),
                    _ => false,
                };
                if moved {
                    refresh(sw);
                    InvalidateRect(sw, null(), 0); // refresh may keep the same layout: still clear the ghost
                } else {
                    place_drag_thumb(d.card, d.thumb0);
                    InvalidateRect(sw, null(), 0);
                }
                return;
            }
            DropKind::Cancel => {
                place_drag_thumb(d.card, d.thumb0);
                DRAG.set(None);
                KillTimer(sw, ANIM_TIMER);
                InvalidateRect(sw, null(), 0);
                return;
            }
        }
    }
    DRAG.set(Some(d));
    InvalidateRect(sw, null(), 0);
}
