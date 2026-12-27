//! Optical Oxid Liquid Glass renderer (exact port of WinRust rust-glass math).

use crate::glass_math::{bevel, lerp, sample_bg, sd_squircle, smoothstep, vibrance};
use crate::theme::{DeskTheme, Rgb};
use crate::wallpaper::WallpaperPyramid;

#[derive(Clone, Copy, Debug)]
pub struct GlassTint {
    pub top: [f32; 3],
    pub bot: [f32; 3],
    pub alpha: f32,
    pub follow: f32,
}

impl GlassTint {
    pub fn from_rgb(top: Rgb, bot: Rgb, alpha: f32, follow: f32) -> Self {
        Self {
            top: [top.r as f32 / 255.0, top.g as f32 / 255.0, top.b as f32 / 255.0],
            bot: [bot.r as f32 / 255.0, bot.g as f32 / 255.0, bot.b as f32 / 255.0],
            alpha,
            follow,
        }
    }
}

pub struct GlassParams<'a> {
    pub logical_x: f64,
    pub logical_y: f64,
    pub logical_w: f64,
    pub logical_h: f64,
    pub dpi: f64,
    pub theme: &'a DeskTheme,
    pub is_panel: bool,
    pub color_tint: Option<GlassTint>,
    pub edit_highlight: bool,
}

