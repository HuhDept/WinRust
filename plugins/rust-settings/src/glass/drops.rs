//! rust-settings: the drops of glass in the Oxid style, as in Oxid's own settings (`winrust_common::drop`): the knobs of
//! sliders and switches, the choice in a row of choices, and the one under what is chosen in a list, which glides there.

use super::*;
use std::{cell::Cell, collections::HashMap};
use winrust_common::drop::{self, Glide, Look, Thumb};

/// What a gliding drop marks: there is one of each.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
pub(crate) enum Mark { Page, Pick, Mini }

/// A control as it was painted last; what a press on it does follows from where it was drawn.
#[derive(Clone, Copy)]
pub(crate) struct Spot { pub(crate) at: RECT, pub(crate) kind: Kind }

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Kind { Switch(bool), Choice(usize, Option<usize>) }

/// The control in the hand and where the pointer is (device px).
#[derive(Clone, Copy)]
pub(crate) struct Held { pub(crate) id: usize, pub(crate) x: i32, pub(crate) moved: bool }

struct Picture { g: *mut GpGraphics, bits: *mut u32, size: (i32, i32), clip: [i32; 4] }

thread_local! {
    static MADE: RefCell<drop::Memo> = RefCell::default();
    static ON: Cell<Option<Picture>> = const { Cell::new(None) };
    static THUMBS: RefCell<HashMap<usize, (Thumb, Kind)>> = RefCell::default();
    static GLIDES: RefCell<HashMap<Mark, (Glide, i32)>> = RefCell::default();
    static SPOTS: RefCell<HashMap<usize, Spot>> = RefCell::default();
    pub(crate) static HELD: Cell<Option<Held>> = const { Cell::new(None) };
}

/// While `with_canvas` paints on the pixels of a picture, drops are made from them.
pub(super) fn begin(g: *mut GpGraphics, bits: *mut u32, size: (i32, i32), c: RECT) {
    ON.set(Some(Picture { g, bits, size, clip: [c.left, c.top, c.right, c.bottom].map(|v| v.max(0)) }));
}
pub(super) fn end() { ON.set(None); }

/// Another view: its controls begin where they belong.
pub(crate) fn enter() { THUMBS.take(); SPOTS.take(); HELD.set(None); }
/// A frame begins: only what it paints can be pressed.
pub(crate) fn frame() { SPOTS.with_borrow_mut(HashMap::clear); }
pub(crate) fn spot(id: usize) -> Option<Spot> { SPOTS.with_borrow(|s| s.get(&id).copied()) }
pub(crate) fn spot_at(x: i32, y: i32) -> Option<(usize, Spot)> {
    SPOTS.with_borrow(|s| s.iter().find(|(_, s)| x >= s.at.left && x < s.at.right && y >= s.at.top && y < s.at.bottom).map(|(i, s)| (*i, *s)))
}
/// The cell of `n` side by side in `r` that `x` is nearest to.
pub(crate) fn cell(r: RECT, n: usize, x: i32) -> usize {
    ((x - r.left).max(0) as usize * n / (r.right - r.left).max(1) as usize).min(n.max(1) - 1)
}

fn hex(c: u32) -> u32 { (c & 255) << 16 | (c & 0xFF00) | (c >> 16 & 255) }
fn stir(moving: bool) { if moving { fx::FX.with_borrow_mut(|f| f.stir()); } }
fn accent() -> u32 { style::pal().accent }

unsafe fn lay(g: *mut GpGraphics, at: [f32; 4], look: &Look, here: f32) {
    let on = ON.take();
    if let Some(p) = on.as_ref().filter(|p| p.g == g) {
        unsafe {
            GdipFlush(g, FlushIntentionSync);
            let px = std::slice::from_raw_parts_mut(p.bits, (p.size.0 * p.size.1) as usize);
            let key = (at.map(f32::to_bits), p.clip, look.face.0, [look.face.1, look.lift, look.k, look.rad, look.turn, here].map(f32::to_bits), look.calm, look.dark);
            MADE.with_borrow_mut(|m| m.draw(px, p.size.0, drop::room(at, look, p.size), key, |px| drop::draw(px, p.size, at, look, here, Some(p.clip))));
        }
    }
    ON.set(on);
}

