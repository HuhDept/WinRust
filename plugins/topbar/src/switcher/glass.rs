//! The Alt+Tab grid in liquid glass (Oxid): a panel of glass with a card for each window, and a drop in the accent colour
//! that glides to the chosen one.
//!
//! The window stays a normal one: over a layered window Windows would not lay the live previews. So the glass is made once,
//! when the grid is laid out, and each paint starts from it. A step repaints only where the drop is and was.

use super::*;
use std::time::Instant;
use winrust_common::drop::{self, Glide, Look};

pub(super) const TIMER: usize = 11; // a frame of the drop or of the opening (9 and 10: `SW_CLIP_TIMER`, `SW_HOVER_TIMER`)
const OPENS: f32 = 0.15; // s
const LOADS: f32 = 0.6; // of that; then the previews come, which cannot swell with the panel
const CARD: i32 = 16; // the corners' radius

#[derive(Default)]
struct Now {
    ground: Vec<u32>, // the glass, its corners cut
    size: (i32, i32),
    real: bool, // false: plain, the GPU did not answer in time
    glide: Glide,
    drop: Option<([f32; 4], f32)>,
    opens: Option<Instant>,
    waits: bool, // the previews are still to be asked for
}
thread_local! { static NOW: RefCell<Now> = RefCell::default(); }

pub(super) fn on() -> bool { mac() && style().glass() }

/// The panel's corners.
fn corner() -> i32 { sc(28) }

/// The room around the cards.
pub(super) fn air() -> i32 { sc(18) }

fn look() -> Look {
    let c = pal().accent;
    let face = (c & 255) << 16 | c & 0xFF00 | c >> 16 & 255;
    Look::calm((face, 0.88), sc(CARD) as f32, !style().light(), sc(100) as f32 / 100.0)
}

fn at(r: &RECT) -> [f32; 4] { [r.left as f32, r.top as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32] }

/// The grid is about to stand at (`x`, `y`), `w` x `h` px: makes its glass while it is not on screen yet.
pub(super) unsafe fn lay(sw: HWND, x: i32, y: i32, w: i32, h: i32) {
    let fresh = IsWindowVisible(sw) == 0;
    let square: i32 = 1; // DWMWCP_DONOTROUND: the corners are in the picture
    windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute(sw, 33, &square as *const i32 as _, 4);
    let (ground, real) = bake(sw, (x, y), (w, h));
    let dc = GetDC(sw);
    let all = RECT { left: 0, top: 0, right: w, bottom: h };
    drop(preview_material::Frame::new(sw, dc, all, all, true)); // see-through before it is seen
    ReleaseDC(sw, dc);
    let moves = fresh && winrust_common::motion::enabled();
    NOW.set(Now { ground, size: (w, h), real, opens: moves.then(Instant::now), waits: true, ..Now::default() });
}

unsafe fn bake(sw: HWND, home: (i32, i32), (w, h): (i32, i32)) -> (Vec<u32>, bool) {
    let mut px = vec![0u32; (w.max(0) * h.max(0)) as usize];
    liquid::home(Some(home));
    let real = liquid::still(sw, px.as_mut_ptr(), w, h, corner());
    liquid::home(None);
    (px, real)
}

/// The grid is on screen with its cards laid out.
pub(super) unsafe fn begin(sw: HWND) {
    step(sw);
    InvalidateRect(sw, null(), 0);
    if NOW.with_borrow(|n| n.opens.is_none()) { previews(sw); }
    UpdateWindow(sw); // not what it showed last time
}

unsafe fn previews(sw: HWND) {
    if NOW.with_borrow_mut(|n| std::mem::take(&mut n.waits)) { load::start(sw); }
}

/// The grid closed.
pub(super) fn end(sw: HWND) {
    NOW.take();
    if on() { liquid::forget(sw); } // what is behind it next time is another picture
}

/// `TIMER`, or another card was chosen: the drop's next frame.
pub(super) unsafe fn step(sw: HWND) {
    let to = SW.with_borrow(|(_, i)| SW_CARDS.with_borrow(|(r, _)| r.get(*i).map(at)));
    let (dirty, more, load) = NOW.with_borrow_mut(|n| {
        let was = n.drop;
        let (seen, mut more) = n.glide.frame(to);
        n.drop = seen;
        let mut dirty: Vec<RECT> = [was, seen].into_iter().flatten().filter(|_| was != seen).map(|(at, _)| room(at, n.size)).collect();
        let mut load = n.opens.is_none();
        if let Some(t) = n.opens {
            let t = t.elapsed().as_secs_f32() / OPENS;
            (more, load) = (true, t >= LOADS);
            if t >= 1.0 { n.opens = None; }
            dirty = vec![RECT { left: 0, top: 0, right: n.size.0, bottom: n.size.1 }];
        }
        (dirty, more, load)
    });
    for r in dirty { InvalidateRect(sw, &r, 0); }
    if load && IsWindowVisible(sw) != 0 { previews(sw); }
    if more { winrust_common::frames::next(sw, TIMER); }
}

fn room(at: [f32; 4], size: (i32, i32)) -> RECT {
    let [left, top, right, bottom] = drop::room(at, &look(), size);
    RECT { left, top, right, bottom }
}

/// `r` and every card and drop it touches: they are drawn whole, over fresh glass.
fn whole(mut r: RECT, parts: &[RECT]) -> RECT {
    loop {
        let was = r;
        for p in parts {
            if p.left < r.right && p.right > r.left && p.top < r.bottom && p.bottom > r.top {
                r = RECT { left: r.left.min(p.left), top: r.top.min(p.top), right: r.right.max(p.right), bottom: r.bottom.max(p.bottom) };
            }
        }
        if (r.left, r.top, r.right, r.bottom) == (was.left, was.top, was.right, was.bottom) { return r; }
    }
}

