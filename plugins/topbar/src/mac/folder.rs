//! A group of apps as one icon: a small plate of glass with up to nine of them on it, as on a phone's home screen.
use super::*;

pub(crate) const SHOWN: usize = 9;

/// Where `n` little icons go on a plate `s` large: left, top and size of each. Up to four are larger, two in a row.
pub(crate) fn cells(s: f32, n: usize) -> impl Iterator<Item = [f32; 3]> {
    let across = if n > 4 { 3 } else { 2 };
    let (edge, gap) = (s * 0.13, s * 0.06);
    let q = (s - 2.0 * edge - gap * (across - 1) as f32) / across as f32;
    (0..n.min(SHOWN)).map(move |i| [edge + (i % across) as f32 * (q + gap), edge + (i / across) as f32 * (q + gap), q])
}

/// The plate itself, `s` large at `x`, `y`: what to fill, with which corners, colour and opacity.
pub(crate) fn plate([x, y, s]: [f32; 3], lit: f32) -> [([f32; 4], f32, u32, f32); 2] {
    let (rad, e) = (s * 0.24, (s / 40.0).max(1.0));
    let (c, a) = if style().light() { (rgb(20, 24, 34), 0.10 + 0.08 * lit) } else { (rgb(255, 255, 255), 0.17 + 0.10 * lit) };
    // the light its upper edge catches ends where the corners turn
    [([x, y, s, s], rad, c, a), ([x + rad, y, s - 2.0 * rad, e], 0.0, rgb(255, 255, 255), 0.22)]
}

/// Draws the group whose apps have these `icons` (null: on its way).
pub(crate) unsafe fn tile(dc: HDC, at: [f32; 3], lit: f32, icons: &[HICON]) {
    let ([x, y, s], (c, a)) = (at, (rgb(255, 255, 255), if style().light() { 0.45 } else { 0.14 }));
    if !liquid::lens(dc, [x, y, s, s], s * 0.24, c, a, 0.25 + 0.75 * lit) {
        for ([x, y, w, h], rad, c, a) in plate(at, lit) {
            fill_round(dc, x, y, w, h, rad, c, a);
        }
    }
    for (&ic, [x, y, s]) in icons.iter().zip(cells(at[2], icons.len())) {
        if !ic.is_null() {
            draw_icon(dc, ic, at[0] + x, at[1] + y, s, 0.0);
        }
    }
}

#[test]
fn nine_little_icons_stay_on_their_plate_apart_from_each_other() {
    for (s, n) in [16.0, 38.0, 48.0, 66.0].into_iter().flat_map(|s| (0..12).map(move |n| (s, n))) {
        let c: Vec<_> = cells(s, n).collect();
        assert_eq!(c.len(), n.min(SHOWN));
        for (i, a) in c.iter().enumerate() {
            assert!(a[0] >= s * 0.1 && a[1] >= s * 0.1 && a[0] + a[2] <= s * 0.9 && a[1] + a[2] <= s * 0.9);
            assert!(c[..i].iter().all(|b| a[0] >= b[0] + b[2] || b[0] >= a[0] + a[2] || a[1] >= b[1] + b[2] || b[1] >= a[1] + a[2]));
        }
    }
}
