//! Linear-light CPU blur and mandatory 4×4 Bayer ordered dithering (16→8 bit) for Mica caches.

use crate::style::color::srgb_u8_to_linear;

const BAYER_4X4: [[u8; 4]; 4] = [
    [0, 8, 2, 10],
    [12, 4, 14, 6],
    [3, 11, 1, 9],
    [15, 7, 13, 5],
];

fn linear_to_srgb_255(c: f32) -> f32 {
    let c = c.clamp(0.0, 1.0);
    let s = if c <= 0.003_130_8 { c * 12.92 } else { 1.055 * c.powf(1.0 / 2.4) - 0.055 };
    s * 255.0
}

/// Resamples BGRA input to `(dst_w, dst_h)`, blurs in linear `f32`, and applies mandatory 4×4 Bayer
/// ordered dithering (16→8 bit) while guaranteeing opaque alpha (`a == 255`) on every pixel.
pub fn blur_and_dither_bgra_opaque(
    src_bgra: &[u8],
    src_w: u32,
    src_h: u32,
    dst_w: u16,
    dst_h: u16,
) -> Vec<u8> {
    let (dw, dh) = (dst_w as usize, dst_h as usize);
    if dw == 0 || dh == 0 {
        return Vec::new();
    }
    let mut buf = vec![[0.0f32; 3]; dw * dh];
    if src_w > 0 && src_h > 0 && src_bgra.len() >= (src_w as usize * src_h as usize * 4) {
        for y in 0..dh {
            let sy = ((y as u64 * src_h as u64) / dh as u64).min(src_h as u64 - 1) as usize;
            for x in 0..dw {
                let sx = ((x as u64 * src_w as u64) / dw as u64).min(src_w as u64 - 1) as usize;
                let off = (sy * src_w as usize + sx) * 4;
                buf[y * dw + x] = [
                    srgb_u8_to_linear(src_bgra[off]),
                    srgb_u8_to_linear(src_bgra[off + 1]),
                    srgb_u8_to_linear(src_bgra[off + 2]),
                ];
            }
        }
    }
    let mut tmp = vec![[0.0f32; 3]; dw * dh];
    let radius = 3isize;
    let span = (radius * 2 + 1) as f32;
    for _ in 0..3 {
        for y in 0..dh {
            for x in 0..dw {
                let mut acc = [0.0f32; 3];
                for dx in -radius..=radius {
                    let sx = (x as isize + dx).clamp(0, dw as isize - 1) as usize;
                    let p = buf[y * dw + sx];
                    acc[0] += p[0];
                    acc[1] += p[1];
                    acc[2] += p[2];
                }
                tmp[y * dw + x] = [acc[0] / span, acc[1] / span, acc[2] / span];
            }
        }
        for y in 0..dh {
            for x in 0..dw {
                let mut acc = [0.0f32; 3];
                for dy in -radius..=radius {
                    let sy = (y as isize + dy).clamp(0, dh as isize - 1) as usize;
                    let p = tmp[sy * dw + x];
                    acc[0] += p[0];
                    acc[1] += p[1];
                    acc[2] += p[2];
                }
                buf[y * dw + x] = [acc[0] / span, acc[1] / span, acc[2] / span];
            }
        }
    }
    let mut out = Vec::with_capacity(dw * dh * 4);
    for y in 0..dh {
        for x in 0..dw {
            let p = buf[y * dw + x];
            let dither = (BAYER_4X4[y & 3][x & 3] as f32 + 0.5) / 16.0 - 0.5;
            let q = |lin: f32| (linear_to_srgb_255(lin) + dither).round().clamp(0.0, 255.0) as u8;
            out.extend_from_slice(&[q(p[0]), q(p[1]), q(p[2]), 255]);
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blur_and_dither_guarantees_opaque_alpha_and_reduces_gradient_banding() {
        let (w, h) = (32u32, 32u32);
        let mut src = Vec::with_capacity((w * h * 4) as usize);
        for y in 0..h {
            for x in 0..w {
                let v = (40 + (x * 4) / 3 + (y / 4)) as u8;
                src.extend_from_slice(&[v, v, v, 0]);
            }
        }
        let out = blur_and_dither_bgra_opaque(&src, w, h, 32, 32);
        assert_eq!(out.len(), 32 * 32 * 4);
        assert!(out.chunks_exact(4).all(|p| p[3] == 255));
        let distinct_values: std::collections::BTreeSet<u8> = out.chunks_exact(4).map(|p| p[0]).collect();
        assert!(distinct_values.len() >= 8);
    }
}
