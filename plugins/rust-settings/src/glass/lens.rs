//! A piece of liquid glass on the picture: frosted inside, at its edges it bends what is behind it, light runs along its rim
//! and it throws a soft shadow.

use super::*;

/// What a piece of glass lies on: the picture as large as the window, and its frosted copy at half that size.
pub(super) struct Under<'a> {
    pub(super) clear: &'a [u32],
    pub(super) frost: &'a [u32],
    pub(super) w: usize,
    pub(super) h: usize,
}

/// The room around the glass for its shadow.
pub(super) fn room(dpi: i32) -> i32 { 12 * dpi / 96 }

fn split(p: u32) -> [f32; 3] { [16, 8, 0].map(|s| (p >> s & 255) as f32) }

/// The way out of a rounded rectangle at (x, y) from its middle: how deep inside (negative: outside), and the direction to
/// the nearest edge.
fn depth(x: f32, y: f32, (hw, hh): (f32, f32), rad: f32) -> (f32, (f32, f32)) {
    let (qx, qy) = (x.abs() - (hw - rad), y.abs() - (hh - rad));
    if qx > 0.0 && qy > 0.0 {
        let l = qx.hypot(qy).max(0.001);
        (rad - l, (qx / l * x.signum(), qy / l * y.signum()))
    } else if qx > qy {
        (rad - qx, (x.signum(), 0.0))
    } else {
        (rad - qy, (0.0, y.signum()))
    }
}

/// The glass at `r` with corners of diameter `d`: premultiplied pixels, `room` wider than `r` at every side.
/// `film`: how white it is below and at its top.
pub(super) fn glass(u: &Under, r: RECT, d: i32, film: (f32, f32), light: bool, dpi: i32) -> Vec<u32> {
    let m = room(dpi);
    let (w, h) = ((r.right - r.left).max(1), (r.bottom - r.top).max(1));
    let (ow, oh) = ((w + 2 * m) as usize, (h + 2 * m) as usize);
    let k = dpi as f32 / 96.0;
    let half = (w as f32 / 2.0, h as f32 / 2.0);
    let rad = (d as f32 / 2.0).min(half.0).min(half.1);
    let band = (16.0 * k).min(half.0).min(half.1);
    let (bend, dark) = (34.0 * k, if light { 0.10 } else { 0.30 });
    let clear = |x: f32, y: f32| u.clear[(y.max(0.0) as usize).min(u.h - 1) * u.w + (x.max(0.0) as usize).min(u.w - 1)];
    let fw = u.w.div_ceil(2);
    let frost = |x: i32, y: i32| u.frost[(y.max(0) as usize).min(u.h - 1) / 2 * fw + (x.max(0) as usize).min(u.w - 1) / 2];
    let deep_in = band.max(rad).ceil(); // from here on no edge is near: only frost
    let mut out = vec![0u32; ow * oh];
    for (j, row) in out.chunks_mut(ow).enumerate() {
        let wy = r.top - m + j as i32;
        let y = wy as f32 + 0.5 - (r.top + r.bottom) as f32 / 2.0;
        let white = film.0 + (film.1 - film.0) * (0.5 - y / h as f32).clamp(0.0, 1.0);
        let plain = y.abs() < half.1 - deep_in;
        let film = (white * 256.0) as u32;
        for (i, o) in row.iter_mut().enumerate() {
            let wx = r.left - m + i as i32;
            let x = wx as f32 + 0.5 - (r.left + r.right) as f32 / 2.0;
            if plain && x.abs() < half.0 - deep_in {
                let c = frost(wx, wy);
                *o = [16, 8, 0].iter().fold(0xFF00_0000, |p, s| { let v = c >> s & 255; p | (v + (((255 - v) * film) >> 8)) << s });
                continue;
            }
            let (deep, n) = depth(x, y, half, rad);
            let cover = (deep + 0.5).clamp(0.0, 1.0);
            // the shadow falls a little downwards
            let shade = if cover < 1.0 {
                let far = (-depth(x, y - 3.0 * k, half, rad).0).max(0.0) / (m as f32 - 3.0 * k);
                dark * (1.0 - far).max(0.0).powi(2)
            } else { 0.0 };
            if cover <= 0.0 {
                *o = ((shade * 255.0) as u32) << 24;
                continue;
            }
            let mut c = split(frost(wx, wy));
            let edge = 1.0 - (deep / band).clamp(0.0, 1.0);
            if edge > 0.0 {
                let far = edge * edge * bend;
                let (sx, sy) = (wx as f32 - n.0 * far, wy as f32 - n.1 * far);
                let bent = split(clear(sx, sy));
                let e = (edge * 1.6).min(1.0);
                for (c, b) in c.iter_mut().zip(bent) {
                    *c += (b * if light { 1.0 } else { 1.25 } - *c) * e;
                }
            }
            // light from the upper left, thrown back by the far side as well
            let toward = -(n.0 * 0.55 + n.1 * 0.835);
            let shine = if toward > 0.0 { toward.powf(1.5) } else { 0.55 * (-toward).powf(2.0) };
            let line = (1.0 - (deep - 0.6 * k).abs() / (0.9 * k)).max(0.0);
            let glow = edge.powi(4) * 0.16 * shine;
            let a = (white + glow + line * (0.10 + 0.62 * shine)).min(1.0);
            let c = c.map(|c| (c + (255.0 - c) * a).min(255.0) * cover);
            let alpha = cover + shade * (1.0 - cover);
            *o = ((alpha * 255.0 + 0.5) as u32) << 24 | (c[0] as u32) << 16 | (c[1] as u32) << 8 | c[2] as u32;
        }
    }
    out
}