fn whole(r: RECT) -> [f32; 4] { [r.left as f32, r.top as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32] }

/// A piece of glass in `r` with corners of diameter `d`, its colour `c` as solid as `a`.
pub(super) unsafe fn piece(g: *mut GpGraphics, r: RECT, d: i32, (c, a): (u32, f32), light: bool) {
    let k = APP.with_borrow(|a| a.dpi.max(96)) as f32 / 96.0;
    unsafe { lay(g, whole(r), &Look::calm((hex(c), a), d as f32 / 2.0, !light, k), 1.0) }
}

/// The same in the colour `c`, as solid as what is chosen.
pub(crate) unsafe fn tinted(g: *mut GpGraphics, r: RECT, d: i32, c: u32, t: &Theme) {
    unsafe { piece(g, r, d, (c, chosen_face(t).1), t.light) }
}

/// The track of a slider or a switch, `on` of it in the accent.
fn track(t: &Theme) -> (u32, f32) { if t.light { (0, 0.15) } else { (WHITE, 0.22) } }

/// The drop of `mark` on its way to `to` (a place, the diameter of its corners, its colour), or on its way out. True: it moves.
pub(crate) unsafe fn glide(g: *mut GpGraphics, mark: Mark, to: Option<(RECT, i32, (u32, f32))>, t: &Theme, dpi: i32) -> bool {
    let (seen, d, face, moving) = GLIDES.with_borrow_mut(|m| {
        let e = m.entry(mark).or_default();
        let (seen, moving) = e.0.frame(to.map(|t| whole(t.0)));
        if let Some((_, d, _)) = to { e.1 = d; }
        (seen, e.1, to.map_or((WHITE, 0.13), |t| t.2), moving)
    });
    if let Some((at, here)) = seen {
        let rad = if d <= 0 { 0.5 } else { d as f32 / 2.0 };
        unsafe { lay(g, at, &Look::calm((hex(face.0), face.1), rad, !t.light, dpi as f32 / 96.0), here) };
    }
    moving
}
/// What `mark` lies on was scrolled by `dy` px: it goes along.
pub(crate) fn shift(mark: Mark, dy: i32) { GLIDES.with_borrow_mut(|m| if let Some(e) = m.get_mut(&mark) { e.0.shift(dy as f32); }) }
pub(crate) fn leave(mark: Mark) { GLIDES.with_borrow_mut(|m| m.remove(&mark)); }

/// The drop on the page that is open: it glides there from the last one, and goes along with the scrolled list.
pub(crate) unsafe fn page(g: *mut GpGraphics, t: &Theme, dpi: i32, now: (i32, bool), to: Option<(RECT, i32)>) {
    thread_local! { static LAST: Cell<(i32, bool)> = const { Cell::new((0, false)) } }
    let was = LAST.replace(now).0;
    if was != now.0 && !now.1 { shift(Mark::Page, was - now.0); }
    stir(unsafe { glide(g, Mark::Page, to.map(|(r, d)| (r, d, chosen_face(t))), t, dpi) });
}

/// The faces of what is chosen, and of what the pointer is on.
pub(crate) fn chosen_face(t: &Theme) -> (u32, f32) { (accent(), if t.light { 0.80 } else { 0.62 }) }
pub(crate) fn over_face(t: &Theme) -> (u32, f32) { (WHITE, if t.light { 0.72 } else { 0.13 }) }

