//! Smooth solar arc for the large Prayer card: horizon baseline, emerald completed curve with soft fade fill,
//! glowing current-time dot, dashed remaining curve and evenly spaced compact prayer labels along the axis.

use windows_sys::Win32::Graphics::GdiPlus::GpGraphics;
use winrust_common::style;
use super::{prayer_art, prayer_fmt};
use crate::gfx;
use crate::text::{Texts, CENTER};
use crate::theme::{to_argb, Ui, SEC, TEXT};

/// Draws the solar arc in the card band from `x` to `x + w`, resting on `base_y`, peaking `height` above it.
pub unsafe fn draw(g: *mut GpGraphics, ui: &Ui, t: &mut Texts, times: &[f64; 6], now_h: f64, x: f32, base_y: f32, w: f32, height: f32) {
    let th = &ui.theme;
    let em = prayer_art::emerald(th);
    let noon_pos = prayer_fmt::day_pos(times, times[2]);
    let cur_pos = prayer_fmt::day_pos(times, now_h);
    let night = prayer_fmt::night_progress(times, now_h);
    let point = |pos: f32| -> (f32, f32) {
        let h = prayer_fmt::arc_height(pos, noon_pos);
        (x + w * pos, base_y - height * h)
    };
    let muted = to_argb(th.text, if th.light { 0.34 } else { 0.38 });
    unsafe {
        gfx::line(g, x, base_y, x + w, base_y, to_argb(th.text, if th.light { 0.16 } else { 0.20 }), 1.0);
        if let Some(np) = night {
            // after Isha the whole daytime arc is past: keep it muted and dashed, and let the dot rest
            // near Fajr (the next prayer) as the night advances.
            dashed(g, &point, 0.0, 1.0, muted, 1.4);
            let dot_x = x + w * 0.05 * (1.0 - np);
            glow_dot(g, dot_x, base_y, em);
        } else {
            // soft vertical green fade under the completed part of the curve
            if cur_pos > 0.002 {
                let steps = ((cur_pos * 72.0).ceil() as usize).max(2);
                let mut fill: Vec<(f32, f32)> = Vec::with_capacity(steps + 4);
                fill.push((x, base_y));
                for i in 0..=steps {
                    let pos = cur_pos * i as f32 / steps as f32;
                    fill.push(point(pos));
                }
                fill.push((x + w * cur_pos, base_y));
                gfx::poly_grad(g, &fill, base_y - height, base_y, to_argb(em, 0.30), to_argb(em, 0.02));
            }
            // completed portion: solid emerald line
            if cur_pos > 0.003 {
                let steps = ((cur_pos * 72.0).ceil() as usize).max(2);
                let pts: Vec<(f32, f32)> = (0..=steps).map(|i| point(cur_pos * i as f32 / steps as f32)).collect();
                gfx::polyline(g, &pts, to_argb(em, 0.96), 2.2);
            }
            // remaining portion: subtle dashed muted curve
            dashed(g, &point, cur_pos, 1.0, muted, 1.4);
            // glowing emerald current-time dot directly on the curve
            let (cx, cy) = point(cur_pos);
            glow_dot(g, cx, cy, em);
        }
    }
    write_labels(ui, t, x, w, base_y + 8.0);
}

unsafe fn dashed(g: *mut GpGraphics, point: &impl Fn(f32) -> (f32, f32), from: f32, to: f32, color: u32, width: f32) {
    let span = to - from;
    if span <= 0.001 {
        return;
    }
    let dashes = 44usize;
    let mut i = 0usize;
    while i + 1 < dashes {
        let p0 = from + span * i as f32 / dashes as f32;
        let p1 = from + span * (i + 1) as f32 / dashes as f32;
        let (a, b) = (point(p0), point(p1));
        unsafe { gfx::line(g, a.0, a.1, b.0, b.1, color, width) };
        i += 2;
    }
}

unsafe fn glow_dot(g: *mut GpGraphics, cx: f32, cy: f32, em: u32) {
    unsafe {
        gfx::fill_circle(g, cx, cy, 7.2, to_argb(em, 0.14));
        gfx::fill_circle(g, cx, cy, 4.6, to_argb(em, 0.24));
        gfx::fill_circle(g, cx, cy, 2.8, to_argb(em, 0.98));
        gfx::fill_circle(g, cx, cy, 1.1, to_argb(style::mix(em, 0xFFFFFF, 0.45), 0.92));
    }
}

fn write_labels(ui: &Ui, t: &mut Texts, x: f32, w: f32, y: f32) {
    let th = &ui.theme;
    let codes = prayer_fmt::codes();
    let xs = prayer_fmt::axis_label_xs(x, w);
    let col_w = w / 5.0;
    for (k, &idx) in prayer_fmt::FIVE_IDX.iter().enumerate() {
        t.add(ui, codes[idx], TEXT, 600, 10.5, (xs[k] - col_w * 0.5, y, col_w, 14.0), th.text, CENTER, SEC);
    }
}
