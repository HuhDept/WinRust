//! System Batteries 4-Ring strip, Activity sparklines + WARP dot, Reminders, and Shortcuts.

use super::{HitAction, HitRegion, draw_apple_ring};
use crate::config::DeskGridConfig;
use crate::gfx::{Align, Gfx};
use crate::grid::WidgetSize;
use crate::telemetry::TelemetrySnapshot;
use crate::theme::{DeskTheme, parse_hex_rgb};
use windows_sys::Win32::Graphics::GdiPlus::{PointF, RectF};

pub fn draw_batteries(g: &Gfx, size: WidgetSize, theme: &DeskTheme, snap: &TelemetrySnapshot, w: f32, h: f32, s: f32) {
    let pad = 14.0 * s;
    let bat_col = if snap.is_charging {
        DeskTheme::APPLE_GREEN.argb(255)
    } else if snap.battery_pct <= 20 {
        DeskTheme::APPLE_RED.argb(255)
    } else if snap.battery_pct <= 35 {
        DeskTheme::APPLE_ORANGE.argb(255)
    } else {
        DeskTheme::APPLE_GREEN.argb(255)
    };

    if size == WidgetSize::Small {
        let bp = if snap.has_battery { snap.battery_pct as f64 } else { 100.0 };
        draw_apple_ring(g, pad + 35.0 * s, pad + 35.0 * s, 70.0 * s, 6.5 * s, bp, bat_col, "\u{E7F8}", theme);
        g.text(&format!("{:.0}%", bp), &theme.font_name, 30.0 * s, false, theme.text_primary(), RectF { X: pad, Y: h - pad - 50.0 * s, Width: w - pad * 2.0, Height: 34.0 * s }, Align::Near, Align::Center);
        let eta = if !snap.has_battery {
            "AC Power".into()
        } else if snap.is_charging {
            "Charging".into()
        } else if snap.battery_secs > 0 {
            format!("{}h {:02}m left", snap.battery_secs / 3600, (snap.battery_secs % 3600) / 60)
        } else {
            "On Battery".into()
        };
        g.text(&eta, &theme.font_name, 11.0 * s, false, theme.text_secondary(), RectF { X: pad, Y: h - pad - 16.0 * s, Width: w - pad * 2.0, Height: 16.0 * s }, Align::Near, Align::Center);
        return;
    }

    g.text("System", &theme.font_name, 13.0 * s, true, theme.text_secondary(), RectF { X: pad, Y: pad - 2.0 * s, Width: w - pad * 2.0, Height: 18.0 * s }, Align::Near, Align::Center);
    let (disk_pct, disk_lbl) = snap.drives.first().map_or((0.0, "Disk"), |d| (d.used_pct, d.name.as_str()));
    let slots = [
        (if snap.has_battery { snap.battery_pct as f64 } else { 100.0 }, bat_col, "\u{E7F8}", "Battery"),
        (snap.cpu_pct, if snap.cpu_pct > 80.0 { DeskTheme::APPLE_RED.argb(255) } else { theme.accent.argb(255) }, "\u{E950}", "CPU"),
        (snap.ram_pct, if snap.ram_pct > 85.0 { DeskTheme::APPLE_ORANGE.argb(255) } else { DeskTheme::APPLE_CYAN.argb(255) }, "\u{E964}", "Memory"),
        (disk_pct, if disk_pct > 88.0 { DeskTheme::APPLE_RED.argb(255) } else { DeskTheme::APPLE_GREEN.argb(255) }, "\u{EDA2}", disk_lbl),
    ];
    let cw = (w - pad * 2.0) / 4.0;
    let ring_y = pad + 56.0 * s;
    for (i, &(pct, col, glyph, lbl)) in slots.iter().enumerate() {
        let cx = pad + i as f32 * cw + cw * 0.5;
        draw_apple_ring(g, cx, ring_y, 50.0 * s, 5.2 * s, pct, col, glyph, theme);
        g.text(&format!("{:.0}%", pct), &theme.font_name, 11.5 * s, true, theme.text_primary(), RectF { X: cx - cw * 0.5, Y: ring_y + 30.0 * s, Width: cw, Height: 16.0 * s }, Align::Center, Align::Center);
        g.text(lbl, &theme.font_name, 10.0 * s, false, theme.text_tertiary(), RectF { X: cx - cw * 0.5, Y: ring_y + 46.0 * s, Width: cw, Height: 14.0 * s }, Align::Center, Align::Center);
    }

    if size == WidgetSize::Large {
        let mut y = pad + 132.0 * s;
        g.line(pad, y, w - pad, y, 1.0 * s, theme.hairline());
        y += 12.0 * s;
        let rows = [
            ("Memory", format!("{:.1} / {:.0} GB", snap.ram_used_gb, snap.ram_total_gb), snap.ram_pct, DeskTheme::APPLE_CYAN.argb(255)),
            ("Network", format!("\u{2193} {}  \u{2191} {}", fmt_rate(snap.net_down_kbps), fmt_rate(snap.net_up_kbps)), (snap.net_down_kbps / 100.0).min(100.0), DeskTheme::APPLE_GREEN.argb(255)),
        ];
        for (lbl, val, pct, col) in rows {
            g.text(lbl, &theme.font_name, 12.0 * s, true, theme.text_primary(), RectF { X: pad, Y: y, Width: w * 0.4, Height: 18.0 * s }, Align::Near, Align::Center);
            g.text(&val, &theme.font_name, 11.5 * s, false, theme.text_secondary(), RectF { X: w * 0.35, Y: y, Width: w * 0.65 - pad, Height: 18.0 * s }, Align::Far, Align::Center);
            let bw = w - pad * 2.0;
            g.fill_round_rect(pad, y + 22.0 * s, bw, 5.0 * s, 2.5 * s, theme.ring_track());
            g.fill_round_rect(pad, y + 22.0 * s, (bw * (pct as f32 / 100.0).clamp(0.03, 1.0)).max(6.0 * s), 5.0 * s, 2.5 * s, col);
            y += 42.0 * s;
        }
        for drv in snap.drives.iter().take(2) {
            g.text(&format!("Drive {}", drv.name), &theme.font_name, 12.0 * s, true, theme.text_primary(), RectF { X: pad, Y: y, Width: w * 0.45, Height: 18.0 * s }, Align::Near, Align::Center);
            g.text(&format!("{:.0} GB free", drv.free_gb), &theme.font_name, 11.5 * s, false, theme.text_secondary(), RectF { X: w * 0.4, Y: y, Width: w * 0.6 - pad, Height: 18.0 * s }, Align::Far, Align::Center);
            let bw = w - pad * 2.0;
            g.fill_round_rect(pad, y + 22.0 * s, bw, 5.0 * s, 2.5 * s, theme.ring_track());
            g.fill_round_rect(pad, y + 22.0 * s, bw * (drv.used_pct as f32 / 100.0).clamp(0.03, 1.0), 5.0 * s, 2.5 * s, theme.accent.argb(255));
            y += 42.0 * s;
        }
    }
}

