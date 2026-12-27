#![allow(unsafe_op_in_unsafe_fn)]
//! The highlight under the pointer in the left pane and in the details list: one card that slides from row to row
//! instead of each row fading in and out, which left nothing lit under a pointer that moves faster than the fade.
//! A frame repaints only the rows the card crosses, and none is asked for once it stands still.
use super::*;
use super::glide_card::{Dib, LIST_SHAPE, Look, NAV_SHAPE, radius, shape, tint};
use super::nav_pins::NAV;
use std::time::Instant;
use winrust_common::style::{Style, style};

/// Timer id on the pane and on the list; far from the ids the list view uses itself.
pub(crate) const GLIDE_TIMER: usize = 0x474C;
/// Speed and damping of the two springs: the card's place, which passes its row by a hair and settles, and its fade.
const PLACE: (f32, f32) = (31.0, 0.82);
const FADE: (f32, f32) = (60.0, 1.0);

/// A damped spring moved on by `dt` seconds, solved exactly: the same at every refresh rate, and it keeps its speed when `to` changes.
fn spring((x, v): (f32, f32), to: f32, (w, z): (f32, f32), dt: f32, near: f32) -> (f32, f32) {
    let (d, e) = (x - to, (-z * w * dt).exp());
    if e == 0.0 { return (to, 0.0); }
    let b = v + z * w * d;
    let (d, v) = if z < 1.0 {
        let f = w * (1.0 - z * z).sqrt();
        let (sin, cos) = (f * dt).sin_cos();
        let new = e * (d * cos + b / f * sin);
        (new, e * (b * cos - d * f * sin) - z * w * new)
    } else {
        let new = e * (d + b * dt);
        (new, e * b - w * new)
    };
    if d.abs() <= near && v.abs() <= near * 40.0 { (to, 0.0) } else { (to + d, v) }
}

/// Where the card is, from `top` to `bottom`: pixels in the pane, rows in the list (a scrolled list takes it along).
/// `speed`: of the three, per second.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Glide { top: f32, bottom: f32, lit: f32, speed: [f32; 3] }

impl Glide {
    const OFF: Self = Self { top: 0.0, bottom: 0.0, lit: 0.0, speed: [0.0; 3] };

    /// Moves on by `dt` seconds to `to` (None: the pointer is on no row, the card fades where it is). True while it moves.
    /// A pointer at `y` on that row takes the card along: it is always under the pointer, however fast that moves.
    fn step(&mut self, to: Option<(f32, f32)>, y: f32, dt: f32, near: f32) -> bool {
        let [vt, vb, vl] = self.speed;
        let ((top, vt), (bottom, vb)) = match to {
            Some((top, bottom)) if self.lit == 0.0 => ((top, 0.0), (bottom, 0.0)),
            Some((top, bottom)) => (spring((self.top, vt), top, PLACE, dt, near), spring((self.bottom, vb), bottom, PLACE, dt, near)),
            None => ((self.top, 0.0), (self.bottom, 0.0)),
        };
        let off = if to.is_some_and(|t| y >= t.0 && y <= t.1) { (y - bottom).max(0.0) + (y - top).min(0.0) } else { 0.0 };
        let (top, bottom) = (top + off, bottom + off);
        let (lit, vl) = spring((self.lit, vl), if to.is_some() { 1.0 } else { 0.0 }, FADE, dt, 0.02);
        *self = Self { top, bottom, lit: lit.clamp(0.0, 1.0), speed: [vt, vb, vl] };
        !self.rests(to)
    }

    /// The card as it shows, in whole pixels (`near` is one: closer than that no step shows) and steps of its strength.
    fn shows(&self, near: f32) -> [i32; 3] {
        let px = |v: f32| (v / near).round() as i32;
        [px(self.top), px(self.bottom), (self.lit * 255.0).round() as i32]
    }

