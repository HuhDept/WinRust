//! Weather widget renderer (99% Apple Weather layout with multi-color vector icons and range bars).

use crate::config::{DeskGridConfig, WidgetInstance};
use crate::gfx::{Align, Gfx};
use crate::grid::WidgetSize;
use crate::telemetry::TelemetrySnapshot;
use crate::theme::DeskTheme;
use windows_sys::Win32::Graphics::GdiPlus::{PointF, RectF};

pub fn draw_weather(
    g: &Gfx,
    inst: &WidgetInstance,
    cfg: &DeskGridConfig,
    theme: &DeskTheme,
    snap: &TelemetrySnapshot,
    w: f32,
    h: f32,
    s: f32,
) {
    let pad = 14.0 * s;
    let ww = &snap.weather;
    let use_f = inst.use_fahrenheit || cfg.use_fahrenheit;
    let fmt = |c: f64| -> String {
        let v = if use_f { c * 9.0 / 5.0 + 32.0 } else { c };
        format!("{:.0}\u{00B0}", v)
    };
    let fg_main = 0xFFFF_FFFF;
    let fg_sub = 0xDCFF_FFFF;
    let fg_dim = 0xA8FF_FFFF;

    if !ww.loaded {
        g.text(&ww.city, &theme.font_name, 15.0 * s, true, fg_main, RectF { X: pad, Y: h * 0.36, Width: w - pad * 2.0, Height: 22.0 * s }, Align::Center, Align::Center);
        g.text(&ww.condition, &theme.font_name, 12.0 * s, false, fg_sub, RectF { X: pad, Y: h * 0.52, Width: w - pad * 2.0, Height: 18.0 * s }, Align::Center, Align::Center);
        return;
    }

    let hl = if let Some(d0) = ww.forecast.first() {
        format!("H:{}  L:{}", fmt(d0.max_c), fmt(d0.min_c))
    } else {
        format!("Feels {}", fmt(ww.feels_c))
    };

    if inst.size == WidgetSize::Small {
        g.text(&ww.city, &theme.font_name, 14.0 * s, true, fg_main, RectF { X: pad, Y: pad, Width: w - pad * 2.0, Height: 18.0 * s }, Align::Near, Align::Center);
        g.text(&fmt(ww.temp_c), &theme.font_name, 42.0 * s, false, fg_main, RectF { X: pad - 2.0 * s, Y: pad + 18.0 * s, Width: w - pad * 2.0, Height: 48.0 * s }, Align::Near, Align::Center);
        draw_weather_icon(g, ww.code, pad, h - pad - 54.0 * s, 22.0 * s);
        g.text(&ww.condition, &theme.font_name, 11.5 * s, true, fg_main, RectF { X: pad, Y: h - pad - 30.0 * s, Width: w - pad * 2.0, Height: 16.0 * s }, Align::Near, Align::Center);
        g.text(&hl, &theme.font_name, 11.0 * s, false, fg_sub, RectF { X: pad, Y: h - pad - 15.0 * s, Width: w - pad * 2.0, Height: 15.0 * s }, Align::Near, Align::Center);
        return;
    }

    // Header (Medium & Large)
    g.text(&ww.city, &theme.font_name, 15.0 * s, true, fg_main, RectF { X: pad, Y: pad, Width: w * 0.55, Height: 20.0 * s }, Align::Near, Align::Center);
    g.text(&fmt(ww.temp_c), &theme.font_name, 42.0 * s, false, fg_main, RectF { X: pad - 2.0 * s, Y: pad + 18.0 * s, Width: w * 0.5, Height: 50.0 * s }, Align::Near, Align::Center);

    draw_weather_icon(g, ww.code, w - pad - 26.0 * s, pad + 2.0 * s, 26.0 * s);
    g.text(&ww.condition, &theme.font_name, 12.5 * s, true, fg_main, RectF { X: w * 0.45, Y: pad + 32.0 * s, Width: w * 0.55 - pad, Height: 18.0 * s }, Align::Far, Align::Center);
    g.text(&hl, &theme.font_name, 11.5 * s, false, fg_sub, RectF { X: w * 0.45, Y: pad + 50.0 * s, Width: w * 0.55 - pad, Height: 16.0 * s }, Align::Far, Align::Center);

    if inst.size == WidgetSize::Medium {
        let count = ww.forecast.len().min(4);
        if count > 0 {
            let cw = (w - pad * 2.0) / count as f32;
            let row_y = h - pad - 56.0 * s;
            for (i, d) in ww.forecast.iter().take(count).enumerate() {
                let cx = pad + i as f32 * cw;
                g.text(&d.day_name, &theme.font_name, 11.0 * s, false, fg_sub, RectF { X: cx, Y: row_y, Width: cw, Height: 16.0 * s }, Align::Center, Align::Center);
                draw_weather_icon(g, d.code, cx + (cw - 20.0 * s) * 0.5, row_y + 18.0 * s, 20.0 * s);
                g.text(&fmt(d.max_c), &theme.font_name, 12.0 * s, true, fg_main, RectF { X: cx, Y: row_y + 40.0 * s, Width: cw, Height: 16.0 * s }, Align::Center, Align::Center);
            }
        }
        return;
    }

    // Large: 4-day list with Apple gradient temp range bars
    let (mut gmin, mut gmax) = (999.0_f64, -999.0_f64);
    for d in &ww.forecast {
        gmin = gmin.min(d.min_c);
        gmax = gmax.max(d.max_c);
    }
    let span = (gmax - gmin).max(1.0);
    let mut y = pad + 82.0 * s;
    for d in ww.forecast.iter().take(4) {
        g.line(pad, y, w - pad, y, 1.0 * s, 0x2EFF_FFFF);
        let ry = y + 8.0 * s;
        g.text(&d.day_name, &theme.font_name, 13.0 * s, true, fg_main, RectF { X: pad, Y: ry, Width: 56.0 * s, Height: 24.0 * s }, Align::Near, Align::Center);
        draw_weather_icon(g, d.code, pad + 60.0 * s, ry + 2.0 * s, 20.0 * s);
        g.text(&fmt(d.min_c), &theme.font_name, 12.5 * s, false, fg_dim, RectF { X: pad + 84.0 * s, Y: ry, Width: 34.0 * s, Height: 24.0 * s }, Align::Far, Align::Center);

        let bx = pad + 126.0 * s;
        let bw = (w - pad - 42.0 * s - bx).max(30.0 * s);
        let by = ry + 9.5 * s;
        let bh = 5.0 * s;
        g.fill_round_rect(bx, by, bw, bh, bh * 0.5, 0x3800_0000);
        let lf = ((d.min_c - gmin) / span).clamp(0.0, 1.0) as f32;
        let wf = ((d.max_c - d.min_c) / span).clamp(0.18, 1.0 - lf as f64) as f32;
        g.fill_round_grad(bx + lf * bw, by, wf * bw, bh, bh * 0.5, 0xFF64_D2FF, 0xFFFF_9F0A, true);

        g.text(&fmt(d.max_c), &theme.font_name, 12.5 * s, true, fg_main, RectF { X: w - pad - 36.0 * s, Y: ry, Width: 36.0 * s, Height: 24.0 * s }, Align::Far, Align::Center);
        y += 46.0 * s;
    }
    g.line(pad, y, w - pad, y, 1.0 * s, 0x2EFF_FFFF);
    let foot = format!("Humidity {}%  \u{00B7}  Wind {:.0} km/h", ww.humidity, ww.wind_kmh);
    g.text(&foot, &theme.font_name, 11.5 * s, false, fg_sub, RectF { X: pad, Y: y + 10.0 * s, Width: w - pad * 2.0, Height: 20.0 * s }, Align::Near, Align::Center);
}

