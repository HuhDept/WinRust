//! The glass of the Oxid style: the desktop's picture, blurred and brought into the narrow range of light that text reads
//! on, tinted as the dock is. A still picture: it does not bend what is behind the window.

use super::*;
use std::{path::Path, sync::Arc};

const SMALL: usize = 640; // the picture's longer side: it is a little out of focus, so nothing more of it is seen
/// How dark and how bright the glass may get, whatever the picture: on dark glass, then on light (as the dock's panels).
const RANGE: [(f32, f32); 2] = [(0.04, 0.30), (0.80, 0.99)];
const FROST_BY: usize = 6;
const FROST: [(f32, f32); 2] = [(0.08, 0.26), (0.84, 0.98)]; // the same on the cards

pub(super) struct Wall {
    size: (usize, usize),
    px: Vec<[f32; 3]>, // red, green, blue, 0..1
    frost: Vec<[f32; 3]>, // deeply blurred, `FROST_BY` times smaller
    frost_size: (usize, usize),
    pub(super) mean: u32,
    pub(super) id: u32, // another picture or tint: another number
}

thread_local! { static WALL: RefCell<Option<Option<Arc<Wall>>>> = const { RefCell::new(None) } }

/// The next paint looks again at which picture the desktop has and how the glass is set.
pub(crate) fn forget() {
    WALL.set(None);
}

/// The glass, in the Oxid style, unless its background is turned off or the user picked a colour.
pub(super) fn wall() -> Option<Arc<Wall>> {
    if style::style() != Style::Mac || !aurora_enabled() || style::custom_colors().is_some_and(|c| c[0] != u32::MAX) {
        return None;
    }
    if let Some(w) = WALL.with_borrow(|w| w.clone()) {
        return w;
    }
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(1);
    let cfg = style::glass_cfg();
    let file = source();
    let w = file.and_then(|f| unsafe { load(&f) }).map(|(size, px)| {
        let mut w = glass(size, px, cfg.tint, cfg.clarity, style::mac_light());
        if let Some(s) = style::glass_shade(cfg.color, cfg.tint, style::mac_light()) { w.shade(s); }
        w.id = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        Arc::new(w)
    });
    WALL.set(Some(w.clone()));
    w
}

/// The solid colour that stands in where nothing shines through.
pub(crate) fn wall_color() -> Option<u32> { wall().map(|w| w.mean) }

fn source() -> Option<std::path::PathBuf> {
    #[cfg(test)]
    if let Some(p) = std::env::var_os("WALL_PICTURE") {
        return Some(p.into());
    }
    winrust_common::wallpaper::stamp().0
}

/// The picture made small; None when GDI+ cannot read it.
unsafe fn load(file: &Path) -> Option<((usize, usize), Vec<[f32; 3]>)> {
    const RGB32: i32 = 0x0002_2009; // PixelFormat32bppRGB
    unsafe {
        let mut src: *mut GpBitmap = null_mut();
        if GdipCreateBitmapFromFile(crate::wide(&file.to_string_lossy()).as_ptr(), &mut src) != Ok || src.is_null() {
            return None;
        }
        let (mut w, mut h) = (0u32, 0u32);
        GdipGetImageWidth(src as _, &mut w);
        GdipGetImageHeight(src as _, &mut h);
        let mut small = None;
        if w > 0 && h > 0 {
            let k = SMALL as f32 / w.max(h) as f32;
            let (sw, sh) = (((w as f32 * k) as usize).max(2), ((h as f32 * k) as usize).max(2));
            let mut px = vec![0u32; sw * sh];
            let (mut to, mut g): (*mut GpBitmap, *mut GpGraphics) = (null_mut(), null_mut());
            if GdipCreateBitmapFromScan0(sw as i32, sh as i32, sw as i32 * 4, RGB32, px.as_mut_ptr() as _, &mut to) == Ok {
                if GdipGetImageGraphicsContext(to as _, &mut g) == Ok {
                    GdipSetInterpolationMode(g, InterpolationModeHighQualityBilinear);
                    GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
                    let drawn = GdipDrawImageRectI(g, src as _, 0, 0, sw as i32, sh as i32) == Ok;
                    GdipDeleteGraphics(g);
                    let ch = |p: u32, s: u32| (p >> s & 255) as f32 / 255.0;
                    small = drawn.then(|| ((sw, sh), px.iter().map(|&p| [ch(p, 16), ch(p, 8), ch(p, 0)]).collect()));
                }
                GdipDisposeImage(to as _);
            }
        }
        GdipDisposeImage(src as _);
        small
    }
}

fn luma([r, g, b]: [f32; 3]) -> f32 { 0.299 * r + 0.587 * g + 0.114 * b }