    fn rests(&self, to: Option<(f32, f32)>) -> bool {
        match to { Some(t) => (self.top, self.bottom, self.lit) == (t.0, t.1, 1.0), None => self.lit == 0.0 }
    }

    /// How much of the row from `top` to `bottom` is lit (0..1).
    fn over(&self, top: f32, bottom: f32) -> f32 {
        ((self.bottom.min(bottom) - self.top.max(top)) / (bottom - top).max(0.01)).clamp(0.0, 1.0) * self.lit
    }
}

thread_local! {
    pub(crate) static POINTER_Y: Cell<i32> = const { Cell::new(0) }; // of the last move over the pane or the list
    static NAV_CARD: Cell<Glide> = const { Cell::new(Glide::OFF) };
    static LIST_CARD: Cell<Glide> = const { Cell::new(Glide::OFF) };
    static LAST: Cell<Option<(isize, Instant)>> = const { Cell::new(None) }; // the window that glides and its last frame
}

/// The classic styles do not slide: their cards have a bevel or a glass of their own, drawn with the row's place.
fn slides() -> bool { winrust_common::motion::enabled() && !matches!(style(), Style::Win98 | Style::Win7) }

/// One frame of `card` in window `h`: its old and new place, None when it already rests.
unsafe fn frame(h: HWND, card: &'static std::thread::LocalKey<Cell<Glide>>, to: Option<(f32, f32)>, y: f32, near: f32) -> Option<(Glide, Glide)> {
    let old = card.get();
    if old.rests(to) { LAST.set(None); return None; }
    let now = Instant::now();
    let dt = LAST.replace(Some((h as isize, now))).filter(|l| l.0 == h as isize).map_or(0.008, |l| (now - l.1).as_secs_f32());
    let mut new = old;
    let moving = new.step(to, y, if slides() { dt.min(0.05) } else { f32::INFINITY }, near);
    card.set(new);
    if moving { winrust_common::frames::next_calm(h, GLIDE_TIMER); } else { LAST.set(None); }
    (!moving || old.shows(near) != new.shows(near)).then_some((old, new)) // a frame that changes no pixel paints nothing
}

/// The row of the left pane that is lit: the dragged pin, else the one under the pointer.
fn nav_to(height: i32) -> Option<(f32, f32)> {
    let hot = NAVDRAG.get().filter(|d| d.2).map_or(NAVHOT.get(), |d| d.0 as i32);
    if hot < 0 { return None; }
    NAV.with_borrow(|n| pane_rows(n, height, NAVSCROLL.get()).find(|r| r.0 == hot as usize).map(|(_, it, y)| (y as f32, (y + nav_h(it)) as f32)))
}

/// The pointer moved to `y` in the left pane, over row `k` (-1: none): the card sets off for it.
pub(crate) unsafe fn nav_point(h: HWND, k: i32, y: i32) {
    POINTER_Y.set(y);
    if NAVHOT.replace(k) != k { winrust_common::frames::next_calm(h, GLIDE_TIMER); }
}

pub(crate) unsafe fn nav_frame(h: HWND) {
    let mut cr: RECT = std::mem::zeroed();
    GetClientRect(h, &mut cr);
    let Some((old, new)) = frame(h, &NAV_CARD, nav_to(cr.bottom), POINTER_Y.get() as f32, 1.0) else { return };
    // whole rows: the title of one is as bright as the card covers it
    let (mut from, mut to) = (old.top.min(new.top).floor() as i32, old.bottom.max(new.bottom).ceil() as i32);
    NAV.with_borrow(|n| for (_, it, y) in pane_rows(n, cr.bottom, NAVSCROLL.get()) {
        if y < to && y + nav_h(it) > from { (from, to) = (from.min(y), to.max(y + nav_h(it))); }
    });
    InvalidateRect(h, &rc(0, from, cr.right, to), 0);
}