pub(super) unsafe fn paint(sw: HWND) {
    let mut ps: PAINTSTRUCT = zeroed();
    let dc = BeginPaint(sw, &mut ps);
    let mut r: RECT = zeroed();
    GetClientRect(sw, &mut r);
    if let Some(f) = compose(sw, dc, r, ps.rcPaint) {
        let t = NOW.with_borrow(|n| n.opens.map(|t| (t.elapsed().as_secs_f32() / OPENS).min(1.0)));
        if let Some(t) = t { swell(f.pixels(), (r.right, r.bottom), t); }
        f.show(dc);
    }
    EndPaint(sw, &ps);
}

/// The picture of the grid, right in the part `part` and what that touches.
unsafe fn compose(sw: HWND, dc: HDC, r: RECT, part: RECT) -> Option<preview_material::Frame> {
    let (w, h) = (r.right, r.bottom);
    if NOW.with_borrow(|n| !n.real || n.size != (w, h)) && w > 0 && h > 0 {
        let mut b: RECT = zeroed();
        GetWindowRect(sw, &mut b);
        let (ground, real) = bake(sw, (b.left, b.top), (w, h));
        NOW.with_borrow_mut(|n| (n.ground, n.real, n.size) = (ground, real, (w, h)));
    }
    SW.with_borrow(|(wins, sel)| SW_CARDS.with_borrow(|(cards, thumbs)| NOW.with_borrow(|n| {
        let mut parts: Vec<RECT> = cards.iter().map(|c| inflate(c, sc(5))).collect();
        parts.extend(n.drop.map(|d| room(d.0, n.size)));
        let part = if n.opens.is_some() { r } else { thumbs::clamp_paint_rect(whole(part, &parts), r)? };
        let f = preview_material::Frame::new(sw, dc, r, part, true)?;
        let (mem, px) = (f.dc(), f.pixels());
        if px.len() != n.ground.len() { return None; }
        let rows = || (part.top..part.bottom).map(|y| (y * w + part.left) as usize..(y * w + part.right) as usize);
        for row in rows() { px[row.clone()].copy_from_slice(&n.ground[row]); }
        let glass = liquid::frame(mem, px.as_mut_ptr(), w, h);
        SetBkMode(mem, TRANSPARENT as i32);
        let touched = |c: &RECT| c.left < part.right && c.right > part.left && c.top < part.bottom && c.bottom > part.top;
        for (k, c) in cards.iter().enumerate().filter(|(_, c)| touched(c)) {
            mac::glass_card(mem, *c, if SW_HOVER.get() == Some(k) { 1.0 } else { 0.0 }, sc(CARD));
        }
        if let Some((at, here)) = n.drop { liquid::lay_drop(mem, at, &look(), here, false); }
        let f_title = CreateFontW(-sc(12), 0, 0, 0, 600, 0, 0, 0, 1, 0, 0, 5, 0, wide(ui_face()).as_ptr());
        let old = SelectObject(mem, f_title);
        for (k, (&win, c)) in wins.iter().zip(cards).enumerate().filter(|(_, (_, c))| touched(c)) {
            let hover = SW_HOVER.get() == Some(k);
            let mark = thumbs::Mark { on: *sel == k, hover, close: hover && SW_ON_X.get() };
            thumbs::glass_content(sw, mem, (k, win), c, thumbs.get(k).and_then(Option::as_ref), mark, part);
        }
        SelectObject(mem, old);
        DeleteObject(f_title);
        drop(glass);
        GdiFlush();
        // GDI leaves no alpha where it drew
        for row in rows() {
            for (p, &g) in px[row.clone()].iter_mut().zip(&n.ground[row]) { if g >> 24 == 255 { *p |= 0xFF00_0000; } else { *p = g; } }
        }
        Some(f)
    })))
}

fn inflate(r: &RECT, d: i32) -> RECT { RECT { left: r.left - d, top: r.top - d, right: r.right + d, bottom: r.bottom + d } }

/// `t` of the way open: the whole picture smaller, out of its middle, and clearer.
fn swell(px: &mut [u32], (w, h): (i32, i32), t: f32) {
    let e = 1.0 - (1.0 - t).powi(3);
    let (k, a) = (0.86 + 0.14 * e, (t / 0.6).min(1.0));
    if k >= 0.9995 { return; }
    let (src, a) = (px.to_vec(), (a * 256.0) as u32);
    let from = |i: i32, n: i32| ((i as f32 + 0.5 - n as f32 / 2.0) / k + n as f32 / 2.0).floor() as i32;
    let xs: Vec<i32> = (0..w).map(|x| from(x, w)).collect();
    for y in 0..h {
        let sy = from(y, h);
        let row = &mut px[(y * w) as usize..((y + 1) * w) as usize];
        if !(0..h).contains(&sy) { row.fill(0); continue; }
        let line = &src[(sy * w) as usize..((sy + 1) * w) as usize];
        for (p, &sx) in row.iter_mut().zip(&xs) {
            let c = if (0..w).contains(&sx) { line[sx as usize] } else { 0 };
            *p = (((c >> 8 & 0x00FF_00FF) * a) & 0xFF00_FF00) | ((((c & 0x00FF_00FF) * a) >> 8) & 0x00FF_00FF);
        }
    }
}

#[cfg(test)]
mod tests;
