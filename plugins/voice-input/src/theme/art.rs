//! Premultiplied BGRA rasterizer for the Voice Input overlay.
//! Pill SDF, shadow, rim, and braided dot-scope shading adapted from Hex (MIT License):
//! https://github.com/anomalyco/hex (src/rune_hud.wgsl)

use crate::dot_scope::{
    self, COLS, PITCH, PROCESSING_BASE, PROCESSING_CORE, RECORDING_BASE, RECORDING_CORE, ROWS,
};

pub(crate) const BUTTON: i32 = 38;
pub(crate) const PILL_H: i32 = dot_scope::PILL_H as i32;
pub(crate) const PILL_W: i32 = dot_scope::RECORDING_W as i32;
pub(crate) const SHADOW_PAD: i32 = 12;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Mode {
    Idle,
    Recording,
    Processing,
}

fn sstep(e0: f32, e1: f32, x: f32) -> f32 {
    let t = ((x - e0) / (e1 - e0)).clamp(0.0, 1.0);
    t * t * (3.0 - 2.0 * t)
}

fn coverage(dist: f32, aa: f32) -> f32 {
    1.0 - sstep(-aa, aa, dist)
}

fn rounded_box(px: f32, py: f32, half_w: f32, half_h: f32, radius: f32) -> f32 {
    let qx = px.abs() - (half_w - radius);
    let qy = py.abs() - (half_h - radius);
    let ox = qx.max(0.0);
    let oy = qy.max(0.0);
    (ox * ox + oy * oy).sqrt() + qx.max(qy).min(0.0) - radius
}

fn seg_dist(px: f32, py: f32, ax: f32, ay: f32, bx: f32, by: f32) -> f32 {
    let (dx, dy) = (bx - ax, by - ay);
    let len = dx * dx + dy * dy;
    let t = if len == 0.0 {
        0.0
    } else {
        (((px - ax) * dx + (py - ay) * dy) / len).clamp(0.0, 1.0)
    };
    ((px - ax - t * dx).powi(2) + (py - ay - t * dy).powi(2)).sqrt()
}

fn mic_sdf(x: f32, y: f32) -> f32 {
    // Centered around (0, 0) for a 38x38 logical button.
    let body = seg_dist(x, y, 0.0, -5.8, 0.0, -0.4) - 2.8;
    let r = (x * x + (y + 1.0).powi(2)).sqrt();
    let cradle = if y >= -1.0 {
        (r - 5.6).abs() - 0.85
    } else {
        let left = seg_dist(x, y, -5.6, -2.5, -5.6, -1.0) - 0.85;
        let right = seg_dist(x, y, 5.6, -2.5, 5.6, -1.0) - 0.85;
        left.min(right)
    };
    let stem = seg_dist(x, y, 0.0, 4.6, 0.0, 7.6) - 0.85;
    let base = seg_dist(x, y, -3.2, 7.8, 3.2, 7.8) - 0.85;
    body.min(cradle).min(stem).min(base)
}

fn over(dst: [f32; 4], src: [f32; 4]) -> [f32; 4] {
    let a = src[3].clamp(0.0, 1.0);
    let inv = 1.0 - a;
    [
        src[0] * a + dst[0] * inv,
        src[1] * a + dst[1] * inv,
        src[2] * a + dst[2] * inv,
        a + dst[3] * inv,
    ]
}

