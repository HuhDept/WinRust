//! Prayer-specific vector art: warm amber / fresh emerald accents, the horizon prayer glyph and the gradient
//! progress bar with its current-time marker.

use windows_sys::Win32::Graphics::GdiPlus::GpGraphics;
use winrust_common::style;
use crate::chrome;
use crate::gfx;
use crate::icons;
use crate::theme::{ensure_contrast, readable_on, to_argb, Theme, Ui};

/// Warm gold `#F5B942`, fresh emerald `#34D399` and soft coral `#FF9A76` as COLORREF.
const AMBER: u32 = 0x0042_B9F5;
const EMERALD: u32 = 0x0099_D334;
const CORAL: u32 = 0x0076_9AFF;

/// Readable amber on the active card: lightened or darkened automatically to >= 4.5:1.
pub fn amber(th: &Theme) -> u32 {
    readable_on(th, AMBER)
}

/// Readable emerald on the active card: lightened or darkened automatically to >= 4.5:1.
pub fn emerald(th: &Theme) -> u32 {
    readable_on(th, EMERALD)
}

pub fn coral(th: &Theme) -> u32 {
    style::mix(CORAL, 0, if th.light { 0.22 } else { 0.0 })
}

/// Ink placed on a solid emerald fill, guaranteed >= 4.5:1 against the fill.
pub fn emerald_ink(th: &Theme) -> u32 {
    ensure_contrast(if th.light { style::rgb(255, 255, 255) } else { style::rgb(11, 20, 15) }, emerald(th), 4.5)
}

/// Compact emerald horizon icon: rising sun (Fajr/Sunrise), high sun (Dhuhr/Asr), setting sun with a down arrow
/// (Maghrib), or a crescent moon (Isha).
pub unsafe fn prayer_icon(g: *mut GpGraphics, idx: usize, cx: f32, cy: f32, r: f32, color: u32) {
    unsafe {
        let lw = (r * 0.12).max(1.3);
        let horizon = cy + r * 0.60;
        match idx {
            0 | 1 => {
                let sy = cy - r * 0.02;
                gfx::fill_circle(g, cx, sy, r * 0.28, color);
                for i in 0..5 {
                    let a = (-160.0 + i as f32 * 35.0).to_radians();
                    let (s, c) = a.sin_cos();
                    gfx::line(g, cx + c * r * 0.46, sy + s * r * 0.46, cx + c * r * 0.68, sy + s * r * 0.68, color, lw);
                }
                gfx::line(g, cx - r * 0.95, horizon, cx + r * 0.95, horizon, color, lw * 1.15);
            }
            2 | 3 => {
                let sy = cy - r * if idx == 2 { 0.24 } else { 0.18 };
                gfx::fill_circle(g, cx, sy, r * 0.30, color);
                for i in 0..8 {
                    let a = i as f32 * std::f32::consts::FRAC_PI_4;
                    let (s, c) = a.sin_cos();
                    gfx::line(g, cx + c * r * 0.46, sy + s * r * 0.46, cx + c * r * 0.64, sy + s * r * 0.64, color, lw);
                }
                gfx::line(g, cx - r * 0.95, horizon, cx + r * 0.95, horizon, color, lw * 1.15);
            }
            4 => {
                let sy = cy + r * 0.24;
                gfx::fill_circle(g, cx, sy, r * 0.28, color);
                for i in 0..3 {
                    let a = (-150.0 + i as f32 * 60.0).to_radians();
                    let (s, c) = a.sin_cos();
                    gfx::line(g, cx + c * r * 0.44, sy + s * r * 0.44, cx + c * r * 0.62, sy + s * r * 0.62, color, lw);
                }
                gfx::line(g, cx - r * 0.95, horizon, cx + r * 0.95, horizon, color, lw * 1.15);
                let (y0, y1) = (horizon + r * 0.10, horizon + r * 0.36);
                gfx::line(g, cx, y0, cx, y1, color, lw);
                gfx::polyline(g, &[(cx - r * 0.18, y1 - r * 0.14), (cx, y1), (cx + r * 0.18, y1 - r * 0.14)], color, lw);
            }
            _ => {
                gfx::line(g, cx - r * 0.95, horizon, cx + r * 0.95, horizon, color, lw * 1.15);
                icons::moon(g, cx, cy - r * 0.14, r * 0.48, color);
            }
        }
    }
}

/// Full-width rounded track filled with a coral-to-emerald gradient up to `frac`, plus a glowing ring thumb.
pub unsafe fn progress_bar(g: *mut GpGraphics, ui: &Ui, x: f32, y: f32, w: f32, h: f32, frac: f32) {
    let th = &ui.theme;
    let r = h * 0.5;
    let f = frac.clamp(0.0, 1.0);
    let fw = w * f;
    unsafe {
        gfx::fill_round(g, x, y, w, h, r, th.track);
        if fw > 0.5 {
            let draw_w = fw.max(h).min(w);
            let (c0, c1) = (to_argb(coral(th), 0.96), to_argb(emerald(th), 0.98));
            chrome::hgrad_round(g, x, y, draw_w, h, r, c0, c1);
        }
        let mx = (x + fw).clamp(x + h * 0.5, x + w - h * 0.5);
        let cy = y + h * 0.5;
        let em = emerald(th);
        gfx::fill_circle(g, mx, cy, 6.4, to_argb(em, 0.16));
        gfx::fill_circle(g, mx, cy, 4.0, to_argb(em, 0.98));
        gfx::stroke_circle(g, mx, cy, 4.0, 1.3, gfx::argb(0xFFFFFF, 0.94));
    }
}
