//! What makes a surface look like a piece of glass rather than a tint: near its outline the picture behind shows clear and
//! bent, further in it calms down so that text reads (`calm`); and what lies on it (tiles, cards, buttons) is a lens of its
//! own, bent and lit straight in the pixels while it is painted (`lens`), so it follows whatever moves.

use super::*;

/// How bright the glass gets at its edge, before `calm`: on dark glass, then on light.
pub(super) const EDGE: [(f32, f32); 2] = [(0.05, 0.74), (0.50, 1.0)];

const BEND: f32 = 2.4; // how far a lens bends at its edge, times its band

/// How deep inside a rounded rectangle, `hw` and `hh` half as large, the point (x, y) from its middle is (negative: outside),
/// and the way to its nearest edge.
fn depth(x: f32, y: f32, hw: f32, hh: f32, rad: f32) -> (f32, f32, f32) {
    let (qx, qy) = (x.abs() - (hw - rad), y.abs() - (hh - rad));
    if qx > 0.0 && qy > 0.0 {
        let l = (qx * qx + qy * qy).sqrt().max(0.001);
        (rad - l, qx / l * x.signum(), qy / l * y.signum())
    } else if qx > qy {
        (rad - qx, x.signum(), 0.0)
    } else {
        (rad - qy, 0.0, y.signum())
    }
}

