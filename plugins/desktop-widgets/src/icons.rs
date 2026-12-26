//! Crisp vector glyphs drawn with GDI+ in card-local DIP coordinates. All fills are opaque so overlapping parts
//! of one glyph form a clean union.

use windows_sys::Win32::Graphics::GdiPlus::GpGraphics;
use crate::gfx;

pub unsafe fn sun(g: *mut GpGraphics, cx: f32, cy: f32, r: f32, color: u32) {
    unsafe {
        gfx::fill_circle(g, cx, cy, r * 0.46, color);
        for i in 0..8 {
            let a = (i as f32) * std::f32::consts::FRAC_PI_4;
            let (s, c) = a.sin_cos();
            gfx::line(g, cx + c * r * 0.72, cy + s * r * 0.72, cx + c * r * 0.98, cy + s * r * 0.98, color, (r * 0.17).max(1.4));
        }
    }
}

pub unsafe fn cloud(g: *mut GpGraphics, cx: f32, cy: f32, r: f32, color: u32) {
    unsafe {
        gfx::fill_circle(g, cx - r * 0.38, cy + r * 0.14, r * 0.42, color);
        gfx::fill_circle(g, cx + r * 0.08, cy - r * 0.14, r * 0.52, color);
        gfx::fill_circle(g, cx + r * 0.5, cy + r * 0.16, r * 0.36, color);
        gfx::fill_round(g, cx - r * 0.8, cy + r * 0.12, r * 1.66, r * 0.42, r * 0.21, color);
    }
}

pub unsafe fn partly(g: *mut GpGraphics, cx: f32, cy: f32, r: f32, sun_color: u32, cloud_color: u32) {
    unsafe {
        sun(g, cx + r * 0.32, cy - r * 0.34, r * 0.62, sun_color);
        cloud(g, cx - r * 0.08, cy + r * 0.22, r * 0.86, cloud_color);
    }
}

pub unsafe fn fog(g: *mut GpGraphics, cx: f32, cy: f32, r: f32, cloud_color: u32, line_color: u32) {
    unsafe {
        cloud(g, cx, cy - r * 0.26, r * 0.8, cloud_color);
        for i in 0..3 {
            let y = cy + r * (0.3 + i as f32 * 0.22);
            let w = r * if i == 1 { 1.3 } else { 1.7 };
            gfx::line(g, cx - w * 0.5, y, cx + w * 0.5, y, line_color, (r * 0.12).max(1.4));
        }
    }
}

pub unsafe fn bolt(g: *mut GpGraphics, cx: f32, cy: f32, s: f32, color: u32) {
    unsafe {
        let p = [(0.18, -1.0), (-0.56, 0.12), (-0.06, 0.12), (-0.22, 1.0), (0.58, -0.18), (0.06, -0.18)];
        let pts: Vec<(f32, f32)> = p.iter().map(|&(x, y)| (cx + x * s, cy + y * s)).collect();
        gfx::poly(g, &pts, color);
    }
}

/// A solid filled crescent: the outer arc plus the cutout arc, as one closed polygon.
pub unsafe fn moon(g: *mut GpGraphics, cx: f32, cy: f32, r: f32, color: u32) {
    unsafe {
        if r <= 0.0 || (color >> 24) == 0 {
            return;
        }
        let (dx, dy, r2) = (0.42 * r, -0.10 * r, 0.86 * r);
        let d = (dx * dx + dy * dy).sqrt();
        if d <= 0.001 || d >= r + r2 || d <= (r - r2).abs() {
            gfx::fill_circle(g, cx, cy, r, color);
            return;
        }
        let a = (r * r - r2 * r2 + d * d) / (2.0 * d);
        let h = (r * r - a * a).max(0.0).sqrt();
        let (ux, uy) = (dx / d, dy / d);
        let (bx, by) = (cx + ux * a, cy + uy * a);
        let (p1x, p1y) = (bx - uy * h, by + ux * h);
        let (p2x, p2y) = (bx + uy * h, by - ux * h);
        let a1 = (p1y - cy).atan2(p1x - cx);
        let a2 = (p2y - cy).atan2(p2x - cx);
        let mut outer = a2 - a1;
        while outer <= 0.0 {
            outer += std::f32::consts::TAU;
        }
        let b1 = (p1y - cy - dy).atan2(p1x - cx - dx);
        let b2 = (p2y - cy - dy).atan2(p2x - cx - dx);
        let mut inner = b1 - b2;
        while inner >= 0.0 {
            inner -= std::f32::consts::TAU;
        }
        const N: usize = 18;
        let mut pts: Vec<(f32, f32)> = Vec::with_capacity(36);
        for i in 0..=N {
            let ang = a1 + outer * i as f32 / N as f32;
            let (s, c) = ang.sin_cos();
            pts.push((cx + c * r, cy + s * r));
        }
        for i in 1..N {
            let ang = b2 + inner * i as f32 / N as f32;
            let (s, c) = ang.sin_cos();
            pts.push((cx + dx + c * r2, cy + dy + s * r2));
        }
        gfx::poly(g, &pts, color);
    }
}

