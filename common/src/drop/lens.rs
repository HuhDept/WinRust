//! What a drop looks like: `shade` of rust-glass's `glass.wgsl` for one shape, on pixels in memory. Near its outline it
//! shows what lies further inside, red bent more than blue; a line in the colour of what is behind and a rim of light close
//! it off. As it settles (`lift` 0) it is a solid knob.

/// How a drop is drawn.
use super::shape::{Shape, Table};

#[derive(Clone, Copy, Debug)]
pub struct Look {
    pub face: (u32, f32), // its colour (0xRRGGBB) and how much of it covers what is behind
    pub lift: f32,        // 0: a solid piece, 1: a lens
    pub calm: bool,       // text lies on it or under it: a gentle lens
    pub dark: bool,
    pub k: f32,    // the scale
    pub rad: f32,  // its corners' radius, px; as much as there is: round ends
    pub turn: f32, // see `Seen::turn`
}

impl Look {
    /// A knob: white at rest, clear when lifted.
    pub fn knob(lift: f32, turn: f32, dark: bool, k: f32) -> Look {
        let a = (1.0 - lift.clamp(0.0, 1.0) * 1.35).max(0.0).powf(1.2);
        Look { face: (if dark { 0xF5F5F5 } else { 0xFFFFFF }, a), lift, calm: false, dark, k, rad: f32::MAX, turn }
    }

    /// A piece of glass with text on it.
    pub fn calm(face: (u32, f32), rad: f32, dark: bool, k: f32) -> Look {
        Look { face, lift: 1.0, calm: true, dark, k, rad, turn: 0.0 }
    }

    /// How far its edge bends and how deep that reaches, inwards and at its very rim, px.
    #[inline]
    fn optics(&self, half: f32) -> Optics {
        let t = self.lift.clamp(0.0, 1.0);
        let (bend, deep) = if self.calm { (14.4, 5.2) } else { (20.0, 9.4) };
        let deep = deep * self.k;
        let fit = (half * 0.98 / deep).min(1.0); // the curved part is not wider than the drop
        Optics { inner: bend * self.k * fit.max(0.35) * t, inner_h: deep * fit, outer: 6.0 * self.k * fit * t, outer_h: (1.6 * self.k * fit).max(0.5) }
    }
}

struct Optics { inner: f32, inner_h: f32, outer: f32, outer_h: f32 }

#[inline]
fn bevel(t: f32) -> f32 {
    let u = 1.0 - t.clamp(0.0, 1.0);
    1.0 - (1.0 - u * u).max(0.0).sqrt()
}

impl Optics {
    /// How far along the way out what is seen `deep` px inside the outline lies.
    #[inline]
    fn shift(&self, deep: f32) -> f32 {
        self.outer * bevel(deep / self.outer_h) - self.inner * bevel(deep / self.inner_h.max(0.5))
    }
}

type Rgb = [f32; 3];