/// A slider: a thin line, filled in the accent up to the knob. `held`: it is in the hand.
pub(super) unsafe fn slider(g: *mut GpGraphics, (l, r, cy): (i32, i32, i32), v: f32, t: &Theme, dpi: i32, (id, held): (usize, bool)) {
    let k = dpi as f32 / 96.0;
    let sizes = drop::SLIDER.map(|s| (s.0 * k, s.1 * k));
    let end = sizes[0].0 / 2.0;
    let x = l as f32 + end + ((r - l) as f32 - 2.0 * end) * v.clamp(0.0, 1.0);
    let s = THUMBS.with_borrow_mut(|m| m.entry(id).or_insert_with(|| (Thumb::default(), Kind::Switch(false))).0.frame(x, held, sizes, k));
    let h = ((drop::LINE * k).round() as i32).max(2);
    let bar = RECT { left: l, top: cy - h / 2, right: r, bottom: cy - h / 2 + h };
    let (c, a) = track(t);
    unsafe {
        fill_rounded_on(g, bar, c, a, h);
        fill_rounded_on(g, RECT { right: (s.x as i32).clamp(l + h, r), ..bar }, accent(), 1.0, h);
        lay(g, s.at(cy as f32), &Look::knob(s.lift, s.turn, !t.light, k), 1.0);
    }
    stir(s.moving);
}

/// The thumb of `id` in `room`, on its way to `to`: in the hand it follows the pointer.
fn thumb(id: usize, kind: Kind, to: f32, (from, end): (f32, f32), sizes: [(f32, f32); 2], k: f32) -> drop::Seen {
    let held = HELD.get().filter(|h| h.id == id);
    let s = THUMBS.with_borrow_mut(|m| {
        let (t, was) = m.entry(id).or_insert((Thumb::default(), kind));
        if std::mem::replace(was, kind) != kind { t.hop(); }
        let to = held.filter(|h| h.moved).map_or(to, |h| (h.x as f32).clamp(from, end.max(from)));
        t.frame(to, held.is_some(), sizes, k)
    });
    stir(s.moving);
    s
}

/// A switch in `r`.
pub(super) unsafe fn switch(g: *mut GpGraphics, r: RECT, on: bool, t: &Theme, dpi: i32, id: usize, warm: bool) {
    let (k, [x, _, w, h]) = (dpi as f32 / 96.0, whole(r));
    let sizes = drop::switch(w, h, k);
    let end = 2.0 * k + sizes[0].0 / 2.0;
    let kind = Kind::Switch(on);
    SPOTS.with_borrow_mut(|s| s.insert(id, Spot { at: r, kind }));
    let s = thumb(id, kind, if on { x + w - end } else { x + end }, (x + end, x + w - end), sizes, k);
    let go = ((s.x - x - end) / (w - 2.0 * end)).clamp(0.0, 1.0);
    let (c, a) = track(t);
    unsafe {
        fill_rounded_on(g, r, c, a, r.bottom - r.top);
        fill_rounded_on(g, r, if warm { rgb(255, 176, 64) } else { accent() }, go, r.bottom - r.top);
        lay(g, s.at((r.top + r.bottom) as f32 / 2.0), &Look::knob(s.lift, s.turn, !t.light, k), 1.0);
    }
}