/// The pane is painted whole: the card stands where its row is now if the rows were scrolled, or goes on to it.
pub(crate) unsafe fn nav_follow(h: HWND, height: i32, scrolled: bool) {
    let to = nav_to(height);
    let mut card = NAV_CARD.get();
    if scrolled { card.step(to, 0.0, f32::INFINITY, 1.0); NAV_CARD.set(card); }
    if !card.rests(to) { winrust_common::frames::next_calm(h, GLIDE_TIMER); }
}

/// Draws the card of the left pane, below its rows.
pub(crate) unsafe fn nav_paint(dc: HDC, right: i32) {
    let c = NAV_CARD.get();
    if c.lit > 0.0 { shape(dc, &NAV_SHAPE, rc(sc(8), c.top.round() as i32, right, c.bottom.round() as i32), pal().hover, c.lit); }
}

/// How much of the pane's row at `y` is lit (0..1).
pub(crate) fn nav_over(y: i32, height: i32) -> f32 { NAV_CARD.get().over(y as f32, (y + height) as f32) }

/// The list's row under the pointer changed: the card sets off.
pub(crate) unsafe fn list_follow(h: HWND) { winrust_common::frames::next_calm(h, GLIDE_TIMER); }

/// Row `i` is drawn differently while the pointer is on it, by itself: a group heading, or with the item check boxes on.
pub(crate) fn own_look(i: isize) -> bool { i >= 0 && (checks::on() || heading(i)) }

fn heading(i: isize) -> bool { ST.with(|c| c.try_borrow().is_ok_and(|s| s.rows.get(i as usize).is_none_or(|r| r.hdr))) }

/// The selected rows show how much of them is lit in their own colour.
unsafe fn selected(h: HWND, i: i32) -> bool { SendMessageW(h, LVM_GETITEMSTATE, i as usize, (LVIS_SELECTED | LVIS_DROPHILITED) as isize) != 0 }

/// Top of the list's first row and the height of a row (px).
pub(crate) unsafe fn rows_at(h: HWND) -> Option<(i32, i32)> {
    let mut r = RECT { left: LVIR_BOUNDS as i32, ..std::mem::zeroed() };
    (SendMessageW(h, LVM_GETITEMRECT, 0, &mut r as *mut _ as isize) != 0 && r.bottom > r.top).then_some((r.top, r.bottom - r.top))
}

unsafe fn header_bottom(h: HWND) -> i32 {
    let mut r: RECT = std::mem::zeroed();
    let header = SendMessageW(h, LVM_GETHEADER, 0, 0) as HWND;
    if !header.is_null() { GetClientRect(header, &mut r); }
    r.bottom
}

const KEPT: i32 = 8;
const BAND: i32 = 4; // rows a frame may span
thread_local! {
    // The rows around the card as painted without it, row `i` in place `i % KEPT`; below them the frame is put together.
    // A frame blends the card's edges over these pictures itself and copies them to the window: painting the texts and
    // icons again takes ten times as long, and ten GDI calls on these few pixels three times as long.
    static PICS: Dib = const { Dib::new() };
    static PIC_OF: Cell<([i32; KEPT as usize], (i32, i32))> = const { Cell::new(([-1; KEPT as usize], (0, 0))) }; // the rows, and the size of one
}

thread_local! { static LIST_DC: Cell<(HWND, HDC)> = const { Cell::new((ptr::null_mut(), ptr::null_mut())) }; }

/// The list's DC, kept while the card moves: getting one takes as long as drawing a frame with it.
unsafe fn list_dc(h: HWND) -> HDC {
    let (of, dc) = LIST_DC.get();
    if of == h && !dc.is_null() { return dc; }
    let_go();
    let dc = GetDCEx(h, ptr::null_mut(), DCX_CACHE | DCX_CLIPCHILDREN | DCX_CLIPSIBLINGS); // not over the header or the rename box
    LIST_DC.set((h, dc));
    dc
}

unsafe fn let_go() {
    let (of, dc) = LIST_DC.replace((ptr::null_mut(), ptr::null_mut()));
    if !dc.is_null() { ReleaseDC(of, dc); }
}