pub fn draw_activity(g: &Gfx, size: WidgetSize, theme: &DeskTheme, snap: &TelemetrySnapshot, w: f32, h: f32, s: f32) {
    let pad = 14.0 * s;
    g.text("Activity", &theme.font_name, 13.0 * s, true, theme.text_secondary(), RectF { X: pad, Y: pad - 2.0 * s, Width: w * 0.6, Height: 18.0 * s }, Align::Near, Align::Center);
    if snap.vpn_active {
        g.fill_circle(w - pad - 44.0 * s, pad + 7.0 * s, 3.5 * s, DeskTheme::APPLE_GREEN.argb(255));
        g.text("WARP", &theme.font_name, 10.0 * s, true, DeskTheme::APPLE_GREEN.argb(255), RectF { X: w - pad - 38.0 * s, Y: pad - 2.0 * s, Width: 38.0 * s, Height: 18.0 * s }, Align::Near, Align::Center);
    }

    g.text(&format!("{:.0}%", snap.cpu_pct), &theme.font_name, 30.0 * s, false, theme.text_primary(), RectF { X: pad, Y: pad + 18.0 * s, Width: w * 0.5, Height: 34.0 * s }, Align::Near, Align::Center);
    g.text("CPU", &theme.font_name, 11.0 * s, false, theme.text_tertiary(), RectF { X: pad, Y: pad + 50.0 * s, Width: w * 0.5, Height: 15.0 * s }, Align::Near, Align::Center);

    let sx = pad;
    let sy = pad + 72.0 * s;
    let sw = w - pad * 2.0;
    let sh = if size == WidgetSize::Large { 110.0 * s } else { (h - sy - 34.0 * s).max(28.0 * s) };
    g.fill_round_rect(sx, sy, sw, sh, 8.0 * s, theme.subtle_fill());
    if snap.cpu_hist.len() >= 2 {
        let mut pts = Vec::with_capacity(snap.cpu_hist.len());
        let step = (sw - 10.0 * s) / (snap.cpu_hist.len() - 1) as f32;
        for (i, &v) in snap.cpu_hist.iter().enumerate() {
            let px = sx + 5.0 * s + i as f32 * step;
            let py = sy + sh - 5.0 * s - (v.clamp(0.0, 100.0) as f32 / 100.0) * (sh - 10.0 * s);
            pts.push(PointF { X: px, Y: py });
        }
        g.polyline(&pts, 2.0 * s, theme.accent.argb(255));
    }

    let net_y = h - pad - 18.0 * s;
    g.text(&format!("\u{2193} {}", fmt_rate(snap.net_down_kbps)), &theme.font_name, 11.0 * s, true, DeskTheme::APPLE_CYAN.argb(255), RectF { X: pad, Y: net_y, Width: w * 0.5, Height: 18.0 * s }, Align::Near, Align::Center);
    g.text(&format!("\u{2191} {}", fmt_rate(snap.net_up_kbps)), &theme.font_name, 11.0 * s, true, DeskTheme::APPLE_GREEN.argb(255), RectF { X: w * 0.5, Y: net_y, Width: w * 0.5 - pad, Height: 18.0 * s }, Align::Far, Align::Center);
}

