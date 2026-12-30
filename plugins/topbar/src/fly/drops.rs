//! topbar flyouts: the drops of glass in the panels, as in Oxid's settings (`winrust_common::drop`): the knobs of sliders and
//! switches, what lifts a round button, and the one under the item the pointer or a key is on, which glides to the next.

use super::*;
use std::time::Instant;
use winrust_common::drop::{self, Glide, Look, Spring, Thumb};

/// What a drop marks: there is one of each.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(super) enum Mark {
    Item,  // what the pointer is on, in panels and in Start
    Pick,  // what the arrows stand on in Start
    Menu,  // a row of a menu
    Pane,  // the same of the menu inside Start
    Group, // an app in an open group
    Times, // a time in the reminders' list
}

#[derive(Clone, Copy, PartialEq)]
pub(super) enum Face { Clear, Accent, Danger }

impl Face {
    /// Its colour (red, green, blue) and how solid it is.
    fn ink(self) -> [f32; 4] {
        let light = style().light();
        let (c, a) = match self {
            Face::Clear if light => (rgb(255, 255, 255), 0.72),
            Face::Clear => (rgb(255, 255, 255), 0.13),
            Face::Accent => (pal().accent, 0.88),
            Face::Danger => (BAD, 0.88),
        };
        [(c & 255) as f32, (c >> 8 & 255) as f32, (c >> 16 & 255) as f32, a]
    }
}

struct Drop { glide: Glide, ink: [f32; 4], rad: f32, last: Instant, there: bool }

#[derive(Default)]
struct State {
    drops: HashMap<Mark, Drop>,
    thumbs: HashMap<i32, (Thumb, bool)>, // by what they set; whether the switch was on
    lifts: HashMap<i32, (Spring, Instant)>,
    want: Option<(RECT, f32, Face)>, // what `glow` was asked to light in the frame being painted
    placed: bool, // the page put `Mark::Item` in its place itself in this frame
    top: (usize, usize),             // how far Start and its open group were scrolled
}
thread_local! { static NOW: RefCell<State> = RefCell::default(); }

fn scale() -> f32 { sc(100) as f32 / 100.0 }
fn at(r: RECT) -> [f32; 4] { [r.left as f32, r.top as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32] }

/// The panel closed.
pub(super) fn forget() { NOW.take(); }

/// `mark` leaves where it is: it comes anew at its next place.
pub(super) fn leave(mark: Mark) { NOW.with_borrow_mut(|s| s.drops.remove(&mark)); }

/// Start or its open group was scrolled since the last frame: the drops do not run after what moved away.
pub(super) fn scrolled(top: usize, row: usize) {
    let was = NOW.with_borrow_mut(|s| std::mem::replace(&mut s.top, (top, row)));
    if was.0 != top { leave(Mark::Item); leave(Mark::Pick); }
    if was.1 != row { leave(Mark::Group); }
}

/// The drop of `mark` on its way to `to` (a place, its corners' radius, its face), or on its way out. It is painted under
/// what the item shows.
pub(super) unsafe fn glide(dc: HDC, mark: Mark, to: Option<(RECT, i32, Face)>) {
    let seen = NOW.with_borrow_mut(|s| {
        s.placed |= mark == Mark::Item;
        if to.is_none() && !s.drops.contains_key(&mark) { return None; }
        let d = s.drops.entry(mark).or_insert_with(|| Drop { glide: Glide::default(), ink: [0.0; 4], rad: 0.0, last: Instant::now(), there: false });
        let mut moving = false;
        if let Some((_, rad, face)) = to {
            // colour and corners change on the way
            let t = if d.there && winrust_common::motion::enabled() { 1.0 - (-18.0 * d.last.elapsed().as_secs_f32().min(0.05)).exp() } else { 1.0 };
            let want = face.ink();
            for i in 0..4 {
                d.ink[i] += (want[i] - d.ink[i]) * t;
                if (want[i] - d.ink[i]).abs() < if i == 3 { 0.01 } else { 1.0 } { d.ink[i] = want[i]; } else { moving = true; }
            }
            d.rad += (rad as f32 - d.rad) * t;
        }
        d.last = Instant::now();
        let (seen, more) = d.glide.frame(to.map(|t| at(t.0)));
        d.there = seen.is_some();
        let (ink, rad) = (d.ink, d.rad);
        if !d.there { s.drops.remove(&mark); }
        if moving || more { BUSY.set(true); }
        seen.map(|(at, here)| (at, here, ink, rad))
    });
    let Some((at, here, [r, g, b, a], rad)) = seen else { return };
    let face = (r as u32) << 16 | (g as u32) << 8 | b as u32;
    crate::liquid::lay_drop(dc, at, &Look::calm((face, a), rad, !style().light(), scale()), here, true);
}