/// One frame of the card over the list's rows.
pub(crate) unsafe fn list_frame(h: HWND) {
    slide(h);
    if LAST.get().is_none() { let_go(); } // the card rests
    if LIST_CARD.get().lit == 0.0 { forget(); }
}

/// The pointer has left the list and the card has faded: the pictures of the rows are not kept for the next time.
fn forget() {
    PIC_OF.set(([-1; KEPT as usize], (0, 0)));
    PICS.with(Dib::clear);
    LIST_SHAPE.with(|s| s.0.clear());
}

/// The card is on the list, moving or not.
pub(crate) fn list_lit() -> bool { LIST_CARD.get().lit > 0.0 }

unsafe fn slide(h: HWND) {
    let (hot, own) = (ROWHOT.get(), custom_rows(h));
    let to = (hot >= 0 && own && !heading(hot)).then_some((hot as f32, hot as f32 + 1.0)); // a heading has a highlight of its own
    let at = rows_at(h).filter(|_| own);
    let Some((old, new)) = frame(h, &LIST_CARD, to, at.map_or(0.0, |a| (POINTER_Y.get() - a.0) as f32 / a.1 as f32), at.map_or(0.04, |a| 1.0 / a.1 as f32)) else { return };
    let Some((top, pitch)) = at else { return };
    let head = header_bottom(h); // a scrolled row may be half under it, and the list does not clip its header out when it paints
    let first = (old.top.min(new.top).max(0.0).floor() as i32).max((head - top).div_euclid(pitch)); // the first that shows
    let end = old.bottom.max(new.bottom).ceil() as i32;
    if first >= end { return; }
    let mut cr: RECT = std::mem::zeroed();
    GetClientRect(h, &mut cr);
    let band = rc(0, top + first * pitch, cr.right, top + end * pitch);
    let ((kept, size), pic) = (PIC_OF.get(), PICS.with(|p| p.0.get()));
    let right = fitted::rows_right(h, cr.right);
    let (a, b) = (card_at(old, top, pitch, right), card_at(new, top, pitch, right));
    if size != (cr.right, pitch) || end - first > BAND || !slides() || b.left < 0 || b.right <= b.left || b.right > cr.right || marquee_active(h) || GetUpdateRect(h, ptr::null_mut(), 0) != 0 {
        InvalidateRect(h, &rc(0, band.top.max(head), cr.right, band.bottom), 0);
        return;
    }
    let look = Look { w: b.right - b.left, h: b.bottom - b.top, rad: radius(), color: pal().text };
    let (from, to) = (a.top.min(b.top).max(band.top).max(head), a.bottom.max(b.bottom).min(band.bottom)); // rows of pixels that change
    let mut lost = false;
    let wdc = list_dc(h);
    GdiFlush();
    let (w, all) = (cr.right as usize, std::slice::from_raw_parts_mut(pic.bits, (pic.w * pic.h) as usize));
    let (pics, out) = all.split_at_mut(w * (KEPT * pitch) as usize);
    for i in first..end {
        let row = top + i * pitch;
        if kept[(i % KEPT) as usize] != i {
            InvalidateRect(h, &rc(0, row.max(head), cr.right, row + pitch), 0); // the list paints it, with the card
            lost = true;
            continue;
        }
        for y in from.max(row)..to.min(row + pitch) {
            let (src, dst) = (w * (i % KEPT * pitch + y - row) as usize, w * (y - band.top) as usize);
            out[dst..dst + w].copy_from_slice(&pics[src..src + w]);
            if y >= b.top && y < b.bottom { tint(&mut out[dst..dst + w], b.left as usize, look, y - b.top, 0.055 * new.lit); }
        }
    }
    for i in first..end {
        let row = top + i * pitch;
        let (from, to) = if lost { (from.max(row), to.min(row + pitch)) } else { (from, to) }; // all at once where every row is kept
        if from < to && kept[(i % KEPT) as usize] == i { BitBlt(wdc, 0, from, cr.right, to - from, pic.dc, 0, KEPT * pitch + from - band.top, SRCCOPY); }
        if !lost { break; }
    }
    GdiFlush();
}