pub fn draw_reminders(g: &Gfx, cfg: &DeskGridConfig, size: WidgetSize, theme: &DeskTheme, w: f32, h: f32, s: f32, hits: &mut Vec<HitRegion>) {
    let pad = 14.0 * s;
    let remaining = cfg.tasks.iter().filter(|t| !t.done).count();
    g.text("Reminders", &theme.font_name, 13.5 * s, true, theme.accent.argb(255), RectF { X: pad, Y: pad - 2.0 * s, Width: w * 0.7, Height: 20.0 * s }, Align::Near, Align::Center);
    g.text(&remaining.to_string(), &theme.font_name, 17.0 * s, true, theme.text_primary(), RectF { X: w - pad - 34.0 * s, Y: pad - 4.0 * s, Width: 34.0 * s, Height: 24.0 * s }, Align::Far, Align::Center);

    let max_rows = match size { WidgetSize::Small => 3, WidgetSize::Medium => 3, WidgetSize::Large => 8 };
    let mut y = pad + 26.0 * s;
    for (idx, t) in cfg.tasks.iter().take(max_rows).enumerate() {
        let ry = y;
        let row_h = 30.0 * s;
        if ry + row_h > h - pad { break; }
        let cx = pad + 8.0 * s;
        let cy = ry + row_h * 0.5;
        if t.done {
            g.fill_circle(cx, cy, 7.0 * s, theme.accent.argb(255));
            g.text("\u{2713}", &theme.font_name, 9.5 * s, true, 0xFFFF_FFFF, RectF { X: cx - 7.0 * s, Y: cy - 7.0 * s, Width: 14.0 * s, Height: 14.0 * s }, Align::Center, Align::Center);
        } else {
            g.stroke_circle(cx, cy, 7.0 * s, 1.4 * s, theme.text_tertiary());
        }
        let fg = if t.done { theme.text_tertiary() } else { theme.text_primary() };
        g.text(&t.text, &theme.font_name, 11.5 * s, false, fg, RectF { X: pad + 22.0 * s, Y: ry, Width: w - pad * 2.0 - 22.0 * s, Height: row_h }, Align::Near, Align::Center);
        hits.push(HitRegion { x: pad, y: ry, w: w - pad * 2.0, h: row_h, action: HitAction::ToggleTask(idx) });
        y += row_h + 2.0 * s;
    }
}

pub fn draw_shortcuts(g: &Gfx, cfg: &DeskGridConfig, size: WidgetSize, theme: &DeskTheme, w: f32, h: f32, s: f32, hits: &mut Vec<HitRegion>) {
    let pad = 10.0 * s;
    let (cols, rows) = match size { WidgetSize::Small => (2, 2), WidgetSize::Medium => (4, 2), WidgetSize::Large => (3, 3) };
    let gap = 8.0 * s;
    let tw = (w - pad * 2.0 - gap * (cols - 1) as f32) / cols as f32;
    let th = (h - pad * 2.0 - gap * (rows - 1) as f32) / rows as f32;
    for (i, item) in cfg.launch_items.iter().take((cols * rows) as usize).enumerate() {
        let c = (i as i32 % cols) as f32;
        let r = (i as i32 / cols) as f32;
        let tx = pad + c * (tw + gap);
        let ty = pad + r * (th + gap);
        let col = parse_hex_rgb(&item.color_hex).unwrap_or(DeskTheme::APPLE_BLUE);
        g.fill_round_rect(tx, ty, tw, th, 12.0 * s, col.argb(215));
        g.text(&item.icon_glyph, "Segoe MDL2 Assets", 16.0 * s, false, 0xFFFF_FFFF, RectF { X: tx + 8.0 * s, Y: ty + 8.0 * s, Width: 24.0 * s, Height: 22.0 * s }, Align::Near, Align::Center);
        g.text(&item.label, &theme.font_name, 10.5 * s, true, 0xFFFF_FFFF, RectF { X: tx + 8.0 * s, Y: ty + th - 22.0 * s, Width: tw - 16.0 * s, Height: 16.0 * s }, Align::Near, Align::Center);
        hits.push(HitRegion { x: tx, y: ty, w: tw, h: th, action: HitAction::Launch(i) });
    }
}

fn fmt_rate(kbps: f64) -> String {
    if kbps >= 1024.0 { format!("{:.1} MB/s", kbps / 1024.0) } else { format!("{:.0} KB/s", kbps) }
}
