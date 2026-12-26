//! topbar flyouts: fills, cards and inks for panels of glass. The painters mix solid colours for a solid ground; on glass
//! the same step from the ground is laid over it as a veil, so what is behind shines through evenly.

use super::*;

/// The veil that turns the ground `from` into `to`: its colour, black or white in each channel where it can, and opacity.
fn veil(from: u32, to: u32) -> (u32, f32) {
    let part = |c: u32, i: u32| (c >> (8 * i) & 255) as f32;
    let need = |i| {
        let (f, d) = (part(from, i), part(to, i) - part(from, i));
        if d >= 0.0 { d / (255.0 - f).max(1.0) } else { -d / f.max(1.0) }
    };
    let a = (0..3).map(need).fold(0.0, f32::max).min(1.0);
    if a < 0.004 {
        return (0, 0.0);
    }
    let c = |i| ((part(from, i) + (part(to, i) - part(from, i)) / a).round().clamp(0.0, 255.0) as u32) << (8 * i);
    (c(0) | c(1) | c(2), a)
}

/// `fill` with `to`, which was mixed for the ground `from`. `rad`: the corner's diameter, as in `fill`.
pub(crate) unsafe fn tint(dc: HDC, rc: RECT, from: u32, to: u32, rad: i32) {
    if !style().glass() {
        return fill(dc, rc, to, rad);
    }
    let (c, a) = veil(from, to);
    crate::mac::fill_round(dc, rc.left as f32, rc.top as f32, (rc.right - rc.left) as f32, (rc.bottom - rc.top) as f32, rad as f32 / 2.0, c, a);
}

fn luminance(c: u32) -> f32 {
    let part = |i: u32| {
        let v = (c >> (8 * i) & 255) as f32 / 255.0;
        if v <= 0.03928 { v / 12.92 } else { ((v + 0.055) / 1.055).powf(2.4) }
    };
    0.2126 * part(0) + 0.7152 * part(1) + 0.0722 * part(2)
}

/// `c` moved towards the text colour until small text in it reads on a panel of glass, a card on it included.
pub(crate) fn readable(c: u32) -> u32 {
    if !style().glass() {
        return c;
    }
    let light = style().light();
    let [dark, bright] = crate::liquid::PANEL;
    let v = if light { bright.0 } else { dark.1 + 0.06 };
    let ground = luminance((v * 255.0) as u32 * 0x01_0101);
    let ok = |c: u32| {
        let l = luminance(c);
        (l.max(ground) + 0.05) / (l.min(ground) + 0.05) >= 4.5
    };
    (0..=20).map(|k| mix(c, pal().text, k as f32 / 20.0)).find(|&c| ok(c)).unwrap_or(pal().text)
}

/// The accent as the colour of small text.
pub(crate) fn accent_ink() -> u32 {
    readable(pal().accent)
}

/// Text on a fill in the accent.
pub(super) fn over_accent() -> u32 {
    if style().glass() { on_accent() } else { pal().bg }
}