fn smooth(t: f32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

/// Takes the brightness out of the middle of a surface of `mat`, where its text is: whatever is behind, it stays within
/// `PANEL` there. The band along the edge keeps the glass as it was drawn.
pub(super) fn calm(px: &mut [u32], w: i32, h: i32, radius: i32, mat: Mat, light: bool) {
    calm_by(&calming(w, h, radius, mat, light), px, light);
}

/// How much of each pixel's brightness `calm` leaves, in 256ths; empty: all of it.
pub(super) fn calming(w: i32, h: i32, radius: i32, mat: Mat, light: bool) -> Vec<u16> {
    if mat != Mat::Panel {
        return Vec::new();
    }
    let range = PANEL[light as usize];
    let edge = EDGE[light as usize];
    // on light glass the same is done to what it lacks to white
    let keep = if light { (1.0 - range.0) / (1.0 - edge.0) } else { range.1 / edge.1 };
    let k = crate::SCALE.get().max(0.5);
    let (hw, hh) = (w as f32 / 2.0, h as f32 / 2.0);
    let rad = (radius as f32).min(hw).min(hh);
    let band = (hw.min(hh) * 0.13).clamp(6.0 * k, 15.0 * k);
    let whole = (band.max(rad).ceil() as i32 + 1).min(w / 2);
    let mut map = vec![((1.0 + (keep - 1.0)) * 256.0) as u16; (w * h) as usize];
    for (y, row) in map.chunks_mut(w as usize).enumerate() {
        let y = y as f32 + 0.5;
        let inside = (y - hh).abs() < hh - whole as f32;
        for (x, p) in row.iter_mut().enumerate() {
            if inside && (x as i32) >= whole && (x as i32) < w - whole { continue; }
            let t = depth(x as f32 + 0.5 - hw, y - hh, hw, hh, rad).0 / band;
            *p = ((1.0 + (keep - 1.0) * smooth(t)) * 256.0) as u16;
        }
    }
    map
}

/// `calm` with its map.
pub(super) fn calm_by(map: &[u16], px: &mut [u32], light: bool) {
    let flip = if light { 0x00FF_FFFF } else { 0 };
    for (p, &f) in px.iter_mut().zip(map) {
        let (q, f) = (*p ^ flip, f as u32);
        let q = (((q & 0xFF_00FF) * f) >> 8 & 0xFF_00FF) | (((q & 0x00_FF00) * f) >> 8 & 0x00_FF00);
        *p = 0xFF00_0000 | ((q ^ flip) & 0xFF_FFFF);
    }
}

/// A lens at (x, y), `w` x `h` px with corners of `rad`, laid on what is painted there: a body of COLORREF `c` at opacity
/// `a`, thinner towards the edge, where it bends what is under it, and light along its rim. `lit`: 0 to 1, more light.
/// False when `dc` is no frame of glass.
pub(crate) unsafe fn lens(dc: HDC, [x, y, w, h]: [f32; 4], rad: f32, c: u32, a: f32, lit: f32) -> bool {
    let (fdc, bits, fw, fh) = super::tilt_fill::framed();
    if fdc != dc as isize || bits.is_null() {
        return false;
    }
    lens_on(bits, (fw, fh), super::press::squeeze([x, y, w, h], (fw, fh), crate::SCALE.get()), rad, (c, a), lit);
    true
}

/// `lens` on the picture `bits`, `fw` x `fh` px; `body`: its colour and opacity.
pub(crate) unsafe fn lens_on(bits: *mut u32, (fw, fh): (i32, i32), [x, y, w, h]: [f32; 4], rad: f32, (c, a): (u32, f32), lit: f32) {
    let k = crate::SCALE.get().max(0.5);
    let light = crate::style().light();
    let cast = (5.0 * k).ceil(); // its shadow
    let (xa, xb) = (((x - cast) as i32).max(0), ((x + w + cast).ceil() as i32).min(fw));
    let (ya, yb) = (((y - cast) as i32).max(0), ((y + h + cast).ceil() as i32).min(fh));
    if w < 2.0 || h < 2.0 || xa >= xb || ya >= yb {
        return;
    }
    live::note_lens(live::Lens::Edge([x, y, w, h], rad, k));
    GdiFlush();
    let px = std::slice::from_raw_parts_mut(bits, (fw * fh) as usize);
    let (cw, ch) = (xb - xa, yb - ya);
    let mut under: Vec<u32> = Vec::with_capacity((cw * ch) as usize);
    (ya..yb).for_each(|r| under.extend_from_slice(&px[(r * fw + xa) as usize..(r * fw + xb) as usize]));
    let at = |sx: f32, sy: f32| under[((sy as i32 - ya).clamp(0, ch - 1) * cw + (sx as i32 - xa).clamp(0, cw - 1)) as usize];
    let part = |p: u32| [(p & 255) as f32, (p >> 8 & 255) as f32, (p >> 16 & 255) as f32];
    let body = [(c >> 16 & 255) as f32, (c >> 8 & 255) as f32, (c & 255) as f32]; // B, G, R
    let (hw, hh) = (w / 2.0, h / 2.0);
    let rad = rad.min(hw).min(hh);
    let band = (11.0 * k).min(hw.min(hh) * 0.6);
    let bend = BEND * band;
    let shadow = if light { 0.07 } else { 0.20 };
    let deep_in = (band.max(rad) + 1.0).ceil();
    let glow = 0.05 + 0.10 * lit;
    let clear = if a < 0.9 { 0.55 } else if light { 0.12 } else { 0.35 }; // a button in the accent keeps its colour to the edge
    // what the glass does at (qx, qy) from its middle
    let spot = |qx: f32, qy: f32| {
        let (deep, nx, ny) = depth(qx, qy, hw, hh, rad);
        if deep >= band {
            return Spot { cover: 1.0, shade: 1.0, off: (0.0, 0.0), lift: 1.0, thin: a, white: 0.0 };
        }
        let cover = (deep + 0.5).clamp(0.0, 1.0);
        let shade = if cover < 1.0 {
            let far = (-depth(qx, qy - 1.5 * k, hw, hh, rad).0).max(0.0) / cast;
            1.0 - shadow * (1.0 - far).max(0.0).powi(2)
        } else { 1.0 };
        let edge = 1.0 - (deep / band).clamp(0.0, 1.0);
        let far = edge * edge * bend;
        let toward = -(nx * 0.55 + ny * 0.835); // light from the upper left, thrown back by the far side as well
        let shine = if toward > 0.0 { toward * toward.sqrt() } else { 0.6 * toward * toward };
        let line = (1.0 - (deep - 0.6 * k).abs() / (0.85 * k)).max(0.0);
        Spot {
            cover,
            shade,
            off: (nx * far, ny * far),
            lift: 1.0 + if light { 0.04 } else { 0.45 } * edge,
            thin: a * (1.0 - clear * edge),
            white: glow * edge * edge * (0.4 + shine) + line * (0.12 + (0.46 + 0.16 * lit) * shine),
        }
    };
    let draw = |o: &mut u32, xx: i32, yy: i32, s: &Spot, sheen: f32| {
        let mut v = part(*o).map(|v| v * s.shade);
        if s.cover > 0.0 {
            // red and blue bend a little less and more than green: the colours part at the edge
            let look = |f: f32| part(at(xx as f32 + 0.5 - s.off.0 * f, yy as f32 + 0.5 - s.off.1 * f));
            let seen = if s.off.0.abs() + s.off.1.abs() < 0.5 { look(1.0) } else { [look(1.18)[0], look(1.0)[1], look(0.82)[2]] };
            let white = (s.white + sheen).min(1.0);
            for i in 0..3 {
                let g = (seen[i] * s.lift).min(255.0);
                let g = g + (body[i] - g) * s.thin;
                v[i] += (g + (255.0 - g) * white - v[i]) * s.cover;
            }
        }
        *o = 0xFF00_0000 | (v[2].min(255.0) as u32) << 16 | (v[1].min(255.0) as u32) << 8 | v[0].min(255.0) as u32;
    };
    // away from the corners a side is the same all along: worked out once for its columns, and once a row for top and bottom
    let mid = |from: f32, half: f32, lo: i32, hi: i32| (((from + deep_in).ceil() as i32).clamp(lo, hi), ((from + 2.0 * half - deep_in).floor() as i32).clamp(lo, hi));
    let ((ma, mb), (na, nb)) = (mid(x, hw, xa, xb), mid(y, hh, ya, yb));
    let mb = mb.max(ma);
    let qx = |xx: i32| xx as f32 + 0.5 - (x + hw);
    let sides: Vec<(i32, Spot)> = (xa..ma).chain(mb..xb).map(|xx| (xx, spot(qx(xx), 0.0))).collect();
    for yy in ya..yb {
        let py = yy as f32 + 0.5 - (y + hh);
        let sheen = 0.035 * (0.5 - py / h).clamp(0.0, 1.0) + 0.05 * lit; // a little lighter towards its top
        let row = &mut px[(yy * fw) as usize..((yy + 1) * fw) as usize];
        if yy < na || yy >= nb {
            for xx in (xa..ma).chain(mb..xb) {
                draw(&mut row[xx as usize], xx, yy, &spot(qx(xx), py), sheen);
            }
            let s = spot(0.0, py);
            if s.cover >= 1.0 && ma < mb {
                // whole pixels from straight above or below: three rows of what was there, one for each colour
                let far = |f: f32| {
                    let r = ((yy as f32 + 0.5 - s.off.1 * f) as i32 - ya).clamp(0, ch - 1) * cw - xa;
                    &under[(r + ma) as usize..(r + mb) as usize]
                };
                let ((blue, green), red) = (if s.off.1.abs() < 0.5 { (far(1.0), far(1.0)) } else { (far(1.18), far(1.0)) }, far(if s.off.1.abs() < 0.5 { 1.0 } else { 0.82 }));
                let white = (s.white + sheen).min(1.0);
                let keep = ((1.0 - s.thin) * (1.0 - white) * 256.0) as u32;
                let add = body.map(|b| ((b * s.thin * (1.0 - white) + 255.0 * white) * 256.0) as u32);
                let lift = (s.lift * 256.0) as u32;
                let one = |v: u32, add: u32| (((v * lift) >> 8).min(255) * keep + add) >> 8;
                for (((o, b), g), r) in row[ma as usize..mb as usize].iter_mut().zip(blue).zip(green).zip(red) {
                    *o = 0xFF00_0000 | one(r >> 16 & 255, add[2]) << 16 | one(g >> 8 & 255, add[1]) << 8 | one(b & 255, add[0]);
                }
                continue;
            }
            for (xx, o) in (ma..mb).zip(&mut row[ma as usize..mb as usize]) {
                draw(o, xx, yy, &s, sheen);
            }
            continue;
        }
        for (xx, s) in &sides {
            draw(&mut row[*xx as usize], *xx, yy, s, sheen);
        }
        // inside only the body and the sheen: in 256ths, two channels at a time
        let keep = ((1.0 - a) * (1.0 - sheen) * 256.0) as u32;
        let add = body.map(|b| ((b * a * (1.0 - sheen) + 255.0 * sheen) * 256.0) as u32);
        let (rb, g) = (add[2] << 16 | add[0], add[1] << 8);
        for o in &mut row[ma as usize..mb as usize] {
            *o = 0xFF00_0000 | ((*o & 0xFF_00FF) * keep + rb) >> 8 & 0xFF_00FF | ((*o & 0x00_FF00) * keep + g) >> 8 & 0x00_FF00;
        }
    }
}

/// Where a lens (its place, corners and scale) in a picture of `fw` x `fh` px shows glass of another place (see `live::layer`): the pixel, and the
/// ones it shows in blue, green and red.
pub(super) fn bends(([x, y, w, h], rad, k): ([f32; 4], f32, f32), (fw, fh): (i32, i32), out: &mut Vec<(u32, [u32; 3])>) {
    let (hw, hh) = (w / 2.0, h / 2.0);
    let rad = rad.min(hw).min(hh);
    let band = (11.0 * k).min(hw.min(hh) * 0.6);
    for yy in (y as i32).max(0)..((y + h).ceil() as i32).min(fh) {
        for xx in (x as i32).max(0)..((x + w).ceil() as i32).min(fw) {
            let (deep, nx, ny) = depth(xx as f32 + 0.5 - (x + hw), yy as f32 + 0.5 - (y + hh), hw, hh, rad);
            if !(0.0..band).contains(&deep) { continue; }
            let far = (1.0 - deep / band).powi(2) * BEND * band;
            if far < 0.5 { continue; }
            let from = |f: f32| {
                let (sx, sy) = (xx as f32 + 0.5 - nx * far * f, yy as f32 + 0.5 - ny * far * f);
                ((sy as i32).clamp(0, fh - 1) * fw + (sx as i32).clamp(0, fw - 1)) as u32
            };
            out.push(((yy * fw + xx) as u32, [from(1.18), from(1.0), from(0.82)]));
        }
    }
}

/// What a lens does with one pixel of its edge: how far it covers it, what its shadow leaves, how far away what is seen
/// there lies, how much brighter that is, how thick the body, how much white light.
struct Spot {
    cover: f32,
    shade: f32,
    off: (f32, f32),
    lift: f32,
    thin: f32,
    white: f32,
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_middle_is_calm_and_the_edge_is_not() {
        for light in [false, true] {
            // the brightest (on light glass the darkest) the glass is drawn
            let v = (if light { EDGE[1].0 } else { EDGE[0].1 } * 255.0).round() as u32;
            let (w, h) = (300, 200);
            let mut px = vec![0xFF00_0000 | (v * 0x01_0101); (w * h) as usize];
            calm(&mut px, w, h, 20, Mat::Bar, light);
            calm(&mut px, w, h, 20, Mat::Strip, light);
            assert!(px.iter().all(|p| p & 255 == v)); // only panels
            calm(&mut px, w, h, 20, Mat::Panel, light);
            let at = |y: i32| (px[(y * w + 150) as usize] & 255) as f32 / 255.0;
            assert!(if light { at(100) >= PANEL[1].0 - 0.01 } else { at(100) <= PANEL[0].1 + 0.01 });
            assert!((at(h - 1) * 255.0 - v as f32).abs() < 12.0);
        }
    }

    #[test]
    fn a_lens_keeps_to_its_place_and_its_middle_to_its_body() {
        let (w, h) = (120, 80);
        let mut px = vec![0xFF50_6070u32; (w * h) as usize];
        let dc = std::ptr::without_provenance_mut::<core::ffi::c_void>(0x77);
        let _f = frame(dc, px.as_mut_ptr(), w, h);
        unsafe {
            assert!(!lens(null_mut(), [0.0, 0.0, 50.0, 50.0], 8.0, 0, 0.3, 0.0));
            assert!(lens(dc, [30.0, 20.0, 60.0, 40.0], 12.0, 0, 0.5, 0.0));
            assert!(lens(dc, [100.0, 60.0, 60.0, 40.0], 12.0, 0, 0.5, 0.0)); // partly outside
        }
        assert_eq!(px[0], 0xFF50_6070);
        assert_eq!(px[(20 * w + 10) as usize], 0xFF50_6070);
        let mid = px[(40 * w + 60) as usize];
        assert!((mid >> 16 & 255) < 0x50 && mid >> 24 == 255);
        let rim = px[(20 * w + 60) as usize];
        assert!((rim >> 16 & 255) > (mid >> 16 & 255) + 20, "{rim:08x} {mid:08x}"); // its upper edge catches the light
    }
}