/// Weather condition glyph chosen from a WMO weather code.
fn fade(c: u32, a: f32) -> u32 {
    let al = (((c >> 24) & 0xFF) as f32 * a.clamp(0.0, 1.0)).round() as u32;
    al << 24 | (c & 0x00FF_FFFF)
}

/// A layered cloud: a dimmer back bank and a brighter front bank.
pub unsafe fn cloud_pair(g: *mut GpGraphics, cx: f32, cy: f32, r: f32, front: u32, back: u32) {
    unsafe {
        cloud(g, cx + r * 0.20, cy - r * 0.14, r * 0.78, back);
        cloud(g, cx - r * 0.06, cy + r * 0.10, r * 0.86, front);
    }
}

pub unsafe fn partly_moon(g: *mut GpGraphics, cx: f32, cy: f32, r: f32, moon_color: u32, cloud_color: u32) {
    unsafe {
        moon(g, cx + r * 0.42, cy - r * 0.40, r * 0.62, moon_color);
        cloud(g, cx - r * 0.10, cy + r * 0.28, r * 0.82, cloud_color);
    }
}

/// Shield with a check mark for the PC Boost header badge.
pub unsafe fn shield(g: *mut GpGraphics, cx: f32, cy: f32, r: f32, color: u32) {
    unsafe {
        let w = (r * 0.15).max(1.3);
        let pts = [
            (cx, cy - r * 0.88),
            (cx + r * 0.72, cy - r * 0.56),
            (cx + r * 0.64, cy + r * 0.20),
            (cx, cy + r * 0.90),
            (cx - r * 0.64, cy + r * 0.20),
            (cx - r * 0.72, cy - r * 0.56),
            (cx, cy - r * 0.88),
        ];
        gfx::polyline(g, &pts, color, w);
        let check = [(cx - r * 0.30, cy + r * 0.02), (cx - r * 0.04, cy + r * 0.30), (cx + r * 0.38, cy - r * 0.22)];
        gfx::polyline(g, &check, color, w);
    }
}

pub unsafe fn weather(g: *mut GpGraphics, code: u8, cx: f32, cy: f32, r: f32, main: u32, sun_color: u32, accent: u32, warn: u32) {
    unsafe {
        let back = fade(main, 0.55);
        match code {
            0 => sun(g, cx, cy, r, sun_color),
            1 | 2 => partly(g, cx, cy, r, sun_color, main),
            3 => cloud_pair(g, cx, cy, r, main, back),
            45 | 48 => fog(g, cx, cy, r, main, accent),
            51..=57 => {
                cloud_pair(g, cx, cy - r * 0.14, r * 0.86, main, back);
                for i in 0..3 {
                    let x = cx + (i as f32 - 1.0) * r * 0.42;
                    gfx::line(g, x + r * 0.05, cy + r * 0.50, x - r * 0.08, cy + r * 0.78, accent, (r * 0.12).max(1.4));
                }
            }
            61..=67 | 80..=82 => {
                cloud_pair(g, cx, cy - r * 0.14, r * 0.86, main, back);
                for i in 0..3 {
                    let x = cx + (i as f32 - 1.0) * r * 0.42;
                    gfx::line(g, x + r * 0.05, cy + r * 0.50, x - r * 0.08, cy + r * 0.82, accent, (r * 0.13).max(1.5));
                }
            }
            71..=77 | 85 | 86 => {
                cloud_pair(g, cx, cy - r * 0.14, r * 0.86, main, back);
                for i in 0..3 {
                    let x = cx + (i as f32 - 1.0) * r * 0.42;
                    gfx::fill_circle(g, x, cy + r * 0.66, (r * 0.10).max(1.2), accent);
                }
            }
            95..=99 => {
                cloud_pair(g, cx, cy - r * 0.22, r * 0.88, main, back);
                bolt(g, cx + r * 0.05, cy + r * 0.44, r * 0.48, warn);
            }
            _ => cloud_pair(g, cx, cy, r, main, back),
        }
    }
}

pub unsafe fn note(g: *mut GpGraphics, cx: f32, cy: f32, s: f32, color: u32) {
    unsafe {
        // an eighth note: head, stem and flag
        gfx::fill_circle(g, cx - s * 0.3, cy + s * 0.52, s * 0.26, color);
        gfx::line(g, cx - s * 0.06, cy + s * 0.48, cx - s * 0.06, cy - s * 0.72, color, s * 0.13);
        gfx::polyline(g, &[(cx - s * 0.06, cy - s * 0.7), (cx + s * 0.36, cy - s * 0.5), (cx + s * 0.42, cy - s * 0.1)], color, s * 0.13);
    }
}