/// The picture a little out of focus, and its frosted copy, both brought into their range of light: more `tint` is less of
/// the picture, more `clarity` a sharper one.
fn glass((w, h): (usize, usize), px: Vec<[f32; 3]>, tint: u8, clarity: u8, light: bool) -> Wall {
    let off = 100 - clarity.min(100) as usize;
    // how light the picture is as a whole, without its few darkest and brightest spots
    let mut ys: Vec<f32> = px.iter().map(|&p| luma(p)).collect();
    ys.sort_by(f32::total_cmp);
    let (dark, bright) = (ys[ys.len() / 20], ys[ys.len() - 1 - ys.len() / 20]);
    let level = |y: f32| 0.45 * y.powf(0.7) + 0.55 * ((y - dark) / (bright - dark).max(0.35)).clamp(0.0, 1.0);
    let fs = ((w / FROST_BY).max(2), (h / FROST_BY).max(2));
    let mut frost: Vec<[f32; 3]> = (0..fs.0 * fs.1).map(|i| px[(i / fs.0 * h / fs.1) * w + i % fs.0 * w / fs.0]).collect();
    for _ in 0..3 {
        frost = blur(&frost, fs.0, fs.1, 2 + off * 4 / 100);
    }
    let mut px = blur(&px, w, h, 1 + off / 50);
    let keep = 1.0 - 0.5 * tint.min(100) as f32 / 100.0;
    tone(&mut px, RANGE[light as usize], keep, light, &level);
    tone(&mut frost, FROST[light as usize], keep, light, &level);
    let sum = frost.iter().fold([0f32; 3], |s, p| [s[0] + p[0], s[1] + p[1], s[2] + p[2]]);
    let [r, g, b] = sum.map(|v| (v / frost.len() as f32 * 255.0).round() as u8);
    Wall { size: (w, h), px, frost, frost_size: fs, mean: rgb(r, g, b), id: 0 }
}

/// Brings `px` into the range `lo`..`hi`; `keep`: how much of the picture's own colour stays.
fn tone(px: &mut [[f32; 3]], (lo, hi): (f32, f32), keep: f32, light: bool, level: &dyn Fn(f32) -> f32) {
    let rest = if light { [0.93, 0.95, 0.98] } else { [0.10, 0.12, 0.165] };
    for p in px {
        // the light first, the colour after it: a strong one stays, but no part gets out of the range
        let y = luma(*p);
        let to = lo + (hi - lo) * level(y);
        let c = p.map(|v| if light { 1.0 - (1.0 - to) * (1.0 - v) / (1.0 - y).max(0.02) } else { v * to / y.max(0.02) }.clamp(0.0, 1.0));
        let c: [f32; 3] = std::array::from_fn(|i| rest[i] + (to + (c[i] - to) * 1.1 - rest[i]) * keep);
        let now = luma(c);
        let into = now.clamp(lo, hi) - now;
        *p = c.map(|v| (v + into).clamp(0.0, 1.0));
    }
}

/// A box blur of `rad` pixels to each side, across and down; the edges go on past the picture.
fn blur(px: &[[f32; 3]], w: usize, h: usize, rad: usize) -> Vec<[f32; 3]> {
    let line = |src: &[[f32; 3]], n: usize, at: &dyn Fn(usize) -> usize, out: &mut [[f32; 3]]| {
        for i in 0..n {
            let mut s = [0f32; 3];
            for k in 0..=2 * rad {
                let p = src[at((i + k).saturating_sub(rad).min(n - 1))];
                s.iter_mut().zip(p).for_each(|(s, v)| *s += v);
            }
            out[at(i)] = s.map(|v| v / (2 * rad + 1) as f32);
        }
    };
    let (mut a, mut b) = (px.to_vec(), px.to_vec());
    (0..h).for_each(|y| line(px, w, &|x| y * w + x, &mut a));
    (0..w).for_each(|x| line(&a, h, &|y| y * w + x, &mut b));
    b
}

impl Wall {
    /// Lays the glass's own colour (0xRRGGBB) over it, `a` strong.
    fn shade(&mut self, (c, a): (u32, f32)) {
        let to = [16, 8, 0].map(|s| (c >> s & 255) as f32 / 255.0);
        for p in self.px.iter_mut().chain(&mut self.frost) {
            *p = std::array::from_fn(|i| p[i] + (to[i] - p[i]) * a);
        }
        self.mean = style::mix(self.mean, c.swap_bytes() >> 8, a); // a COLORREF
    }

    /// Fills `dst` (`w` x `h`, 0x00RRGGBB) with the middle of the picture or its frosted copy, as large as covers it; a
    /// dither hides the steps.
    pub(super) fn fill(&self, dst: &mut [u32], (w, h): (usize, usize), frosted: bool) {
        let (px, size) = if frosted { (&self.frost, self.frost_size) } else { (&self.px, self.size) };
        const BAYER: [f32; 16] = [0.0, 8.0, 2.0, 10.0, 12.0, 4.0, 14.0, 6.0, 3.0, 11.0, 1.0, 9.0, 15.0, 7.0, 13.0, 5.0];
        let (sw, sh) = (size.0 as f32, size.1 as f32);
        let k = (sw / w as f32).min(sh / h as f32);
        let at = |i: usize, n: usize, s: f32| {
            let v = ((i as f32 + 0.5 - n as f32 / 2.0) * k + s / 2.0 - 0.5).clamp(0.0, s - 1.001);
            (v as usize, v.fract())
        };
        let cols: Vec<(usize, f32)> = (0..w).map(|x| at(x, w, sw)).collect();
        for (y, row) in dst.chunks_mut(w).enumerate().take(h) {
            let (sy, fy) = at(y, h, sh);
            let (a, b) = (&px[sy * size.0..], &px[(sy + 1) * size.0..]);
            for (x, (d, &(sx, fx))) in row.iter_mut().zip(&cols).enumerate() {
                let bay = BAYER[(y & 3) * 4 + (x & 3)] / 16.0;
                let c = |i: usize| {
                    let (t, u) = (a[sx][i] + (a[sx + 1][i] - a[sx][i]) * fx, b[sx][i] + (b[sx + 1][i] - b[sx][i]) * fx);
                    ((t + (u - t) * fy) * 255.0 + bay).min(255.0) as u32
                };
                *d = c(0) << 16 | c(1) << 8 | c(2);
            }
        }
    }
}

#[cfg(test)]
#[path = "wall_tests.rs"]
mod tests;