/// Where the card is when the list's first row, of height `pitch`, is at `top`; the spring may not take it above that row.
fn card_at(c: Glide, top: i32, pitch: i32, right: i32) -> RECT {
    let y = top + (c.top.max(0.0) * pitch as f32).round() as i32;
    card_rect(rc(0, y, right, y + pitch), right)
}

/// The list has painted the rows `items` (sorted): keeps the pictures of those around the card and draws it over them.
/// Windows also reports a paint that painted no row (a file is renamed, a name is measured): what is on the screen then has
/// the card on it already, so the other rows are neither kept nor drawn on.
pub(crate) unsafe fn list_painted(h: HWND, dc: HDC, cr: RECT, items: &[usize]) {
    let Some((top, pitch)) = rows_at(h) else { return };
    let mut part: RECT = std::mem::zeroed();
    let simple = GetClipBox(dc, &mut part) == SIMPLEREGION && part.left <= 0 && part.right >= cr.right;
    let (c, (mut kept, size)) = (LIST_CARD.get(), PIC_OF.get());
    if size != (cr.right, pitch) { kept = [-1; KEPT as usize]; }
    let hot = ROWHOT.get() as i32;
    let painted = |i: i32| items.binary_search(&(i as usize)).is_ok();
    let near = |i: i32| i == hot || (c.lit > 0.0 && c.top < (i + 1) as f32 && c.bottom > i as f32);
    // none of them without a card, and none when Windows has no memory for them: the list then paints every frame itself
    let pics = if hot < 0 && c.lit == 0.0 { None } else { PICS.with(|p| p.sized(dc, cr.right, (KEPT + BAND) * pitch)) };
    if pics.is_none_or(|p| p.1) { kept = [-1; KEPT as usize]; }
    for place in 0..if pics.is_some() { KEPT } else { 0 } {
        let old = kept[place as usize];
        let hit = |i: i32| { let y = top + i * pitch; i >= 0 && y < part.bottom && y + pitch > part.top };
        let i = (hot - KEPT..hot + KEPT).chain(c.top as i32..=c.bottom as i32).find(|&i| i.rem_euclid(KEPT) == place && near(i) && hit(i));
        let whole = i.filter(|&i| { let y = top + i * pitch; simple && painted(i) && y >= part.top && y + pitch <= part.bottom && !selected(h, i) && !heading(i as isize) });
        if let (Some(i), Some((pics, _))) = (whole, pics) { BitBlt(pics.dc, 0, place * pitch, cr.right, pitch, dc, 0, top + i * pitch, SRCCOPY); }
        if whole.is_some() || hit(old) { kept[place as usize] = whole.unwrap_or(-1); }
    }
    PIC_OF.set((kept, if pics.is_some() { (cr.right, pitch) } else { (0, 0) }));
    if c.lit == 0.0 { return; }
    if hot < 0 { list_follow(h); } // the rows were replaced under it
    let saved = SaveDC(dc);
    for i in c.top as i32..=c.bottom as i32 {
        let y = top + i * pitch;
        if selected(h, i) || !painted(i) { ExcludeClipRect(dc, 0, y, cr.right, y + pitch); }
    }
    shape(dc, &LIST_SHAPE, card_at(c, top, pitch, fitted::rows_right(h, cr.right)), pal().text, 0.055 * c.lit);
    RestoreDC(dc, saved);
}