/// `glow` on a panel of glass: the drop goes to `rc` when that is `on`. False: it is no such panel, `glow` paints.
pub(crate) fn takes(on: bool, rc: RECT, (from, to): (u32, u32), rad: i32) -> bool {
    if !crate::mac() || !style().glass() || FLY.get().is_none() { return false; }
    if on {
        NOW.with_borrow_mut(|s| s.want = Some((rc, rad as f32 / 2.0, if to == mix(from, BAD, 0.14) { Face::Danger } else { Face::Clear })));
    }
    true
}

/// Puts the drop on `rc` in this frame.
pub(super) fn mark(rc: RECT, rad: i32) { NOW.with_borrow_mut(|s| s.want = Some((rc, rad as f32, Face::Clear))); }

/// The drop on what was lit in this frame (`takes`, `mark`): over the shapes, before the text is written.
pub(super) unsafe fn settle(dc: HDC) {
    if !crate::mac() { return; }
    let (want, placed) = NOW.with_borrow_mut(|s| (s.want.take(), std::mem::take(&mut s.placed)));
    if placed { return; } // sent away here as well it would never rest, and be drawn twice
    glide(dc, Mark::Item, want.map(|(rc, rad, face)| (rc, rad as i32, face)));
    NOW.with_borrow_mut(|s| s.placed = false);
}

/// A slider of Oxid: a thin line, filled in the accent up to the knob. `id`: which one; `held`: it is in the hand.
pub(super) unsafe fn slider(dc: HDC, id: i32, room: RECT, frac: f32, held: bool) {
    let (k, light) = (scale(), style().light());
    let span = crate::slider::Span::line(room.left, room.right, k);
    let sizes = drop::SLIDER.map(|s| (s.0 * k, s.1 * k));
    let s = NOW.with_borrow_mut(|n| n.thumbs.entry(id).or_default().0.frame(span.thumb_x(frac), held, sizes, k));
    let (x, cy, h) = (room.left as f32, (room.top + room.bottom) as f32 / 2.0, drop::LINE * k);
    let line = |w: f32, c: u32, a: f32| crate::mac::fill_round(dc, x, cy - h / 2.0, w, h, h / 2.0, c, a);
    line((room.right - room.left) as f32, if light { 0 } else { rgb(255, 255, 255) }, if light { 0.15 } else { 0.22 });
    line((s.x - x).max(h), pal().accent, 1.0);
    crate::liquid::lay_drop(dc, s.at(cy), &Look::knob(s.lift, s.turn, !light, k), 1.0, false);
    if s.moving { BUSY.set(true); }
}

/// A switch in `rc`. It turns to glass on its way to the other side.
pub(super) unsafe fn switch(dc: HDC, id: i32, rc: RECT, on: bool) {
    let (k, light, [x, y, w, h]) = (scale(), style().light(), at(rc));
    let sizes = drop::switch(w, h, k);
    let end = 2.0 * k + sizes[0].0 / 2.0;
    let s = NOW.with_borrow_mut(|n| {
        let (t, was) = n.thumbs.entry(id).or_insert((Thumb::default(), on));
        if std::mem::replace(was, on) != on { t.hop(); }
        t.frame(if on { x + w - end } else { x + end }, false, sizes, k)
    });
    let go = ((s.x - x - end) / (w - 2.0 * end)).clamp(0.0, 1.0);
    crate::mac::fill_round(dc, x, y, w, h, h / 2.0, if light { 0 } else { rgb(255, 255, 255) }, if light { 0.15 } else { 0.22 });
    crate::mac::fill_round(dc, x, y, w, h, h / 2.0, pal().accent, go);
    crate::liquid::lay_drop(dc, s.at(y + h / 2.0), &Look::knob(s.lift, s.turn, !light, k), 1.0, false);
    if s.moving { BUSY.set(true); }
}