fn pack_premul_bgra(rgba: [f32; 4]) -> u32 {
    let a = (rgba[3].clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
    let r = (rgba[0].clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
    let g = (rgba[1].clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
    let b = (rgba[2].clamp(0.0, 1.0) * 255.0 + 0.5) as u32;
    (a << 24) | (r << 16) | (g << 8) | b
}

fn mix3(a: [f32; 3], b: [f32; 3], t: f32) -> [f32; 3] {
    let t = t.clamp(0.0, 1.0);
    [
        a[0] + (b[0] - a[0]) * t,
        a[1] + (b[1] - a[1]) * t,
        a[2] + (b[2] - a[2]) * t,
    ]
}

/// Renders premultiplied 32-bit BGRA pixels for UpdateLayeredWindow.
pub(crate) fn render(
    pixel_w: i32,
    pixel_h: i32,
    scale_factor: f32,
    mode: Mode,
    pill_w: f32,
    pill_h: f32,
    frame: dot_scope::Frame,
    dots: &[[f32; 2]; COLS * ROWS],
) -> Vec<u32> {
    let scale = scale_factor.max(0.5);
    let inv_scale = 1.0 / scale;
    let aa = 0.75 * inv_scale;
    let cx = pixel_w as f32 * 0.5 * inv_scale;
    let cy = pixel_h as f32 * 0.5 * inv_scale - 1.5;

    let half_w = pill_w * 0.5;
    let half_h = pill_h * 0.5;
    let radius = if mode == Mode::Idle { 12.0 } else { half_h };

    let base_col = mix3(RECORDING_BASE, PROCESSING_BASE, frame.processing);
    let core_col = mix3(RECORDING_CORE, PROCESSING_CORE, frame.processing);
    let half_c = (COLS as f32 - 1.0) * 0.5;
    let half_r = (ROWS as f32 - 1.0) * 0.5;

    let mut out = vec![0u32; (pixel_w * pixel_h) as usize];

    for py in 0..pixel_h {
        let ly = (py as f32 + 0.5) * inv_scale - cy;
        let scanline = if py % 2 == 0 { 1.0 } else { 0.92 };

        for px in 0..pixel_w {
            let lx = (px as f32 + 0.5) * inv_scale - cx;
            let dist = rounded_box(lx, ly, half_w, half_h, radius);

            // Soft drop shadow (Hex rune_hud.wgsl formula).
            let sdist = rounded_box(lx, ly - 3.0, half_w, half_h, radius);
            let shadow_a = 0.50 * (0.5 - 0.5 * (sdist / 6.5).tanh());
            let mut acc = [0.0, 0.0, 0.0, shadow_a];

            let shape = coverage(dist, aa);
            if shape > 0.001 {
                // Dark charcoal plate.
                let plate = [17.0 / 255.0, 17.0 / 255.0, 20.0 / 255.0, 0.94 * shape];
                acc = over(acc, plate);

                // Subtle 1pt rim highlight.
                let rim = (coverage(dist, aa) - coverage(dist + 1.0, aa)).max(0.0);
                let rim_alpha = if mode == Mode::Idle { 0.12 } else { 0.11 };
                acc = over(acc, [1.0, 1.0, 1.0, rim * rim_alpha]);

                if mode == Mode::Idle {
                    let md = mic_sdf(lx, ly);
                    let mc = coverage(md, aa);
                    if mc > 0.001 {
                        acc = over(acc, [0.90, 0.88, 0.85, mc * 0.92]);
                    }
                } else {
                    // Subtle warm amber ambient glow inside the pill.
                    let gx = lx / half_w.max(1.0);
                    let gy = ly / half_h.max(1.0);
                    let gt = (gx * gx * 0.65 + gy * gy).sqrt().min(1.0);
                    let amb = 0.16 * frame.glow.min(1.0) * (1.0 - gt) * shape;
                    if amb > 0.001 {
                        acc = over(acc, [base_col[0], base_col[1], base_col[2], amb]);
                    }

                    // Nearest dot in the 43x9 braided oscilloscope grid.
                    let col_f = (lx / PITCH + half_c).round();
                    let row_f = (ly / PITCH + half_r).round();
                    if col_f >= 0.0 && col_f < COLS as f32 && row_f >= 0.0 && row_f < ROWS as f32 {
                        let col = col_f as usize;
                        let row = row_f as usize;
                        let dcx = (col_f - half_c) * PITCH;
                        let dcy = (row_f - half_r) * PITCH;
                        let mask = sstep(1.4, 4.6, -rounded_box(dcx, dcy, half_w, half_h, radius));

                        if mask > 0.001 {
                            let [power, fresh] = dots[row * COLS + col];
                            let row_falloff = 1.0 - 0.7 * sstep(0.35, 0.95, dcy.abs() / half_h.max(1.0));
                            let floor_a = 0.07 * row_falloff * frame.presence;
                            let gamma = 0.9 * (1.4 - 0.4 * fresh);
                            let alpha = (floor_a + (0.96 - floor_a) * power.powf(gamma)) * mask * scanline;

                            let size_boost = 1.0 + (0.82 + 0.18 * fresh - 1.0) * sstep(0.03, 0.2, power);
                            let dot_r = (0.25 + 0.17 * power.powf(0.6)) * size_boost * PITCH;
                            let dd = ((lx - dcx).powi(2) + (ly - dcy).powi(2)).sqrt();

                            // Phosphor halo around bright dots.
                            let halo_a = 0.18 * power * power * mask * shape * coverage(dd - dot_r * 2.1, aa * 1.5);
                            if halo_a > 0.001 {
                                acc = over(acc, [base_col[0], base_col[1], base_col[2], halo_a]);
                            }

                            // Crisp phosphor dot core.
                            let core_cov = coverage(dd - dot_r, aa);
                            if core_cov > 0.001 {
                                let hot = sstep(0.35, 0.95, power * (0.7 + 0.3 * fresh));
                                let c = mix3(base_col, core_col, hot);
                                acc = over(acc, [c[0], c[1], c[2], alpha * core_cov * shape]);
                            }
                        }
                    }
                }
            }

            out[(py * pixel_w + px) as usize] = pack_premul_bgra(acc);
        }
    }

    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn idle_and_recording_render_premultiplied_alpha() {
        let mut scope = dot_scope::Scope::new();
        let idle_frame = scope.step(1.0 / 60.0, 0.0);
        let idle = render(62, 62, 1.0, Mode::Idle, BUTTON as f32, BUTTON as f32, idle_frame, &scope.dots);
        assert_eq!(idle.len(), 62 * 62);
        // Corner should be nearly transparent (outside shadow).
        assert!((idle[0] >> 24) < 20);
        // Center should be opaque dark plate + mic.
        assert!((idle[31 * 62 + 31] >> 24) > 200);

        scope.set_phase(dot_scope::Phase::Recording);
        let mut f = idle_frame;
        for _ in 0..15 {
            f = scope.step(1.0 / 60.0, 0.8);
        }
        let rec = render(172, 60, 1.0, Mode::Recording, f.width, PILL_H as f32, f, &scope.dots);
        assert_eq!(rec.len(), 172 * 60);
        // Active recording should have warm orange pixels (R > G > B).
        let has_orange = rec.iter().any(|&px| {
            let r = (px >> 16) & 0xff;
            let g = (px >> 8) & 0xff;
            let b = px & 0xff;
            r > 160 && g > 70 && r > g && g > b + 30
        });
        assert!(has_orange, "expected glowing amber-orange phosphor dots");
    }
}
