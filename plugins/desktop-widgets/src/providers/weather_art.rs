//! Multi-tone Weather vectors: a glowing amber sun, layered clouds, and crescent moon with stars at night.
//! The same shapes serve the large hero icon, the hourly strip and the daily forecast rows.

use windows_sys::Win32::Graphics::GdiPlus::GpGraphics;
use winrust_common::style;
use crate::gfx;
use crate::icons;
use crate::theme::{moon_color, to_argb, Theme, Ui};

fn amber(th: &Theme) -> u32 {
    style::mix(th.warn, 0x0000_8CFF, 0.32)
}

fn cloud_back(th: &Theme, dark: bool) -> u32 {
    to_argb(style::mix(th.text, th.bg, if dark { 0.48 } else { 0.32 }), 0.78)
}

fn cloud_front(th: &Theme, dark: bool) -> u32 {
    let c = if dark { style::mix(th.text, th.bg, 0.28) } else { style::mix(th.text, th.accent, 0.06) };
    to_argb(c, 0.96)
}

unsafe fn glow_sun(g: *mut GpGraphics, th: &Theme, cx: f32, cy: f32, r: f32, hero: bool) {
    unsafe {
        let a = amber(th);
        if hero {
            gfx::fill_circle(g, cx, cy, r * 1.12, to_argb(a, 0.10));
            gfx::fill_circle(g, cx, cy, r * 0.92, to_argb(a, 0.16));
        }
        icons::sun(g, cx, cy, r * 0.86, to_argb(a, 0.98));
        if hero {
            gfx::fill_circle(g, cx - r * 0.12, cy - r * 0.14, r * 0.15, to_argb(0x00FF_FFFF, 0.36));
        }
    }
}

unsafe fn star(g: *mut GpGraphics, cx: f32, cy: f32, r: f32, color: u32) {
    unsafe {
        let q = r * 0.28;
        let pts = [
            (cx, cy - r), (cx + q, cy - q), (cx + r, cy), (cx + q, cy + q),
            (cx, cy + r), (cx - q, cy + q), (cx - r, cy), (cx - q, cy - q),
        ];
        gfx::poly(g, &pts, color);
    }
}

unsafe fn moon_stars(g: *mut GpGraphics, th: &Theme, cx: f32, cy: f32, r: f32, hero: bool) {
    unsafe {
        let mc = moon_color(th);
        if hero {
            gfx::fill_circle(g, cx + r * 0.14, cy - r * 0.12, r * 0.78, to_argb(mc, 0.10));
        }
        icons::moon(g, cx + r * 0.14, cy - r * 0.10, r * 0.64, to_argb(mc, 0.97));
        if hero {
            let sc = to_argb(style::mix(th.warn, 0x00FF_FFFF, 0.25), 0.94);
            let s = (r * 0.12).max(1.2);
            star(g, cx - r * 0.48, cy - r * 0.36, s, sc);
            star(g, cx + r * 0.62, cy + r * 0.30, s * 0.72, sc);
            gfx::fill_circle(g, cx - r * 0.18, cy + r * 0.50, (r * 0.05).max(0.8), to_argb(mc, 0.78));
        }
    }
}

unsafe fn clouds(g: *mut GpGraphics, th: &Theme, cx: f32, cy: f32, r: f32, dark: bool, hero: bool) {
    unsafe {
        icons::cloud_pair(g, cx, cy, r, cloud_front(th, dark), cloud_back(th, dark));
        if hero {
            gfx::fill_circle(g, cx - r * 0.08, cy - r * 0.17, r * 0.20, to_argb(0x00FF_FFFF, 0.16));
        }
    }
}

unsafe fn drops(g: *mut GpGraphics, cx: f32, cy: f32, r: f32, color: u32, count: usize, len: f32) {
    unsafe {
        let w = (r * 0.12).max(1.1);
        for i in 0..count {
            let x = cx + (i as f32 - (count as f32 - 1.0) * 0.5) * r * 0.42;
            gfx::line(g, x + r * 0.04, cy + r * 0.48, x - r * 0.08, cy + r * (0.48 + len), color, w);
        }
    }
}

unsafe fn condition(g: *mut GpGraphics, ui: &Ui, code: u8, is_day: bool, cx: f32, cy: f32, r: f32, hero: bool) {
    unsafe {
        let th = &ui.theme;
        let accent = to_argb(th.accent, 0.95);
        let snow = to_argb(style::mix(0x00FF_FFFF, th.accent, 0.20), 0.95);
        let mist = to_argb(th.text, 0.68);
        let bolt = to_argb(amber(th), 0.98);
        match code {
            0 => if is_day { glow_sun(g, th, cx, cy, r, hero) } else { moon_stars(g, th, cx, cy, r, hero) },
            1 | 2 => {
                if is_day {
                    glow_sun(g, th, cx + r * 0.26, cy - r * 0.28, r * 0.66, hero);
                } else {
                    moon_stars(g, th, cx + r * 0.18, cy - r * 0.20, r * 0.82, hero);
                }
                clouds(g, th, cx - r * 0.10, cy + r * 0.24, r * 0.82, false, hero);
            }
            45 | 48 => {
                clouds(g, th, cx, cy - r * 0.22, r * 0.82, false, hero);
                for i in 0..3 {
                    let y = cy + r * (0.30 + i as f32 * 0.22);
                    let hw = r * if i == 1 { 0.62 } else { 0.80 };
                    gfx::line(g, cx - hw, y, cx + hw, y, mist, (r * 0.11).max(1.2));
                }
            }
            51..=57 => {
                clouds(g, th, cx, cy - r * 0.16, r * 0.86, false, hero);
                drops(g, cx, cy, r, accent, 3, 0.28);
            }
            61..=67 | 80..=82 => {
                clouds(g, th, cx, cy - r * 0.16, r * 0.86, false, hero);
                drops(g, cx, cy, r, accent, 3, 0.40);
            }
            71..=77 | 85 | 86 => {
                clouds(g, th, cx, cy - r * 0.16, r * 0.86, false, hero);
                for i in 0..3 {
                    let x = cx + (i as f32 - 1.0) * r * 0.40;
                    gfx::fill_circle(g, x, cy + r * 0.68, (r * 0.095).max(1.0), snow);
                }
            }
            95..=99 => {
                clouds(g, th, cx, cy - r * 0.22, r * 0.88, true, hero);
                icons::bolt(g, cx + r * 0.04, cy + r * 0.46, r * 0.46, bolt);
            }
            _ => {
                clouds(g, th, cx, cy, r * 0.88, false, hero);
                if !is_day {
                    moon_stars(g, th, cx + r * 0.30, cy - r * 0.28, r * 0.58, hero);
                }
            }
        }
    }
}

pub unsafe fn hero(g: *mut GpGraphics, ui: &Ui, code: u8, is_day: bool, cx: f32, cy: f32, r: f32) {
    unsafe { condition(g, ui, code, is_day, cx, cy, r, true) };
}

pub unsafe fn mini(g: *mut GpGraphics, ui: &Ui, code: u8, is_day: bool, cx: f32, cy: f32, r: f32) {
    unsafe { condition(g, ui, code, is_day, cx, cy, r, false) };
}