/// Puts premultiplied pixels, `w` wide, on the opaque `dst`, `dw` wide, at (x, y).
pub(super) fn lay(dst: &mut [u32], dw: usize, px: &[u32], w: usize, (x, y): (i32, i32)) {
    let dh = dst.len() / dw;
    for (j, row) in px.chunks(w).enumerate() {
        for (i, &p) in row.iter().enumerate() {
            let (tx, ty) = (x + i as i32, y + j as i32);
            if p >> 24 != 0 && tx >= 0 && ty >= 0 && (tx as usize) < dw && (ty as usize) < dh {
                let d = &mut dst[ty as usize * dw + tx as usize];
                let rest = 255 - (p >> 24);
                *d = [16, 8, 0].iter().fold(0, |c, s| c | ((p >> s & 255) + (*d >> s & 255) * rest / 255).min(255) << s);
            }
        }
    }
}

/// The same through GDI+, which keeps to the clip of `g`.
pub(super) unsafe fn put(g: *mut GpGraphics, px: &mut [u32], w: i32, (x, y): (i32, i32)) {
    const PARGB: i32 = 0x000E_200B;
    let h = px.len() as i32 / w;
    unsafe {
        let mut img: *mut GpBitmap = null_mut();
        if GdipCreateBitmapFromScan0(w, h, w * 4, PARGB, px.as_mut_ptr() as _, &mut img) == Ok && !img.is_null() {
            GdipSetInterpolationMode(g, InterpolationModeNearestNeighbor);
            GdipDrawImageRectI(g, img as _, x, y, w, h);
            GdipDisposeImage(img as _);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_edge_bends_the_picture_and_the_middle_is_frosted() {
        let (w, h) = (300usize, 200usize);
        // stripes behind it, gray when frosted
        let clear: Vec<u32> = (0..w * h).map(|i| if i % w / 10 % 2 == 0 { 0x20_2020 } else { 0x60_6060 }).collect();
        let frost = vec![0x40_4040; w.div_ceil(2) * h.div_ceil(2)];
        let u = Under { clear: &clear, frost: &frost, w, h };
        let r = RECT { left: 50, top: 40, right: 250, bottom: 160 };
        for dpi in [96, 144, 192] {
            let px = glass(&u, r, 28, (0.0, 0.0), false, dpi);
            let m = room(dpi);
            let (ow, at) = ((200 + 2 * m) as usize, |x: i32, y: i32| px[((y - r.top + m) * (200 + 2 * m) + x - r.left + m) as usize]);
            assert_eq!(px.len(), ow * (120 + 2 * m) as usize);
            assert_eq!(at(150, 100), 0xFF40_4040, "nothing but frost in the middle");
            assert!((51..64).any(|x| at(x, 100) & 255 != 0x40), "bent at the edge");
            assert!(at(150, 41) & 255 > at(150, 100) & 255, "light on the upper rim");
            assert!(at(150, 163) >> 24 > 0 && at(150, 163) & 0xFF_FFFF == 0, "a shadow under it");
            assert!(px.iter().all(|p| [16, 8, 0].iter().all(|s| p >> s & 255 <= p >> 24)), "premultiplied");
        }
        // partly outside of the window, and tiny
        glass(&u, RECT { left: -80, top: -90, right: 500, bottom: 400 }, 28, (0.1, 0.2), true, 96);
        glass(&u, RECT { left: 5, top: 5, right: 6, bottom: 6 }, 28, (0.1, 0.2), true, 96);
    }
}