fn draw_weather_icon(g: &Gfx, code: i32, x: f32, y: f32, sz: f32) {
    let u = sz / 24.0;
    let sun = 0xFFFF_C828;
    let cloud = 0xFFF2_F6FC;
    let drop = 0xFF5A_C8FA;

    if code == 0 {
        g.fill_circle(x + 12.0 * u, y + 12.0 * u, 6.8 * u, sun);
        return;
    }
    if code == 1 || code == 2 {
        g.fill_circle(x + 16.0 * u, y + 8.5 * u, 5.2 * u, sun);
        draw_cloud(g, x + 2.0 * u, y + 9.0 * u, u * 0.92, cloud);
        return;
    }
    if matches!(code, 51..=67 | 80..=82) {
        draw_cloud(g, x + 2.5 * u, y + 5.0 * u, u * 0.92, cloud);
        for rx in [7.5, 12.0, 16.5] {
            g.line(x + rx * u, y + 17.5 * u, x + (rx - 1.2) * u, y + 21.5 * u, (1.6 * u).max(1.2), drop);
        }
        return;
    }
    if code >= 95 {
        draw_cloud(g, x + 2.5 * u, y + 4.5 * u, u * 0.92, cloud);
        let pts = [
            PointF { X: x + 13.0 * u, Y: y + 15.5 * u },
            PointF { X: x + 10.0 * u, Y: y + 19.0 * u },
            PointF { X: x + 12.5 * u, Y: y + 19.0 * u },
            PointF { X: x + 10.5 * u, Y: y + 22.5 * u },
        ];
        g.polyline(&pts, (1.6 * u).max(1.2), sun);
        return;
    }
    draw_cloud(g, x + 2.5 * u, y + 7.5 * u, u * 0.95, cloud);
}

fn draw_cloud(g: &Gfx, x: f32, y: f32, k: f32, col: u32) {
    g.fill_circle(x + 5.0 * k, y + 6.0 * k, 4.0 * k, col);
    g.fill_circle(x + 10.7 * k, y + 4.8 * k, 5.2 * k, col);
    g.fill_circle(x + 16.2 * k, y + 6.3 * k, 3.8 * k, col);
    g.fill_round_rect(x + 3.5 * k, y + 4.5 * k, 14.0 * k, 5.6 * k, 2.5 * k, col);
}
