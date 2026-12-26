//! Draws a finished picture into the outline of a drop: nothing of the panel is painted again.

use super::shape::Shape;

/// A picture and its halves, so that a small drop is made of smooth pixels.
#[derive(Default)]
pub(super) struct Picture {
    levels: Vec<(Vec<u32>, usize, usize)>,
}

/// The mean of two pixels, each channel on its own.
fn mean(a: u32, b: u32) -> u32 {
    (a & b) + (((a ^ b) >> 1) & 0x7F7F_7F7F)
}

fn lerp(a: u32, b: u32, f: u32) -> u32 {
    let g = 256 - f;
    let rb = ((a & 0x00FF_00FF) * g + (b & 0x00FF_00FF) * f) >> 8 & 0x00FF_00FF;
    let ag = ((a >> 8 & 0x00FF_00FF) * g + (b >> 8 & 0x00FF_00FF) * f) & 0xFF00_FF00;
    rb | ag
}

fn dim(p: u32, k: u32) -> u32 {
    ((p & 0x00FF_00FF) * k) >> 8 & 0x00FF_00FF | ((p >> 8 & 0x00FF_00FF) * k) & 0xFF00_FF00
}

impl Picture {
    /// Keeps `px` (`w` wide); `small`: with its halves, which only a drop on its way needs.
    pub(super) fn set(&mut self, px: &[u32], w: i32, h: i32, small: bool) {
        self.levels.truncate(1);
        let (mut all, ..) = self.levels.pop().unwrap_or_default();
        all.clear();
        all.extend_from_slice(px);
        self.levels.push((all, w as usize, h as usize));
        if small { self.halve(); }
    }

    /// Makes the halves when they are not there.
    pub(super) fn halve(&mut self) {
        while (1..4).contains(&self.levels.len()) {
            let (px, w, h) = self.levels.last().unwrap();
            let (w2, h2) = (w / 2, h / 2);
            if w2 < 4 || h2 < 4 { return; }
            let mut out = Vec::with_capacity(w2 * h2);
            for y in 0..h2 {
                let (a, b) = (&px[2 * y * w..][..2 * w2], &px[(2 * y + 1) * w..][..2 * w2]);
                out.extend(a.chunks_exact(2).zip(b.chunks_exact(2)).map(|(a, b)| mean(mean(a[0], a[1]), mean(b[0], b[1]))));
            }
            self.levels.push((out, w2, h2));
        }
    }

    /// Only the picture itself stays.
    pub(super) fn rest(&mut self) { self.levels.truncate(1); }

    pub(super) fn whole(&self) -> Option<(&[u32], i32, i32)> {
        self.levels.first().map(|(p, w, h)| (&p[..], *w as i32, *h as i32))
    }
}

/// Where the drop goes: `w` px wide rows, whose first pixel is at `at` in the drop's coordinates.
pub(super) struct Target<'a> {
    pub(super) px: &'a mut [u32],
    pub(super) w: usize,
    pub(super) at: (f32, f32),
}

/// Draws `pic` in the outline `shape` over what is in `to`, `alpha` (0..1) of it.
pub(super) fn warp(pic: &Picture, shape: &Shape, corner: f32, alpha: f32, to: Target) {
    let (Some((_, w, h)), high) = (pic.whole(), shape.bottom - shape.top) else { return };
    if to.w == 0 || high <= 0.0 { return; }
    let (l, r) = shape.row(0.5);
    let squeezed = (h as f32 / high * w as f32 / (r - l).max(1.0)).sqrt();
    let level = [1.7, 3.4, 6.8].iter().filter(|&&s| squeezed > s).count().min(pic.levels.len() - 1);
    let rows = to.px.len() / to.w;
    let first = (shape.top - to.at.1).floor().clamp(0.0, rows as f32) as usize;
    let last = (shape.bottom - to.at.1).ceil().clamp(0.0, rows as f32) as usize;
    if first >= last { return; }
    let part = &mut to.px[first * to.w..last * to.w];
    let job = |y0: usize, px: &mut [u32]| strip(&pic.levels[level], shape, corner, alpha, y0, Target { px, ..to_of(to.w, to.at) });
    // a large panel in strips, side by side
    let n = if part.len() > 200_000 { 4 } else { 1 };
    let each = (last - first).div_ceil(n);
    std::thread::scope(|s| {
        let mut strips = part.chunks_mut(each * to.w).enumerate();
        let own = strips.next();
        for (i, px) in strips {
            let job = &job;
            s.spawn(move || job(first + i * each, px));
        }
        if let Some((_, px)) = own { job(first, px); }
    });
}

fn to_of(w: usize, at: (f32, f32)) -> Target<'static> { Target { px: &mut [], w, at } }

/// The rows from `y0` on.
fn strip((src, sw, sh): &(Vec<u32>, usize, usize), shape: &Shape, corner: f32, alpha: f32, y0: usize, to: Target) {
    let (sw, sh, high) = (*sw, *sh, shape.bottom - shape.top);
    let mut mixed = vec![0u32; sw];
    for (i, out) in to.px.chunks_exact_mut(to.w).enumerate() {
        let y = (y0 + i) as f32 + to.at.1;
        let seen_y = (y + 1.0 - shape.top).min(shape.bottom - y).clamp(0.0, 1.0);
        let v = ((y + 0.5 - shape.top) / high).clamp(0.0, 1.0);
        let (l, r) = shape.row(v);
        let cut = shape.inset((y + 0.5 - shape.top).min(shape.bottom - y - 0.5).max(0.0), corner);
        let (a, b) = (l + cut, r - cut);
        if b - a < 0.5 || seen_y <= 0.0 { continue; }
        // the source row between its two neighbours
        let sy = (v * sh as f32 - 0.5).clamp(0.0, (sh - 1) as f32);
        let (iy, fy) = (sy as usize, (sy.fract() * 256.0) as u32);
        let row = &src[iy * sw..][..sw];
        let row = if fy == 0 { row } else {
            let next = &src[(iy + 1).min(sh - 1) * sw..][..sw];
            for ((m, &p), &q) in mixed.iter_mut().zip(row).zip(next) { *m = lerp(p, q, fy); }
            &mixed[..]
        };
        let (x0, x1) = ((a - to.at.0).floor().max(0.0) as usize, ((b - to.at.0).ceil().max(0.0) as usize).min(to.w));
        if x0 >= x1 { continue; }
        let step = sw as f32 / (r - l);
        let most = ((sw - 1) as i64) << 16;
        let mut u = (((x0 as f32 + to.at.0 + 0.5 - l) * step - 0.5) as f64 * 65536.0) as i64;
        let du = (step as f64 * 65536.0) as i64;
        let k = (alpha * seen_y * 256.0) as u32;
        let ends = |x: usize| {
            let x = x as f32 + to.at.0;
            (x + 1.0 - a).min(b - x).clamp(0.0, 1.0)
        };
        for (j, o) in out[x0..x1].iter_mut().enumerate() {
            let c = u.clamp(0, most);
            u += du;
            let (s, f) = ((c >> 16) as usize, (c >> 8 & 255) as u32);
            let mut p = lerp(row[s], row[(s + 1).min(sw - 1)], f);
            let edge = j < 2 || j + 2 >= x1 - x0;
            let k = if edge { (k as f32 * ends(x0 + j)) as u32 } else { k };
            if k < 256 { p = dim(p, k); }
            // over what is there: nothing in a window of its own, the panel for a menu inside it
            *o = if p >> 24 == 255 || *o == 0 { p } else { p.wrapping_add(dim(*o, 256 - (p >> 24) - (p >> 31))) };
        }
    }
}