pub unsafe fn doc(g: *mut GpGraphics, cx: f32, cy: f32, r: f32, color: u32) {
    unsafe {
        // a sheet of paper with three text lines
        let w = (r * 0.17).max(1.3);
        gfx::stroke_round(g, cx - r * 0.58, cy - r * 0.78, r * 1.16, r * 1.56, r * 0.20, color, w);
        let lw = (r * 0.13).max(1.1);
        let (y0, dy) = (cy - r * 0.36, r * 0.36);
        gfx::line(g, cx - r * 0.28, y0, cx + r * 0.30, y0, color, lw);
        gfx::line(g, cx - r * 0.28, y0 + dy, cx + r * 0.30, y0 + dy, color, lw);
        gfx::line(g, cx - r * 0.28, y0 + dy * 2.0, cx + r * 0.12, y0 + dy * 2.0, color, lw);
    }
}

pub unsafe fn play(g: *mut GpGraphics, cx: f32, cy: f32, s: f32, color: u32) {
    unsafe {
        gfx::poly(g, &[(cx - s * 0.34, cy - s * 0.55), (cx + s * 0.56, cy), (cx - s * 0.34, cy + s * 0.55)], color);
    }
}

pub unsafe fn pause(g: *mut GpGraphics, cx: f32, cy: f32, s: f32, color: u32) {
    unsafe {
        gfx::fill_round(g, cx - s * 0.42, cy - s * 0.52, s * 0.28, s * 1.04, s * 0.09, color);
        gfx::fill_round(g, cx + s * 0.14, cy - s * 0.52, s * 0.28, s * 1.04, s * 0.09, color);
    }
}

pub unsafe fn prev(g: *mut GpGraphics, cx: f32, cy: f32, s: f32, color: u32) {
    unsafe {
        gfx::fill_round(g, cx - s * 0.66, cy - s * 0.52, s * 0.2, s * 1.04, s * 0.08, color);
        gfx::poly(g, &[(cx + s * 0.58, cy - s * 0.52), (cx - s * 0.36, cy), (cx + s * 0.58, cy + s * 0.52)], color);
    }
}

pub unsafe fn next(g: *mut GpGraphics, cx: f32, cy: f32, s: f32, color: u32) {
    unsafe {
        gfx::fill_round(g, cx + s * 0.46, cy - s * 0.52, s * 0.2, s * 1.04, s * 0.08, color);
        gfx::poly(g, &[(cx - s * 0.58, cy - s * 0.52), (cx + s * 0.36, cy), (cx - s * 0.58, cy + s * 0.52)], color);
    }
}

pub unsafe fn reset(g: *mut GpGraphics, cx: f32, cy: f32, r: f32, color: u32) {
    unsafe {
        gfx::arc(g, cx, cy, r * 0.72, (r * 0.22).max(1.3), color, -55.0, 295.0);
        gfx::poly(g, &[(cx + r * 0.2, cy - r * 0.98), (cx + r * 0.86, cy - r * 0.55), (cx + r * 0.1, cy - r * 0.32)], color);
    }
}

pub unsafe fn plus(g: *mut GpGraphics, cx: f32, cy: f32, r: f32, color: u32) {
    unsafe {
        let w = (r * 0.30).max(1.5);
        gfx::line(g, cx - r * 0.72, cy, cx + r * 0.72, cy, color, w);
        gfx::line(g, cx, cy - r * 0.72, cx, cy + r * 0.72, color, w);
    }
}

pub unsafe fn clock(g: *mut GpGraphics, cx: f32, cy: f32, r: f32, color: u32) {
    unsafe {
        let w = (r * 0.15).max(1.4);
        gfx::stroke_circle(g, cx, cy, r * 0.84, w, color);
        gfx::line(g, cx, cy, cx, cy - r * 0.46, color, w);
        gfx::line(g, cx, cy, cx + r * 0.38, cy + r * 0.12, color, w);
    }
}

pub unsafe fn code(g: *mut GpGraphics, cx: f32, cy: f32, r: f32, color: u32) {
    unsafe {
        let w = (r * 0.17).max(1.4);
        gfx::polyline(g, &[(cx - r * 0.18, cy - r * 0.48), (cx - r * 0.66, cy), (cx - r * 0.18, cy + r * 0.48)], color, w);
        gfx::polyline(g, &[(cx + r * 0.18, cy - r * 0.48), (cx + r * 0.66, cy), (cx + r * 0.18, cy + r * 0.48)], color, w);
        gfx::line(g, cx + r * 0.12, cy - r * 0.62, cx - r * 0.12, cy + r * 0.62, color, w);
    }
}

pub unsafe fn drive(g: *mut GpGraphics, cx: f32, cy: f32, r: f32, color: u32) {
    unsafe {
        gfx::stroke_round(g, cx - r * 0.78, cy - r * 0.42, r * 1.56, r * 0.84, r * 0.18, color, (r * 0.16).max(1.4));
        gfx::fill_circle(g, cx + r * 0.38, cy, (r * 0.10).max(1.0), color);
    }
}

#[allow(dead_code)]
pub unsafe fn lock(g: *mut GpGraphics, cx: f32, cy: f32, r: f32, color: u32) {
    unsafe {
        let w = (r * 0.17).max(1.4);
        gfx::arc(g, cx, cy - r * 0.16, r * 0.40, w, color, 180.0, 180.0);
        gfx::fill_round(g, cx - r * 0.66, cy - r * 0.10, r * 1.32, r * 0.92, r * 0.24, color);
    }
}