/// A pane of frosted glass over a finished picture (`bits`: `w` x `h` pixels): what is under `rc` blurred and darkened,
/// its edge catching the light. `rad`: the corners' radius. For a menu inside a panel.
pub(crate) unsafe fn frost(bits: *mut u32, w: i32, h: i32, rc: RECT, rad: i32) {
    const S: i32 = 4; // blurred at a quarter of the size
    let rc = RECT { left: rc.left.max(0), top: rc.top.max(0), right: rc.right.min(w), bottom: rc.bottom.min(h) };
    let (pw, ph) = (rc.right - rc.left, rc.bottom - rc.top);
    if bits.is_null() || pw <= 0 || ph <= 0 {
        return;
    }
    let px = std::slice::from_raw_parts_mut(bits, (w * h) as usize);
    let (sw, sh) = ((pw + S - 1) / S, (ph + S - 1) / S);
    let mut small: Vec<[f32; 3]> = Vec::with_capacity((sw * sh) as usize);
    for y in 0..sh {
        for x in 0..sw {
            let mut sum = [0.0; 3];
            for (i, j) in [(1, 1), (3, 1), (1, 3), (3, 3)] {
                let at = px[((rc.top + (y * S + j).min(ph - 1)) * w + rc.left + (x * S + i).min(pw - 1)) as usize];
                (0..3).for_each(|c| sum[c] += (at >> (8 * c) & 255) as f32 / 4.0);
            }
            small.push(sum);
        }
    }
    let reach = (sc(12) / S).max(1);
    for _ in 0..2 {
        small = soften(&small, sw, sh, reach, true);
        small = soften(&small, sw, sh, reach, false);
    }
    let light = style().light();
    let (veil, keep) = if light { (246.0, 0.2) } else { (30.0, 0.3) };
    let shade = if light { 0.10 } else { 0.32 };
    let out = |x: f32, y: f32, grow: f32| {
        // how far outside the rounded pane a point is, px
        let (hx, hy, r) = (pw as f32 / 2.0, ph as f32 / 2.0, rad as f32);
        let (dx, dy) = ((x - hx).abs() - hx + r - grow, (y - hy).abs() - hy + r - grow);
        dx.max(0.0).hypot(dy.max(0.0)) + dx.max(dy).min(0.0) - r
    };
    let cast = sc(16);
    for y in (rc.top - cast).max(0)..(rc.bottom + cast).min(h) {
        for x in (rc.left - cast).max(0)..(rc.right + cast).min(w) {
            let (fx, fy) = ((x - rc.left) as f32 + 0.5, (y - rc.top) as f32 + 0.5);
            let d = out(fx, fy, 0.0);
            let at = &mut px[(y * w + x) as usize];
            let was = [0, 8, 16].map(|s| (*at >> s & 255) as f32);
            let mut now = was;
            if d > -1.0 {
                // its shadow on Start, a little lower than itself
                let far = (out(fx, fy - sc(4) as f32, 0.0) / cast as f32).clamp(0.0, 1.0);
                let a = shade * (1.0 - far) * (1.0 - far);
                now = was.map(|v| v * (1.0 - a));
            }
            let cover = (0.5 - d).clamp(0.0, 1.0);
            if cover > 0.0 {
                let glass = sample(&small, sw, sh, fx / S as f32 - 0.5, fy / S as f32 - 0.5);
                // a hairline of light along the edge, brightest at the top
                let rim = (1.0 - (d + 1.0).abs()).clamp(0.0, 1.0) * if light { 0.0 } else { 0.10 + 0.12 * (1.0 - fy / ph as f32) };
                for c in 0..3 {
                    let v = veil * (1.0 - keep) + glass[c] * keep;
                    now[c] += (v + (255.0 - v) * rim - now[c]) * cover;
                }
            }
            if now != was {
                *at = 0xFF00_0000 | (now[0].round() as u32) | (now[1].round() as u32) << 8 | (now[2].round() as u32) << 16;
            }
        }
    }
}

/// A running mean over `2 * reach + 1` pixels along the rows or the columns.
fn soften(px: &[[f32; 3]], w: i32, h: i32, reach: i32, rows: bool) -> Vec<[f32; 3]> {
    let (long, lines) = if rows { (w, h) } else { (h, w) };
    let at = |line: i32, i: i32| if rows { (line * w + i) as usize } else { (i * w + line) as usize };
    let mut out = vec![[0.0; 3]; px.len()];
    for line in 0..lines {
        let get = |i: i32| px[at(line, i.clamp(0, long - 1))];
        let mut sum = [0.0; 3];
        (-reach..=reach).for_each(|i| (0..3).for_each(|c| sum[c] += get(i)[c]));
        for i in 0..long {
            out[at(line, i)] = sum.map(|v| v / (2 * reach + 1) as f32);
            (0..3).for_each(|c| sum[c] += get(i + reach + 1)[c] - get(i - reach)[c]);
        }
    }
    out
}

