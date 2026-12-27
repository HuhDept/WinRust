//! Pure optical math primitives for the Oxid Liquid Glass renderer (squircle SDF, mip sampler, color ops).

use crate::wallpaper::{MipLevel, WallpaperPyramid};

#[inline]
pub fn sd_squircle(qx: f32, qy: f32, sx: f32, sy: f32, rad: f32, n: f32, inv_n: f32) -> (f32, f32, f32) {
    if qx > 0.0 && qy > 0.0 {
        let ux = qx / rad;
        let uy = qy / rad;
        let l = (ux.powf(n) + uy.powf(n)).powf(inv_n);
        let k = l.powf(1.0 - n);
        let gx = ux.powf(n - 1.0) * k / rad;
        let gy = uy.powf(n - 1.0) * k / rad;
        let gl = (gx * gx + gy * gy).sqrt().max(1e-5);
        ((l - 1.0) / gl, sx * gx / gl, sy * gy / gl)
    } else {
        let ex = qx - rad;
        let ey = qy - rad;
        if ex > ey { (ex, sx, 0.0) } else { (ey, 0.0, sy) }
    }
}

#[inline]
pub fn sample_bg(pyr: &WallpaperPyramid, mut px: f32, mut py: f32, blur: f32) -> (f32, f32, f32) {
    if pyr.levels.is_empty() {
        return (0.06, 0.07, 0.09);
    }
    px = px.clamp(0.5, pyr.vw as f32 - 0.5);
    py = py.clamp(0.5, pyr.vh as f32 - 0.5);
    let u = px / pyr.vw as f32;
    let v = py / pyr.vh as f32;
    if blur < 0.35 {
        return sample_level(&pyr.levels[0], u, v);
    }
    let lod = (1.0 + blur * 0.75).log2().max(0.0);
    let max_l = pyr.levels.len() - 1;
    if lod >= max_l as f32 {
        return sample_level(&pyr.levels[max_l], u, v);
    }
    let l0 = lod as usize;
    let frac = lod - l0 as f32;
    let (r0, g0, b0) = sample_level(&pyr.levels[l0], u, v);
    if frac > 0.015 {
        let (r1, g1, b1) = sample_level(&pyr.levels[l0 + 1], u, v);
        (lerp(r0, r1, frac), lerp(g0, g1, frac), lerp(b0, b1, frac))
    } else {
        (r0, g0, b0)
    }
}

#[inline]
fn sample_level(lvl: &MipLevel, u: f32, v: f32) -> (f32, f32, f32) {
    let (w, h) = (lvl.w as i32, lvl.h as i32);
    let fx = u * w as f32 - 0.5;
    let fy = v * h as f32 - 0.5;
    let x0 = fx.floor() as i32;
    let y0 = fy.floor() as i32;
    let tx = fx - x0 as f32;
    let ty = fy - y0 as f32;
    let cx0 = x0.clamp(0, w - 1) as usize;
    let cx1 = (x0 + 1).clamp(0, w - 1) as usize;
    let cy0 = y0.clamp(0, h - 1) as usize;
    let cy1 = (y0 + 1).clamp(0, h - 1) as usize;
    let s = &lvl.rgb;
    let i00 = (cy0 * lvl.w + cx0) * 3;
    let i10 = (cy0 * lvl.w + cx1) * 3;
    let i01 = (cy1 * lvl.w + cx0) * 3;
    let i11 = (cy1 * lvl.w + cx1) * 3;
    let (w00, w10, w01, w11) = ((1.0 - tx) * (1.0 - ty), tx * (1.0 - ty), (1.0 - tx) * ty, tx * ty);
    const INV: f32 = 1.0 / 255.0;
    (
        (s[i00] as f32 * w00 + s[i10] as f32 * w10 + s[i01] as f32 * w01 + s[i11] as f32 * w11) * INV,
        (s[i00 + 1] as f32 * w00 + s[i10 + 1] as f32 * w10 + s[i01 + 1] as f32 * w01 + s[i11 + 1] as f32 * w11) * INV,
        (s[i00 + 2] as f32 * w00 + s[i10 + 2] as f32 * w10 + s[i01 + 2] as f32 * w01 + s[i11 + 2] as f32 * w11) * INV,
    )
}

#[inline]
pub fn bevel(t: f32) -> f32 {
    if t >= 1.0 { 0.0 } else if t <= 0.0 { 1.0 } else { let u = 1.0 - t; 1.0 - (1.0 - u * u).max(0.0).sqrt() }
}

#[inline]
pub fn vibrance(r: &mut f32, g: &mut f32, b: &mut f32, s: f32) {
    let l = 0.299 * *r + 0.587 * *g + 0.114 * *b;
    *r = (l + (*r - l) * s).max(0.0);
    *g = (l + (*g - l) * s).max(0.0);
    *b = (l + (*b - l) * s).max(0.0);
}

#[inline]
pub fn smoothstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

#[inline]
pub fn lerp(a: f32, b: f32, t: f32) -> f32 { a + (b - a) * t }