/// How much of list row `i` is lit (0..1).
pub(crate) fn list_over(i: usize) -> f32 { LIST_CARD.get().over(i as f32, i as f32 + 1.0) }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_card_slides_to_the_next_row_and_then_rests() {
        let mut c = Glide::OFF;
        assert!(c.step(Some((0.0, 26.0)), -1.0, 0.008, 1.0), "it fades in where the pointer is");
        assert_eq!((c.top, c.bottom), (0.0, 26.0));
        while c.step(Some((0.0, 26.0)), -1.0, 0.004, 1.0) {}
        let (mut last, mut frames) = (c.top, 0);
        while c.step(Some((26.0, 72.0)), -1.0, 0.004, 1.0) {
            assert!((-0.5..3.0).contains(&(c.top - last)), "no jump: {last} -> {}", c.top);
            assert_eq!(c.lit, 1.0, "lit all the way");
            assert!(c.over(0.0, 26.0) + c.over(26.0, 72.0) > 0.5, "never between two rows");
            (last, frames) = (c.top, frames + 1);
        }
        assert_eq!((c.top, c.bottom), (26.0, 72.0), "a taller row (a drive) is lit whole");
        assert!(frames < 60, "{frames} frames of 4 ms");
        while c.step(None, -1.0, 0.004, 1.0) {}
        assert_eq!((c.lit, c.top), (0.0, 26.0), "off the rows it fades where it is");
    }

    #[test]
    fn the_card_moves_alike_at_every_refresh_rate_and_keeps_its_speed_on_the_way() {
        let run = |hz: usize| {
            let mut c = Glide { bottom: 26.0, lit: 1.0, ..Glide::OFF };
            for i in 0..hz / 10 { c.step(Some(if i < hz / 20 { (260.0, 286.0) } else { (52.0, 78.0) }), -1.0, 1.0 / hz as f32, 1.0); }
            c
        };
        let (slow, fast) = (run(60), run(240));
        assert!((slow.top - fast.top).abs() < 0.1, "{} {}", slow.top, fast.top);
        let mut c = Glide { bottom: 26.0, lit: 1.0, ..Glide::OFF };
        for _ in 0..8 { c.step(Some((260.0, 286.0)), -1.0, 0.004, 1.0); }
        let top = c.top;
        c.step(Some((0.0, 26.0)), -1.0, 0.004, 1.0);
        assert!(c.top > top, "turned back midway it slows down first");
    }

    #[test]
    fn the_card_is_always_under_a_fast_pointer_and_never_jumps_ahead_of_it() {
        for speed in [150.0, 600.0, 1800.0, 3500.0f32] {
            let mut c = Glide { bottom: 26.0, lit: 1.0, ..Glide::OFF };
            let mut y = 13.0;
            for _ in 0..90 {
                y += speed / 120.0;
                let (row, was) = ((y / 26.0).floor() * 26.0, c.top);
                c.step(Some((row, row + 26.0)), y, 1.0 / 120.0, 1.0);
                assert!(c.top <= y + 0.01 && c.bottom >= y - 0.01, "{speed}: {y} is not on {c:?}");
                assert!(c.top - was <= (speed / 120.0).max(3.0) + 0.1, "{speed}: jumped {}", c.top - was);
            }
            let row = (y / 26.0).floor() * 26.0;
            assert!((0..30).any(|_| !c.step(Some((row, row + 26.0)), y, 1.0 / 120.0, 1.0)), "{speed}: it comes to rest");
        }
        let mut c = Glide { bottom: 26.0, lit: 1.0, ..Glide::OFF };
        assert!((0..60).any(|_| !c.step(Some((52.0, 78.0)), 400.0, 1.0 / 120.0, 1.0)), "a dragged pin away from the pointer rests too");
    }

    #[test]
    fn without_animation_effects_the_card_is_on_its_row_at_once() {
        let mut c = Glide { bottom: 26.0, lit: 1.0, ..Glide::OFF };
        assert!(!c.step(Some((260.0, 286.0)), -1.0, f32::INFINITY, 1.0));
        assert_eq!(c, Glide { top: 260.0, bottom: 286.0, lit: 1.0, ..Glide::OFF });
        assert!(!c.step(None, -1.0, f32::INFINITY, 1.0));
    }
}