/// The colour between the pixels at `x`, `y`.
fn sample(px: &[[f32; 3]], w: i32, h: i32, x: f32, y: f32) -> [f32; 3] {
    let get = |x: i32, y: i32| px[(y.clamp(0, h - 1) * w + x.clamp(0, w - 1)) as usize];
    let (x0, y0) = (x.floor(), y.floor());
    let (tx, ty, x0, y0) = (x - x0, y - y0, x0 as i32, y0 as i32);
    let (a, b, c, d) = (get(x0, y0), get(x0 + 1, y0), get(x0, y0 + 1), get(x0 + 1, y0 + 1));
    std::array::from_fn(|i| (a[i] * (1.0 - tx) + b[i] * tx) * (1.0 - ty) + (c[i] * (1.0 - tx) + d[i] * tx) * ty)
}

/// Corner radius of a panel of glass: menus are tighter, like a Mac's.
pub(in crate::fly) fn glass_radius(k: Kind) -> i32 {
    match k {
        Kind::Menu => sc(12),
        Kind::Quick => sc(28), // rounder: what is in it is capsules and circles
        _ => sc(20),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_veil_gives_the_colour_it_was_made_for() {
        for (from, to) in [(rgb(30, 30, 32), rgb(60, 60, 62)), (rgb(240, 240, 244), rgb(200, 204, 210)), (rgb(43, 43, 45), rgb(70, 48, 47)), (rgb(255, 11, 17), rgb(252, 69, 75))] {
            let (c, a) = veil(from, to);
            let got = mix(from, c, a);
            for i in 0..3 {
                let part = |c: u32| (c >> (8 * i) & 255) as i32;
                assert!((part(got) - part(to)).abs() <= 2, "{from:06x} to {to:06x}: {got:06x}");
            }
        }
        assert_eq!(veil(rgb(30, 30, 32), rgb(30, 30, 32)).1, 0.0);
    }

    #[test]
    fn any_accent_reads_on_the_glass() {
        winrust_common::style::set_own_style(winrust_common::style::OwnStyle::Fixed(winrust_common::style::Style::Mac));
        for c in [rgb(255, 11, 17), rgb(10, 132, 255), rgb(0, 0, 128), rgb(90, 0, 120), rgb(20, 90, 20)] {
            let v = crate::liquid::PANEL[0].1 + 0.06;
            let (a, b) = (luminance(readable(c)), luminance((v * 255.0) as u32 * 0x01_0101));
            if !style().light() {
                assert!((a.max(b) + 0.05) / (a.min(b) + 0.05) >= 4.5, "{c:06x}");
            }
        }
    }

    #[test]
    fn a_frosted_pane_keeps_to_its_place_and_text_reads_on_it() {
        winrust_common::style::set_own_style(winrust_common::style::OwnStyle::Fixed(winrust_common::style::Style::Mac));
        let (w, h) = (200, 160);
        // Start behind it, black and white in stripes
        let start: Vec<u32> = (0..w * h).map(|i| if i % w / 20 % 2 == 0 { 0xFFFF_FFFF } else { 0xFF00_0000 }).collect();
        let mut px = start.clone();
        let rc = RECT { left: 60, top: 50, right: 140, bottom: 110 };
        unsafe { frost(px.as_mut_ptr(), w, h, rc, 12) };
        assert_eq!(px[0], start[0]);
        assert_eq!(px[(h * w - 1) as usize], start[(h * w - 1) as usize]);
        for x in rc.left + 14..rc.right - 14 {
            let (a, b) = (luminance(pal().text), luminance(px[(80 * w + x) as usize] & 0xFF_FFFF));
            assert!((a.max(b) + 0.05) / (a.min(b) + 0.05) >= 7.0, "at {x}");
        }
        unsafe { frost(px.as_mut_ptr(), w, h, RECT { left: 190, top: 150, right: 260, bottom: 300 }, 12) }; // partly outside
    }
}
