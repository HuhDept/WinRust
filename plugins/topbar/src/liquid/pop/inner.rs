//! Menus and groups inside a panel: they come out of what was pressed as the panels do, drawn into the panel's own frame.

use super::shape::{Area, Motion};
use super::warp::{Picture, Target, warp};
use super::*;

/// A pane inside a panel, px.
#[derive(Clone, Copy)]
pub(crate) struct Pane {
    pub(crate) at: RECT,
    pub(crate) from: RECT,
    pub(crate) corner: i32,
}

struct Inner {
    id: u8,
    pane: Pane,
    pic: Picture,
    motion: Motion,
    last: Instant,
}

thread_local! { static PANES: RefCell<Vec<Inner>> = const { RefCell::new(Vec::new()) }; }

/// The panel is closed: nothing of it moves on.
pub(crate) fn clear() { PANES.with_borrow_mut(Vec::clear); }

/// Before the pane `id` is drawn: `open` while it is open. How far out it is, or None when there is nothing of it.
pub(crate) fn step(id: u8, open: Option<Pane>) -> Option<f32> {
    let on = winrust_common::motion::enabled() && PICTURE.get().is_none();
    PANES.with_borrow_mut(|v| {
        let i = v.iter().position(|p| p.id == id);
        if !on {
            v.retain(|p| p.id != id);
            return open.map(|_| 1.0);
        }
        let now = Instant::now();
        let Some(i) = i else {
            let pane = open?;
            let mut motion = Motion::START;
            motion.step(FIRST);
            v.push(Inner { id, pane, pic: Picture::default(), motion, last: now });
            return Some(motion.long.0);
        };
        let p = &mut v[i];
        let dt = now.duration_since(std::mem::replace(&mut p.last, now)).as_secs_f32();
        p.motion.out = open.is_some();
        if let Some(pane) = open {
            // another menu in the place of this one: it swells into it
            if p.motion == Motion::WHOLE && (pane.at.right - pane.at.left, pane.at.bottom - pane.at.top) != (p.pane.at.right - p.pane.at.left, p.pane.at.bottom - p.pane.at.top) {
                p.motion = Motion { long: (0.6, 0.0), wide: (0.85, 0.0), out: true };
            }
            p.pane = pane;
        }
        if p.motion != Motion::WHOLE || !p.motion.out {
            // it stood still until now: this frame begins its way
            p.motion.step(if dt > 0.1 { FIRST } else { dt });
        }
        if p.motion.over() {
            if !p.motion.out {
                v.swap_remove(i);
                return None;
            }
            p.motion = Motion::WHOLE;
        }
        Some(p.motion.long.0)
    })
}

/// Draws the pane `id` (after `step`) into the panel's frame `bits`, `w` x `h`; `paint` draws it whole. Whether it moves on.
pub(crate) unsafe fn draw(id: u8, bits: *mut u32, (w, h): (i32, i32), paint: impl FnOnce()) -> bool {
    // `paint` runs with the list free: it may look at other panes
    let Some(mut p) = PANES.with_borrow_mut(|v| v.iter().position(|p| p.id == id).map(|i| v.swap_remove(i))) else {
        paint();
        return false;
    };
    let at = p.pane.at;
    let cut = [at.left.clamp(0, w), at.top.clamp(0, h), at.right.clamp(0, w), at.bottom.clamp(0, h)];
    let (cw, ch) = (cut[2] - cut[0], cut[3] - cut[1]);
    if bits.is_null() || cw < 8 || ch < 8 {
        if p.motion.out { paint(); }
        return false;
    }
    let part = |px: &[u32]| -> Vec<u32> { (cut[1]..cut[3]).flat_map(|y| &px[(y * w + cut[0]) as usize..(y * w + cut[2]) as usize]).copied().collect() };
    let whole = p.motion == Motion::WHOLE;
    if p.motion.out {
        GdiFlush();
        let under = if whole { Vec::new() } else { part(std::slice::from_raw_parts(bits, (w * h) as usize)) };
        paint();
        GdiFlush();
        let px = std::slice::from_raw_parts_mut(bits, (w * h) as usize);
        let mut over = part(px);
        over.iter_mut().for_each(|p| *p |= 0xFF00_0000);
        p.pic.set(&over, cw, ch, !whole);
        for (i, row) in under.chunks_exact(cw as usize).enumerate() {
            let s = ((cut[1] + i as i32) * w + cut[0]) as usize;
            px[s..s + cw as usize].copy_from_slice(row);
        }
    } else {
        p.pic.halve();
    }
    if !whole {
        GdiFlush();
        let px = std::slice::from_raw_parts_mut(bits, (w * h) as usize);
        let area = |r: RECT| -> Area { [r.left as f32, r.top as f32, r.right as f32, r.bottom as f32] };
        let shape = p.motion.shape(area(p.pane.from), cut.map(|v| v as f32));
        warp(&p.pic, &shape, p.pane.corner as f32, p.motion.alpha(), Target { px, w: w as usize, at: (0.0, 0.0) });
    }
    PANES.with_borrow_mut(|v| v.push(p));
    !whole
}