pub fn render_glass(pyr: &WallpaperPyramid, p: &GlassParams<'_>, pw: usize, ph: usize, out: &mut [u8]) {
    if pw < 2 || ph < 2 || out.len() < pw * ph * 4 {
        return;
    }

    let real_dpi = p.dpi.max(1.0) as f32;
    let ppp = (pw as f32 / p.logical_w.max(1.0) as f32).max(0.5);
    let coord_ratio = real_dpi / ppp;
    let origin_x = (p.logical_x as f32 * real_dpi) - pyr.vx as f32;
    let origin_y = (p.logical_y as f32 * real_dpi) - pyr.vy as f32;

    let min_half_pt = (p.logical_w.min(p.logical_h) as f32) * 0.5;
    let r_pt = p.theme.corner_radius.min(min_half_pt);
    let want = r_pt * 1.35;
    let k_corner = ((min_half_pt - r_pt).max(0.0) / (want - r_pt).max(0.01)).clamp(0.0, 1.0);
    let sq_rad_pt = lerp(r_pt, want, k_corner).max(0.01);
    let sq_power = lerp(2.0, 2.83, k_corner);
    let inv_sq_power = 1.0 / sq_power;

    let (cx, cy) = (pw as f32 * 0.5, ph as f32 * 0.5);
    let (half_x, half_y) = (cx - 0.75, cy - 0.75);
    let min_half_px = half_x.min(half_y);
    let rad_px = (sq_rad_pt * ppp).min(min_half_px);
    let (inner_x, inner_y) = (half_x - rad_px, half_y - rad_px);

    let k_clarity = p.theme.clarity as f32 / 100.0;
    let t_mix = k_clarity * 0.85;
    let setting = p.theme.tint as f32 / 100.0;
    let frost = ((setting - 0.35) / 0.65).max(0.0);
    let clear = ((0.35 - setting) / 0.35).max(0.0);
    let liquid = p.theme.liquid;
    let dark = if p.theme.is_light { 0.0_f32 } else { 1.0_f32 };

    let (refr_pt, depth_pt, out_refr_pt, out_depth_pt, disp, base_blur, l_lo, l_hi, d_lo, d_hi, sat, rim, rim_w_pt, rim_base, dark_edge, light_spill, in_glow, in_shadow) =
        if p.is_panel {
            (
                if liquid { 26.0 } else { 0.0 }, 20.0, if liquid { 3.5 } else { 0.0 }, 4.5,
                if liquid { 0.12 } else { 0.0 }, 10.0 * (1.30 - 0.65 * k_clarity),
                0.68, 1.0, 0.08, 0.42, 1.45, 0.72, 0.85, 0.30, 0.22,
                if liquid { 0.18 } else { 0.0 }, 0.10, 0.05,
            )
        } else {
            (
                if liquid { lerp(18.0, 26.0, t_mix) } else { 0.0 }, lerp(13.0, 18.0, t_mix),
                if liquid { lerp(3.2, 4.4, t_mix) } else { 0.0 }, 4.0,
                if liquid { lerp(0.14, 0.26, t_mix) } else { 0.0 }, lerp(3.8, 0.30, t_mix),
                lerp(0.54, 0.10, t_mix), 1.0, lerp(0.045, 0.020, t_mix), lerp(0.66, 0.95, t_mix * 0.72),
                lerp(1.48, 1.28, t_mix), if liquid { lerp(0.74, 0.86, t_mix) } else { 0.42 },
                0.78, 0.28, if liquid { 0.22 } else { 0.08 }, if liquid { 0.16 } else { 0.0 },
                if liquid { lerp(0.13, 0.10, t_mix) } else { 0.04 }, if liquid { lerp(0.05, 0.07, t_mix) } else { 0.02 },
            )
        };

    let dk = ((min_half_pt * 0.98) / depth_pt.max(0.1)).min(1.0);
    let inner_h = (depth_pt * dk * ppp).max(1.0);
    let inner_amt = refr_pt * dk.max(0.35) * real_dpi;
    let outer_h = (out_depth_pt * dk * ppp).max(0.5);
    let outer_amt = out_refr_pt * dk * real_dpi;

    let mut face_lo = lerp(l_lo, d_lo, dark);
    let mut face_hi = lerp(l_hi, d_hi, dark);
    if !p.color_tint.is_some_and(|c| c.alpha > 0.001) {
        face_lo *= 1.0 - 0.30 * clear;
        face_hi = lerp(face_hi, 1.0, 0.38 * clear);
    }
    let solid = frost * 0.72;
    face_lo = lerp(face_lo, lerp(0.95, 0.12, dark), solid);
    face_hi = lerp(face_hi, lerp(1.0, 0.22, dark), solid);

    let mut blur_px = base_blur * (1.0 + frost * 1.6) * (1.0 - 0.64 * clear) * real_dpi;
    if !liquid { blur_px = blur_px.max(2.8 * real_dpi); }

    let rim_strength = (rim * lerp(1.0, 0.76, dark)).min(1.0);
    let rim_w = (rim_w_pt * ppp).max(0.85);
    let in_glow_eff = in_glow * lerp(1.0, 0.34, dark);
    let body_span = (min_half_px * 0.42).min(13.0 * ppp).max(1.0);
    let spill_max = inner_h * 3.0;
    let accent = [p.theme.accent.r as f32 / 255.0, p.theme.accent.g as f32 / 255.0, p.theme.accent.b as f32 / 255.0];
    let inv_ph = 1.0 / (ph - 1).max(1) as f32;
    let (ct, edit_hi) = (p.color_tint, p.edit_highlight);

    let threads = std::thread::available_parallelism().map_or(4, |n| n.get().clamp(1, 8));
    let rows_per = ph.div_ceil(threads).max(1);

    std::thread::scope(|scope| {
        for (chunk_idx, chunk) in out[..pw * ph * 4].chunks_mut(rows_per * pw * 4).enumerate() {
            let y_start = chunk_idx * rows_per;
            scope.spawn(move || {
                for ry in 0..(chunk.len() / (pw * 4)) {
                    let y = y_start + ry;
                    let py = y as f32 + 0.5;
                    let dy = py - cy;
                    let qy = dy.abs() - inner_y;
                    let sy = if dy >= 0.0 { 1.0 } else { -1.0 };
                    let screen_y = origin_y + py * coord_ratio;
                    let vf = y as f32 * inv_ph;
                    let tint_rgb = ct.map(|c| [lerp(c.top[0], c.bot[0], vf), lerp(c.top[1], c.bot[1], vf), lerp(c.top[2], c.bot[2], vf)]);
                    let row = &mut chunk[ry * pw * 4..(ry + 1) * pw * 4];

                    for x in 0..pw {
                        let px = x as f32 + 0.5;
                        let dx = px - cx;
                        let qx = dx.abs() - inner_x;
                        let sx = if dx >= 0.0 { 1.0 } else { -1.0 };
                        let (d, nx, ny) = sd_squircle(qx, qy, sx, sy, rad_px, sq_power, inv_sq_power);
                        if d >= 0.72 {
                            row[x * 4..x * 4 + 4].fill(0);
                            continue;
                        }
                        let cov = if d <= -0.72 { 1.0 } else { smoothstep(0.72, -0.72, d) };
                        let depth = (-d).max(0.0);
                        let screen_x = origin_x + px * coord_ratio;

                        let (mut r, mut g, mut b) = if liquid && depth < inner_h {
                            let shift = outer_amt * bevel(depth / outer_h) - inner_amt * bevel(depth / inner_h);
                            let loc_blur = blur_px * lerp(0.42, 1.0, smoothstep(0.0, inner_h, depth));
                            let far = (-(nx * -0.45 + ny * -0.893)).max(0.0);
                            let d_eff = disp * lerp(1.0, -0.55, smoothstep(0.0, 0.5, far));
                            if (shift * d_eff).abs() > 0.28 {
                                let (rr, _, _) = sample_bg(pyr, screen_x + nx * shift * (1.0 + d_eff), screen_y + ny * shift * (1.0 + d_eff), loc_blur);
                                let (_, gg, _) = sample_bg(pyr, screen_x + nx * shift, screen_y + ny * shift, loc_blur);
                                let (_, _, bb) = sample_bg(pyr, screen_x + nx * shift * (1.0 - d_eff), screen_y + ny * shift * (1.0 - d_eff), loc_blur);
                                (rr, gg, bb)
                            } else {
                                sample_bg(pyr, screen_x + nx * shift, screen_y + ny * shift, loc_blur)
                            }
                        } else {
                            sample_bg(pyr, screen_x, screen_y, blur_px)
                        };

                        if light_spill > 0.0 && depth < spill_max {
                            let e_sp = light_spill * (1.0 - 0.45 * dark) * (-depth / (inner_h * 0.85).max(1.0)).exp();
                            if e_sp > 0.008 {
                                let dist = inner_h * coord_ratio * 0.8 + 6.0 * real_dpi;
                                let (mut sr, mut sg, mut sb) = sample_bg(pyr, screen_x + nx * dist, screen_y + ny * dist, 14.0 * real_dpi);
                                vibrance(&mut sr, &mut sg, &mut sb, 1.5);
                                r = lerp(r, sr, e_sp); g = lerp(g, sg, e_sp); b = lerp(b, sb, e_sp);
                            }
                        }

                        vibrance(&mut r, &mut g, &mut b, sat);
                        let lum = 0.299 * r + 0.587 * g + 0.114 * b;
                        let span = face_hi - face_lo;
                        r = face_lo + r * span; g = face_lo + g * span; b = face_lo + b * span;

                        if let (Some(c), Some(trgb)) = (ct, tint_rgb) {
                            let tk = 0.84 + 0.30 * lum;
                            r = lerp(r, lerp(trgb[0], trgb[0] * tk + 0.05 * lum, c.follow), c.alpha);
                            g = lerp(g, lerp(trgb[1], trgb[1] * tk + 0.05 * lum, c.follow), c.alpha);
                            b = lerp(b, lerp(trgb[2], trgb[2] * tk + 0.05 * lum, c.follow), c.alpha);
                        }

                        if depth < body_span {
                            let facing = nx * -0.45 + ny * -0.893;
                            let (near, far) = (facing.max(0.0), (-facing).max(0.0));
                            let e2 = (1.0 - smoothstep(0.0, body_span, depth)).powi(2);
                            let shk = 1.0 - in_shadow * e2 * near;
                            r *= shk; g *= shk; b *= shk;
                            let glk = in_glow_eff * e2 * far;
                            if glk > 0.001 { r = lerp(r, 1.0, glk); g = lerp(g, 1.0, glk); b = lerp(b, 1.0, glk); }
                            if depth < 3.5 * ppp && dark_edge > 0.0 {
                                let ea = (depth - 0.18 * ppp).max(0.0) / (0.40 * ppp).max(0.7);
                                let eg = (-(ea * ea)).exp();
                                if eg > 0.01 {
                                    let m = 1.0 - 0.65 * dark_edge * eg * (1.0 - 0.90 * smoothstep(0.1, 0.8, far));
                                    r *= m; g *= m; b *= m;
                                }
                            }
                            if depth < rim_w * 7.5 {
                                let la = (depth - rim_w * 0.55) / (rim_w * 0.65);
                                let profile = 0.62 * (-(la * la)).exp() + 0.38 * (-depth / (rim_w * 2.0)).exp() * (1.0 - 0.58 * dark);
                                let halo = (-depth / (1.6 * ppp).max(0.8)).exp() * (in_glow_eff * 2.0).min(0.36) * smoothstep(0.0, 0.5, far);
                                let dir = (1.0 - 0.88 * dark_edge) * near.powf(1.55) + far.powf(1.20);
                                let key = rim_base + (1.0 - rim_base) * dir.min(1.0);
                                let (mut vr, mut vg, mut vb) = (r, g, b);
                                vibrance(&mut vr, &mut vg, &mut vb, 1.4);
                                let ra = (rim_strength * (key * profile + dir * halo)).clamp(0.0, 1.0);
                                r = lerp(r, lerp(1.0, (vr * 1.5 + 0.18).min(1.0), 0.25), ra);
                                g = lerp(g, lerp(1.0, (vg * 1.5 + 0.18).min(1.0), 0.25), ra);
                                b = lerp(b, lerp(1.0, (vb * 1.5 + 0.18).min(1.0), 0.25), ra);
                            }
                            if edit_hi && depth < 3.2 * ppp {
                                let ea = (depth - 1.1 * ppp) / ppp;
                                let er = ((-(ea * ea)).exp() * 0.92).clamp(0.0, 1.0);
                                r = lerp(r, accent[0], er); g = lerp(g, accent[1], er); b = lerp(g, accent[2], er);
                            }
                        }
                        let o = x * 4;
                        row[o] = (b.clamp(0.0, 1.0) * cov * 255.0 + 0.5) as u8;
                        row[o + 1] = (g.clamp(0.0, 1.0) * cov * 255.0 + 0.5) as u8;
                        row[o + 2] = (r.clamp(0.0, 1.0) * cov * 255.0 + 0.5) as u8;
                        row[o + 3] = (cov * 255.0 + 0.5) as u8;
                    }
                }
            });
        }
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::wallpaper::MipLevel;

    #[test]
    fn corners_are_fully_transparent_and_center_is_opaque() {
        let pyr = WallpaperPyramid {
            vx: 0, vy: 0, vw: 128, vh: 128,
            levels: vec![MipLevel { w: 128, h: 128, rgb: vec![80; 128 * 128 * 3] }],
        };
        let th = DeskTheme::parse("liquid=1\ntint=21\nclarity=37\nround=37\n", "", "", false);
        let mut buf = vec![0u8; 100 * 100 * 4];
        render_glass(&pyr, &GlassParams {
            logical_x: 0.0, logical_y: 0.0, logical_w: 100.0, logical_h: 100.0,
            dpi: 1.0, theme: &th, is_panel: false, color_tint: None, edit_highlight: false,
        }, 100, 100, &mut buf);
        assert_eq!(buf[3], 0);
        assert_eq!(buf[(50 * 100 + 50) * 4 + 3], 255);
    }
}
