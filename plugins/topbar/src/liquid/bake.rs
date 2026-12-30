//! From a copy of the screen to a finished glass: the piece behind it cut out for the GPU, and its answer brought back to size.

use super::capture::Area;

/// What the GPU gets for the glass `scene`: `f` pixels of the copy `px` (of `cap`) averaged into one, `lw` x `lh` of them;
/// black where it runs off the copy.
pub(super) fn backdrop(cap: Area, px: &[u32], scene: Area, size: (i32, i32), f: i32) -> Vec<u8> {
    let mut bg = Vec::new();
    backdrop_into(cap, px, scene, size, f, &mut bg);
    bg
}

/// `backdrop` in the memory of `bg`.
pub(super) fn backdrop_into(cap: Area, px: &[u32], scene: Area, (lw, lh): (i32, i32), f: i32, bg: &mut Vec<u8>) {
    let (cw, ch) = (cap.right - cap.left, cap.bottom - cap.top);
    let (ox, oy) = (scene.left - cap.left, scene.top - cap.top);
    let whole = ox >= 0 && oy >= 0 && ox + lw * f <= cw && oy + lh * f <= ch;
    if !whole { bg.clear(); }
    bg.resize((lw * lh * 4) as usize, 0);
    bg.as_chunks_mut::<4>().0.iter_mut().for_each(|p| p[3] = 255);
    if f == 1 {
        if cw <= 0 || ch <= 0 { return; }
        // past the edge of the copy (the screen's edge) its last pixel goes on
        let (a, b) = ((-ox).clamp(0, lw), (cw - ox).clamp(0, lw));
        for (ly, dst) in (0..lh).zip(bg.as_chunks_mut::<4>().0.chunks_exact_mut(lw as usize)) {
            let src = &px[((oy + ly).clamp(0, ch - 1) * cw) as usize..][..cw as usize];
            let put = |d: &mut [u8; 4], p: u32| *d = [(p >> 16) as u8, (p >> 8) as u8, p as u8, 255];
            dst[..a as usize].iter_mut().for_each(|d| put(d, src[0]));
            if a < b { dst[a as usize..b as usize].iter_mut().zip(&src[(ox + a) as usize..]).for_each(|(d, p)| put(d, *p)); }
            dst[b.max(a) as usize..].iter_mut().for_each(|d| put(d, src[cw as usize - 1]));
        }
        return;
    }
    for ly in 0..lh {
        for lx in 0..lw {
            let (mut r, mut g, mut b, mut n) = (0u32, 0u32, 0u32, 0u32);
            for sy in (0..f).map(|d| oy + ly * f + d).filter(|y| (0..ch).contains(y)) {
                for sx in (0..f).map(|d| ox + lx * f + d).filter(|x| (0..cw).contains(x)) {
                    let p = px[(sy * cw + sx) as usize];
                    (r, g, b, n) = (r + (p >> 16 & 255), g + (p >> 8 & 255), b + (p & 255), n + 1);
                }
            }
            if n > 0 {
                let o = ((ly * lw + lx) * 4) as usize;
                bg[o..o + 3].copy_from_slice(&[(r / n) as u8, (g / n) as u8, (b / n) as u8]);
            }
        }
    }
}

/// The answer `px` (rows of `lw`, with `m` px of room) as the glass, rows of `w`.
pub(super) fn one_to_one(px: &[u8], lw: i32, w: i32, m: i32, baked: &mut [u32]) {
    for (y, dst) in baked.chunks_exact_mut(w as usize).enumerate() {
        let at = ((y as i32 + m) * lw + m) as usize * 4;
        for (d, s) in dst.iter_mut().zip(px[at..at + w as usize * 4].as_chunks::<4>().0) {
            *d = 0xFF00_0000 | (s[0] as u32) << 16 | (s[1] as u32) << 8 | s[2] as u32;
        }
    }
}

/// The answer `px` (`lw` x `lh`, with `m` px of room around the glass) as the glass itself, `w` x `h`: stretched back `f`
/// times, between the four nearest.
pub(super) fn stretch(px: &[u8], (lw, lh): (i32, i32), (w, h): (i32, i32), m: i32, f: i32) -> Vec<u32> {
    let mut baked = vec![0xFF00_0000u32; (w * h) as usize];
    if f == 1 {
        one_to_one(px, lw, w, m, &mut baked);
        return baked;
    }
    // 8-bit fixed point
    let at = |v: i32, max: i32| {
        let u = (((v + m) * 2 + 1) * 256 / (2 * f) - 128).clamp(0, (max - 1) * 256);
        ((u >> 8) as usize, ((u >> 8) + 1).min(max - 1) as usize, (u & 255) as u32)
    };
    let xs: Vec<(usize, usize, u32)> = (0..w).map(|x| at(x, lw)).collect();
    for (y, dst) in baked.chunks_exact_mut(w as usize).enumerate() {
        let (y0, y1, wy) = at(y as i32, lh);
        let (r0, r1) = (&px[y0 * lw as usize * 4..(y0 + 1) * lw as usize * 4], &px[y1 * lw as usize * 4..(y1 + 1) * lw as usize * 4]);
        for (d, &(x0, x1, wx)) in dst.iter_mut().zip(&xs) {
            let ch = |c: usize| {
                let top = r0[x0 * 4 + c] as u32 * (256 - wx) + r0[x1 * 4 + c] as u32 * wx;
                let bot = r1[x0 * 4 + c] as u32 * (256 - wx) + r1[x1 * 4 + c] as u32 * wx;
                (top * (256 - wy) + bot * wy) >> 16
            };
            *d = 0xFF00_0000 | ch(0) << 16 | ch(1) << 8 | ch(2);
        }
    }
    baked
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picture_goes_there_and_back() {
        let cap = Area { left: 10, top: 20, right: 50, bottom: 60 };
        let px: Vec<u32> = (0..1600).map(|i| 0xFF00_0000 | (i * 97 % 0xFF_FFFF)).collect();
        // 4 px of room around a glass of 20 x 16 at (20, 30)
        let scene = Area { left: 16, top: 26, right: 44, bottom: 50 };
        let bg = backdrop(cap, &px, scene, (28, 24), 1);
        let back = stretch(&bg, (28, 24), (20, 16), 4, 1);
        assert!((0..16).all(|y| (0..20).all(|x| back[y * 20 + x] == px[(y + 10) * 40 + x + 10])));
        // past the copy its last pixel goes on, and there is no panic
        let bg = backdrop(cap, &px, Area { left: 0, top: 0, right: 28, bottom: 24 }, (28, 24), 1);
        let at = |x: usize, y: usize| { let i = (y * 28 + x) * 4; (bg[i] as u32) << 16 | (bg[i + 1] as u32) << 8 | bg[i + 2] as u32 | 0xFF00_0000 };
        assert_eq!((at(0, 0), at(27, 0), at(0, 23), at(27, 23)), (px[0], px[17], px[3 * 40], px[3 * 40 + 17]));
        let bg = backdrop(cap, &px, Area { left: 90, top: 90, right: 118, bottom: 114 }, (28, 24), 1);
        assert!(bg.as_chunks::<4>().0.iter().all(|p| *p == [(px[1599] >> 16) as u8, (px[1599] >> 8) as u8, px[1599] as u8, 255]));
        assert_eq!(backdrop(cap, &[0xFF10_2030; 1600], scene, (14, 12), 2)[..4], [0x10, 0x20, 0x30, 255]);
    }
}