#[inline]
fn part(p: u32) -> Rgb { [(p >> 16 & 255) as f32 / 255.0, (p >> 8 & 255) as f32 / 255.0, (p & 255) as f32 / 255.0] }
#[inline]
fn mix(a: Rgb, b: Rgb, t: f32) -> Rgb { std::array::from_fn(|i| a[i] + (b[i] - a[i]) * t) }
#[inline]
fn vivid(c: Rgb, s: f32) -> Rgb {
    let l = c[0] * 0.299 + c[1] * 0.587 + c[2] * 0.114;
    c.map(|v| (l + (v - l) * s).max(0.0))
}
#[inline]
fn smooth(a: f32, b: f32, x: f32) -> f32 {
    let t = ((x - a) / (b - a)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}
#[inline]
fn gauss(x: f32) -> f32 { (-x * x).exp() }

/// The px of the picture a drop at `at` needs or changes: left, top, right, bottom.
pub fn room([x, y, w, h]: [f32; 4], look: &Look, (fw, fh): (i32, i32)) -> [i32; 4] {
    let m = 20.0 * look.k; // its shadow
    [((x - m) as i32).max(0), ((y - m) as i32).max(0), ((x + w + m).ceil() as i32).min(fw), ((y + h + m).ceil() as i32).min(fh)]
}

/// Lays a drop at `at` (left, top, width, height in px) on the picture `px`, `size` px large (0x__RRGGBB, opaque), as much
/// of it as `here` says. `clip` (left, top, right, bottom): nothing is painted beside it.
#[inline] // built with the program that calls it: the bar is built for speed, this crate for size
pub fn draw(px: &mut [u32], size: (i32, i32), at: [f32; 4], look: &Look, here: f32, clip: Option<[i32; 4]>) {
    let (fw, fh) = size;
    let [x, y, w, h] = at;
    let area = room(at, look, size);
    let [xa, ya, xb, yb] = area;
    if px.len() < (fw.max(0) * fh.max(0)) as usize || w < 2.0 || h < 2.0 || here <= 0.0 || xa >= xb || ya >= yb || !(x + y + w + h).is_finite() {
        return;
    }
    let (cw, ch) = (xb - xa, yb - ya);
    let mut under: Vec<u32> = Vec::with_capacity((cw * ch) as usize);
    (ya..yb).for_each(|r| under.extend_from_slice(&px[(r * fw + xa) as usize..(r * fw + xb) as usize]));
    // the pixels around a point, by how near they are
    let seen = |sx: f32, sy: f32| -> Rgb {
        let (sx, sy) = ((sx - xa as f32 - 0.5).clamp(0.0, (cw - 1) as f32), (sy - ya as f32 - 0.5).clamp(0.0, (ch - 1) as f32));
        let (ix, iy) = (sx as i32, sy as i32);
        let (tx, ty) = (sx - ix as f32, sy - iy as f32);
        let get = |i: i32, j: i32| part(under[(j.min(ch - 1) * cw + i.min(cw - 1)) as usize]);
        mix(mix(get(ix, iy), get(ix + 1, iy), tx), mix(get(ix, iy + 1), get(ix + 1, iy + 1), tx), ty)
    };
    let (ox, oy) = (x + w / 2.0, y + h / 2.0);
    let shape = Shape::of(w, h, look.rad);
    let half = shape.hw.min(shape.hh);
    let (k, t) = (look.k, look.lift.clamp(0.0, 1.0));
    let l = |rest: f32, up: f32| rest + (up - rest) * t;
    let dark = look.dark as u8 as f32;
    let opt = look.optics(half);
    // the light that crossed the body: its rim, dark line and shadow have the colour of what is behind it
    let mut all = [0.0; 3];
    for j in -2..=2 {
        for i in -2..=2 {
            let c = seen(ox + i as f32 * half * 0.4, oy + j as f32 * half * 0.4);
            (0..3).for_each(|n| all[n] += c[n] / 25.0);
        }
    }
    let line_c = vivid(all, 10.0).map(|v| (v * 0.5).min(1.0));
    let cast_c = vivid(all, 2.4).map(|v| (v * v * 1.05).min(1.0) * l(0.0, if look.calm { 0.285 } else { 0.95 }));
    // rust-glass's numbers for the knob at rest and for the lens
    let spread = if look.calm { 0.0102 } else { l(0.0, 0.17) };
    let lo = if look.calm { 0.0 } else { l(if look.dark { 0.06 } else { 0.62 }, if look.dark { 0.06 } else { 0.15 }) };
    let shadow = l(0.15, if look.calm { 0.08 } else { 0.17 });
    let (cast_r, cast_y) = (9.0 * k * if look.calm { 1.0 + 0.7 * t } else { 1.0 }, l(2.5, 5.0) * k);
    let glow = l(0.0, if look.calm { 0.38 } else { 0.20 }) * (1.0 - 0.4 * dark);
    let (shade, line_a) = (l(0.0, 0.09), l(0.0, if look.calm { 0.092 } else { 0.90 }));
    let (rim, rim_base) = (1.0 - 0.28 * dark, l(0.3, 0.06));
    let rw = (l(0.6, 0.75) * k.max(1.0).sqrt() * k.max(1.0)).max(0.9);
    let body = (half * 0.95).min(34.0 * k).max(1.0);
    let band_w = (opt.inner_h * 0.55).min(half * 0.5).max(2.0 * k);
    let (ls, lc) = (LIGHT + look.turn).sin_cos();
    let light = (ls, -lc);
    let (face, face_a) = (part(look.face.0), look.face.1.clamp(0.0, 1.0));
    let plain = opt.inner_h.max(opt.outer_h).max(body).max(rw * 14.0); // nothing of an edge reaches further in
    let bent = opt.inner_h.max(opt.outer_h).max(band_w).max(rw * 14.0); // further in it only takes light and shade
    let [ca, cb, cc, cd] = clip.unwrap_or([0, 0, fw, fh]);
    // what follows from the distance to the outline alone, once for all pixels
    let ring = Table::of(-1.0, plain, 16.0, |s| {
        let deep = s.max(0.0);
        let e = 1.0 - smooth(0.0, body, deep);
        let line = gauss((s - rw * 0.55) / (rw * 0.68));
        let band = 1.0 - smooth(0.0, band_w, deep);
        [
            opt.shift(deep),
            (1.0 - opt.shift(deep + 0.5) + opt.shift((deep - 0.5).max(0.0))).abs(),
            e * e,
            gauss((deep - 0.18 * k).max(0.0) / (0.40 * k).max(0.7)),
            if look.dark { 0.0 } else { band * band * 0.05 },
            0.55 * line + 0.45 * (-deep / (rw * 3.2)).exp() * (1.0 - 0.5 * dark),
            (-deep / (2.0 * k).max(0.8)).exp() * (glow * 2.4).min(0.6),
        ]
    });
    let cast = Table::of(-20.0 * k, 40.0 * k, 8.0, |ds| [1.0 / (1.0 + (ds / (cast_r * 0.38)).exp())]);
    // and from the direction it looks in, which is the same all along a straight side
    let (mut last, mut seen_from) = (f32::NAN, [0.0; 5]);
    let mut from = |facing: f32| {
        if facing != last {
            let (near, far) = (facing.max(0.0), (-facing).max(0.0));
            let split = spread * (1.0 - 1.55 * smooth(0.0, 0.5, far));
            let dir = (1.0 - 0.9 * line_a) * near.powf(1.6) + far.powf(1.2);
            (last, seen_from) = (facing, [split, near, far, dir, smooth(0.0, 0.5, far)]);
        }
        seen_from
    };
    for yy in ya.max(cb)..yb.min(cd) {
        let py = yy as f32 + 0.5;
        let row = &mut px[(yy * fw) as usize..((yy + 1) * fw) as usize];
        for xx in xa.max(ca)..xb.min(cc) {
            let q = xx as f32 + 0.5;
            let (d, nx, ny) = shape.dist(q - ox, py - oy);
            let o = &mut row[xx as usize];
            let was = part(*o);
            let deep = (-d).max(0.0);
            if deep > plain {
                let c = was.map(|v| lo + v * (1.0 - lo));
                *o = pack(mix(was, mix(c, face, face_a), here));
                continue;
            }
            if deep > bent {
                let [_, near, far, ..] = from(nx * light.0 + ny * light.1);
                let e = ring.at(deep)[2];
                let c = mix(was.map(|v| lo + v * (1.0 - lo)), face, face_a).map(|v| v * (1.0 - shade * e * near));
                *o = pack(mix(was, mix(c, [1.0; 3], glow * e * far), here));
                continue;
            }
            let cover = smooth(0.72, -0.72, d);
            let mut out = was;
            if cover < 1.0 {
                let [soft] = cast.at(shape.dist(q - ox, py - cast_y - oy).0);
                let touch = if d > 8.0 * k { 0.0 } else { (-d.max(0.0) / (1.2 * k)).exp() * line_a.min(0.3) * 0.30 };
                out = mix(out, cast_c, (shadow * soft + touch).clamp(0.0, 1.0));
            }
            if cover > 0.0 {
                let [part_by, near, far, dir, back] = from(nx * light.0 + ny * light.1);
                let [shift, foot, e, edge, band, profile, halo] = ring.at(-d);
                let mut c = if foot > 1.3 || (shift * part_by).abs() > 0.35 {
                    let (mut sum, mut by) = ([0.0; 3], [0.0; 3]);
                    for i in 0..8 {
                        let t = (i as f32 + 0.5) / 8.0;
                        let sub = (((i * 5 + 2) % 8) as f32 + 0.5) / 8.0 - 0.5;
                        let at = opt.shift((deep + sub).max(0.0)) * (1.0 + part_by * (1.0 - 2.0 * t)) - sub;
                        let c = seen(q + nx * at, py + ny * at);
                        for n in 0..3 {
                            let f = (1.0 - (t - n as f32 * 0.5).abs() * 1.9).max(0.0);
                            sum[n] += c[n] * f;
                            by[n] += f;
                        }
                    }
                    std::array::from_fn(|n| sum[n] / by[n])
                } else { seen(q + nx * shift, py + ny * shift) };
                c = c.map(|v| lo + v * (1.0 - lo));
                c = mix(c, face, face_a);
                c = c.map(|v| v * (1.0 - shade * e * near));
                c = mix(c, [1.0; 3], glow * e * far);
                c = mix(c, line_c, line_a * edge * (1.0 - 0.92 * smooth(0.1, 0.8, far)));
                c = mix(c, [0.0; 3], band);
                let key = rim_base + (1.0 - rim_base) * dir.min(1.0);
                let shine = mix([1.0; 3], vivid(c, 1.4).map(|v| (v * 1.5 + 0.15).min(1.0)), 0.25);
                c = mix(c, shine, (rim * (key * profile + dir * halo * back)).clamp(0.0, 1.0));
                out = mix(out, c, cover);
            }
            *o = pack(mix(was, out, here));
        }
    }
}

const LIGHT: f32 = 0.0; // where the light comes from, radians from straight above

#[inline]
fn pack(c: Rgb) -> u32 {
    let v = c.map(|v| (v * 255.0 + 0.5).clamp(0.0, 255.0) as u32);
    0xFF00_0000 | v[0] << 16 | v[1] << 8 | v[2]
}

/// Where the drop at `at` in a picture of `size` px shows another place of what is behind it: the pixel, and the one it
/// shows. For who lays the same content over another picture later.
pub fn bends(at: [f32; 4], look: &Look, (fw, fh): (i32, i32), out: &mut Vec<(u32, u32)>) {
    let [x, y, w, h] = at;
    if w < 2.0 || h < 2.0 || look.lift <= 0.0 { return; }
    let shape = Shape::of(w, h, look.rad);
    let opt = look.optics(shape.hw.min(shape.hh));
    for yy in (y as i32).max(0)..((y + h).ceil() as i32).min(fh) {
        for xx in (x as i32).max(0)..((x + w).ceil() as i32).min(fw) {
            let (d, nx, ny) = shape.dist(xx as f32 + 0.5 - x - w / 2.0, yy as f32 + 0.5 - y - h / 2.0);
            let far = if d < 0.0 { opt.shift(-d) } else { 0.0 };
            if far.abs() < 0.5 { continue; }
            let (sx, sy) = (((xx as f32 + 0.5 + nx * far) as i32).clamp(0, fw - 1), ((yy as f32 + 0.5 + ny * far) as i32).clamp(0, fh - 1));
            out.push(((yy * fw + xx) as u32, (sy * fw + sx) as u32));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn red_line(w: i32, h: i32) -> Vec<u32> {
        (0..w * h).map(|i| if (i / w - h / 2).abs() < 4 { if i % w < w / 2 { 0xFFFF_4040 } else { 0xFF60_6060 } } else { 0xFF28_2828 }).collect()
    }

    #[test]
    fn at_rest_a_white_knob_and_lifted_a_lens() {
        for k in [1.0, 1.25, 1.5, 2.0] {
            let (w, h) = ((120.0 * k) as i32, (60.0 * k) as i32);
            let at = |s: (f32, f32)| [(w as f32 - s.0 * k) / 2.0, (h as f32 - s.1 * k) / 2.0, s.0 * k, s.1 * k];
            for dark in [true, false] {
                let start = red_line(w, h);
                let mid = (h / 2 * w + w / 2 - (5.0 * k) as i32) as usize;
                let mut px = start.clone();
                draw(&mut px, (w, h), at((37.0, 24.0)), &Look::knob(0.0, 0.0, dark, k), 1.0, None);
                assert!((px[mid] & 255) > 0xF0, "{:08x}", px[mid]);
                assert_eq!((px[0], px[(w * h - 1) as usize]), (start[0], start[(w * h - 1) as usize]));
                let mut px = start.clone();
                draw(&mut px, (w, h), at((50.4, 34.6)), &Look::knob(1.0, 0.0, dark, k), 1.0, None);
                let (r, b) = (px[mid] >> 16 & 255, px[mid] & 255);
                assert!(r > b + 60, "the line is seen through it: {:08x}", px[mid]);
                assert!(px.iter().zip(&start).filter(|(a, b)| a != b).count() > 1000);
                assert!(px.iter().all(|p| p >> 24 == 255));
            }
        }
    }

    #[test]
    fn it_may_lie_partly_outside_and_keeps_to_its_clip() {
        let (w, h) = (80, 50);
        let start = red_line(w, h);
        for at in [[-20.0, -10.0, 50.0, 34.0], [60.0, 30.0, 50.0, 34.0], [-500.0, 0.0, 50.0, 34.0], [0.0, 0.0, 1.0, 1.0], [f32::NAN, 0.0, 50.0, 34.0]] {
            let look = Look::knob(1.0, 0.2, true, 1.0);
            let mut px = start.clone();
            draw(&mut px, (w, h), at, &look, 1.0, None);
            bends(at, &look, (w, h), &mut Vec::new());
            let mut px = start.clone();
            draw(&mut px, (w, h), at, &look, 1.0, Some([10, 10, 60, 40]));
            assert!((0..w * h).filter(|i| !(10..60).contains(&(i % w)) || !(10..40).contains(&(i / w))).all(|i| px[i as usize] == start[i as usize]));
        }
        let mut px = start.clone();
        draw(&mut px, (w, h), [10.0, 10.0, 50.0, 30.0], &Look::calm((0xFFFFFF, 0.2), 9.0, true, 1.0), 0.0, None);
        assert_eq!(px, start); // not there yet
    }
}