/// `n` choices side by side in `r`, the drop on the chosen one. Their names are written by the caller.
pub(crate) unsafe fn choice(g: *mut GpGraphics, r: RECT, n: usize, cur: Option<usize>, t: &Theme, dpi: i32, id: usize) {
    let (k, [x, y, w, h]) = (dpi as f32 / 96.0, whole(r));
    let kind = Kind::Choice(n, cur);
    SPOTS.with_borrow_mut(|s| s.insert(id, Spot { at: r, kind }));
    unsafe { fill_rounded_on(g, r, if t.light { 0 } else { WHITE }, if t.light { 0.085 } else { 0.13 }, r.bottom - r.top) };
    let Some(cur) = cur else { return };
    let one = w / n.max(1) as f32;
    let pad = k.round().max(1.0);
    let mut sizes = drop::choice(one, h, k);
    sizes[0].0 -= 2.0 * pad;
    let (from, end) = (x + one / 2.0, x + w - one / 2.0);
    let s = thumb(id, kind, from + one * cur as f32, (from, end), sizes, k);
    let mut look = Look::knob(s.lift, s.turn, !t.light, k);
    // the resting piece is grey on dark glass, so the names stay white
    if !t.light { look.face = (WHITE, 0.30 * (1.0 - s.lift).max(0.0)); }
    unsafe { lay(g, s.at(y + h / 2.0), &look, 1.0) };
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_press_finds_the_cell_it_was_drawn_in() {
        let r = RECT { left: 100, top: 0, right: 401, bottom: 34 };
        for (n, w) in [(2, 150), (3, 100), (4, 75)] {
            for i in 0..n { assert_eq!(cell(r, n, 100 + w * i as i32 + w / 2), i); }
            assert_eq!((cell(r, n, -50), cell(r, n, 900)), (0, n - 1));
        }
    }

    #[test]
    fn controls_come_to_rest_at_every_scale_and_are_pressed_where_they_are_drawn() {
        unsafe {
            let (mut tok, mut inp): (usize, GdiplusStartupInput) = (0, std::mem::zeroed());
            inp.GdiplusVersion = 1;
            GdiplusStartup(&mut tok, &inp, null_mut());
            let screen = GetDC(null_mut());
            let (bmp, bits) = dib(screen, 600, 200).unwrap();
            let dc = CreateCompatibleDC(screen);
            let old = SelectObject(dc, bmp as _);
            for (light, dpi) in [(false, 96), (true, 120), (false, 144), (true, 192)] {
                enter();
                let px = std::slice::from_raw_parts_mut(bits, 600 * 200);
                let t = Theme { liquid: true, light, ..theme() };
                let p = |v: i32| v * dpi / 96;
                let sw = RECT { left: p(200), top: p(10), right: p(242), bottom: p(34) };
                let bar = RECT { left: p(10), top: p(60), right: p(280), bottom: p(94) };
                let mut shot = |on: bool| {
                    px.fill(if light { 0xDDE4F0 } else { 0x303440 });
                    fx::FX.with_borrow_mut(|f| f.begin(60));
                    frame();
                    with_canvas(dc, |g| {
                        slider(g, (p(10), p(180), p(22)), if on { 0.9 } else { 0.1 }, &t, dpi, (1, on));
                        switch(g, sw, on, &t, dpi, 2, false);
                        choice(g, bar, 3, Some(if on { 2 } else { 0 }), &t, dpi, 3);
                    });
                    (px.to_vec(), fx::FX.with_borrow(|f| f.moving()))
                };
                let mut rest = vec![];
                for on in [false, true] {
                    let start = std::time::Instant::now();
                    loop {
                        let (px, moving) = shot(on);
                        if !moving { rest.push(px); break; }
                        assert!(start.elapsed().as_secs() < 5, "it never rests");
                        std::thread::sleep(std::time::Duration::from_millis(5));
                    }
                }
                // the knob of the slider and of the switch stand where they belong
                let bright = |px: &[u32], x: i32| (px[(p(22) * 600 + x) as usize] >> 8 & 255) > 230;
                assert!(bright(&rest[0], p(10 + 34)) && !bright(&rest[1], p(10 + 34)));
                assert!(bright(&rest[0], p(214)) && bright(&rest[1], p(228)) && !bright(&rest[1], p(206)));
                assert_eq!(spot_at(p(220), p(20)).map(|s| (s.0, s.1.kind)), Some((2, Kind::Switch(true))));
                assert_eq!(spot_at(p(100), p(70)).map(|s| (s.0, s.1.kind)), Some((3, Kind::Choice(3, Some(2)))));
                assert!(spot_at(p(220), p(50)).is_none());
            }
            enter();
            SelectObject(dc, old);
            DeleteDC(dc);
            DeleteObject(bmp as _);
            ReleaseDC(null_mut(), screen);
        }
    }
}