/// A round button, a drop itself: it lifts under the pointer (`over`), and is in the accent when `on`.
pub(super) unsafe fn button(dc: HDC, id: i32, rc: RECT, on: bool, over: bool) {
    let up = NOW.with_borrow_mut(|n| {
        let (s, last) = n.lifts.entry(id).or_insert((Spring::default(), Instant::now()));
        let dt = if winrust_common::motion::enabled() { last.elapsed().as_secs_f32().min(1.0 / 30.0) } else { 10.0 };
        *last = Instant::now();
        if s.step(over as u8 as f32, (0.30, 0.62), dt, 0.01) { BUSY.set(true); }
        s.v
    });
    let (k, light, [x, y, w, h]) = (scale(), style().light(), at(rc));
    let grow = 1.6 * k * up;
    let rest = if on { Face::Accent } else { Face::Clear }.ink();
    let c = (rest[0] as u32) << 16 | (rest[1] as u32) << 8 | rest[2] as u32;
    let a = rest[3] + if on || light { 0.0 } else { 0.07 * up };
    crate::liquid::lay_drop(dc, [x - grow, y - grow, w + 2.0 * grow, h + 2.0 * grow], &Look::calm((c, a), f32::MAX, !light, k), 1.0, true);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_drop_placed_by_the_page_rests_there_when_the_frame_is_settled() {
        winrust_common::style::set_own_style(winrust_common::style::OwnStyle::Fixed(winrust_common::style::Style::Mac));
        forget();
        let to = |x| Some((RECT { left: x, top: 10, right: x + 60, bottom: 60 }, 8, Face::Clear));
        for x in [10, 200] {
            let start = Instant::now();
            loop {
                BUSY.set(false);
                let one = unsafe { on_frame(|dc| { glide(dc, Mark::Item, to(x)); settle(dc); }) };
                if !BUSY.get() {
                    forget();
                    assert_eq!(one, unsafe { on_frame(|dc| { let still = drop_at(x); crate::liquid::lay_drop(dc, still.0, &still.1, 1.0, true); }) });
                    break;
                }
                assert!(start.elapsed().as_secs() < 5, "it never rests");
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
        }
        // what is lit without a place of its own goes when it is no longer lit
        let lit = |on: bool| unsafe { on_frame(|dc| { if on { mark(RECT { left: 10, top: 10, right: 60, bottom: 60 }, 8); } settle(dc); }) };
        let start = Instant::now();
        lit(true);
        assert!(!NOW.with_borrow(|s| s.drops.is_empty()));
        while { BUSY.set(false); lit(false); BUSY.get() } { assert!(start.elapsed().as_secs() < 5); }
        assert!(NOW.with_borrow(|s| s.drops.is_empty()));
        forget();
    }

    fn drop_at(x: i32) -> ([f32; 4], Look) {
        let [r, g, b, a] = Face::Clear.ink();
        ([x as f32, 10.0, 60.0, 50.0], Look::calm(((r as u32) << 16 | (g as u32) << 8 | b as u32, a), 8.0, !style().light(), scale()))
    }

    unsafe fn on_frame(f: impl Fn(HDC)) -> Vec<u32> {
        let mut px = vec![0xFF30_3440u32; 300 * 80];
        let dc = std::ptr::without_provenance_mut::<core::ffi::c_void>(0x79);
        let _f = crate::liquid::frame(dc, px.as_mut_ptr(), 300, 80);
        f(dc);
        px
    }

    #[test]
    fn every_drop_comes_to_rest_and_asks_for_no_more_frames() {
        winrust_common::style::set_own_style(winrust_common::style::OwnStyle::Fixed(winrust_common::style::Style::Mac));
        forget();
        let all = |on: bool| unsafe {
            on_frame(|dc| {
                slider(dc, 1, RECT { left: 10, top: 10, right: 200, bottom: 40 }, if on { 0.8 } else { 0.1 }, on);
                switch(dc, 2, RECT { left: 210, top: 10, right: 252, bottom: 34 }, on);
                button(dc, 3, RECT { left: 260, top: 10, right: 292, bottom: 42 }, true, on);
                glide(dc, Mark::Item, on.then_some((RECT { left: 10, top: 45, right: 90, bottom: 75 }, 8, Face::Accent)));
            })
        };
        let mut last = [vec![], vec![]];
        for on in [false, true, false] {
            let start = Instant::now();
            loop {
                BUSY.set(false);
                let px = all(on);
                if !BUSY.get() { last[on as usize] = px; break; }
                assert!(start.elapsed().as_secs() < 5, "it never rests");
                std::thread::sleep(std::time::Duration::from_millis(5));
            }
            assert_eq!(all(on), last[on as usize]); // and stays so
        }
        assert_ne!(last[0], last[1]);
        assert!(NOW.with_borrow(|s| s.drops.is_empty()));
        forget();
    }
}
