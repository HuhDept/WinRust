//! Clock (analog 60-tick Apple dial + sweeping orange second hand + Focus timer + World Clocks)
//! and Calendar (Small, Medium, and Large month grid).

use super::{FocusTimer, HitAction, HitRegion, local_time};
use crate::gfx::{Align, Gfx};
use crate::grid::WidgetSize;
use crate::theme::DeskTheme;
use std::f32::consts::PI;
use windows_sys::Win32::Foundation::SYSTEMTIME;
use windows_sys::Win32::Graphics::GdiPlus::RectF;
use windows_sys::Win32::System::SystemInformation::GetSystemTime;

const DAYS_LONG: [&str; 7] = ["SUNDAY", "MONDAY", "TUESDAY", "WEDNESDAY", "THURSDAY", "FRIDAY", "SATURDAY"];
const DAYS_CAP: [&str; 7] = ["Sunday", "Monday", "Tuesday", "Wednesday", "Thursday", "Friday", "Saturday"];
const MONTHS_LONG: [&str; 12] = ["January", "February", "March", "April", "May", "June", "July", "August", "September", "October", "November", "December"];
const MONTHS_SHORT: [&str; 12] = ["Jan", "Feb", "Mar", "Apr", "May", "Jun", "Jul", "Aug", "Sep", "Oct", "Nov", "Dec"];

pub fn draw_clock(
    g: &Gfx,
    size: WidgetSize,
    theme: &DeskTheme,
    focus: &FocusTimer,
    w: f32,
    h: f32,
    s: f32,
    hits: &mut Vec<HitRegion>,
) {
    let now = local_time();
    if size == WidgetSize::Small {
        draw_analog_dial(g, w * 0.5, h * 0.5, 136.0 * s, &now, theme, s);
        return;
    }

    let pad = 14.0 * s;
    let h12 = match now.wHour % 12 { 0 => 12, v => v };
    let time_str = format!("{h12}:{:02}", now.wMinute);
    let dow = DAYS_CAP[(now.wDayOfWeek as usize).min(6)];
    let mon_s = MONTHS_SHORT[((now.wMonth as usize).saturating_sub(1)).min(11)];
    let mon_l = MONTHS_LONG[((now.wMonth as usize).saturating_sub(1)).min(11)];

    if size == WidgetSize::Medium {
        let dial_d = 128.0 * s;
        draw_analog_dial(g, pad + dial_d * 0.5, h * 0.5, dial_d, &now, theme, s);
        let rx = pad + dial_d + 16.0 * s;
        let rw = w - rx - pad;
        g.text(&time_str, &theme.font_name, 36.0 * s, false, theme.text_primary(), RectF { X: rx, Y: 22.0 * s, Width: rw, Height: 44.0 * s }, Align::Near, Align::Center);
        let date_s = format!("{dow}, {mon_s} {}", now.wDay);
        g.text(&date_s, &theme.font_name, 12.5 * s, false, theme.text_secondary(), RectF { X: rx, Y: 66.0 * s, Width: rw, Height: 20.0 * s }, Align::Near, Align::Center);

        let tstr = format!("{:02}:{:02}", focus.remaining_secs / 60, focus.remaining_secs % 60);
        let lbl = if focus.running { tstr } else { format!("Focus  {tstr}") };
        let pill_w = 104.0 * s;
        let pill_h = 26.0 * s;
        let py = 104.0 * s;
        let bg = if focus.running { theme.accent.argb(48) } else { theme.subtle_fill() };
        let fg = if focus.running { theme.accent.argb(255) } else { theme.text_primary() };
        g.fill_round_rect(rx, py, pill_w, pill_h, 13.0 * s, bg);
        g.text(if focus.running { "\u{E769}" } else { "\u{E768}" }, "Segoe MDL2 Assets", 10.0 * s, false, fg, RectF { X: rx + 10.0 * s, Y: py, Width: 14.0 * s, Height: pill_h }, Align::Near, Align::Center);
        g.text(&lbl, &theme.font_name, 11.5 * s, true, fg, RectF { X: rx + 25.0 * s, Y: py, Width: pill_w - 30.0 * s, Height: pill_h }, Align::Near, Align::Center);
        hits.push(HitRegion { x: rx, y: py, w: pill_w, h: pill_h, action: HitAction::ToggleFocus });
        return;
    }

    // Large: Analog dial + Local Time + 4 World Clocks
    let dial_d = 132.0 * s;
    draw_analog_dial(g, pad + dial_d * 0.5, pad + dial_d * 0.5, dial_d, &now, theme, s);
    let rx = pad + dial_d + 16.0 * s;
    let rw = w - rx - pad;
    g.text("Local Time", &theme.font_name, 12.0 * s, true, DeskTheme::APPLE_ORANGE.argb(255), RectF { X: rx, Y: 28.0 * s, Width: rw, Height: 18.0 * s }, Align::Near, Align::Center);
    g.text(&time_str, &theme.font_name, 40.0 * s, false, theme.text_primary(), RectF { X: rx, Y: 48.0 * s, Width: rw, Height: 48.0 * s }, Align::Near, Align::Center);
    g.text(&format!("{dow}, {} {mon_l}", now.wDay), &theme.font_name, 12.5 * s, false, theme.text_secondary(), RectF { X: rx, Y: 98.0 * s, Width: rw, Height: 20.0 * s }, Align::Near, Align::Center);

    let mut utc: SYSTEMTIME = unsafe { std::mem::zeroed() };
    unsafe { GetSystemTime(&mut utc) };
    let zones = [("London", 0i32), ("New York", -5), ("Tokyo", 9), ("San Francisco", -8)];
    let mut y = pad + dial_d + 14.0 * s;
    for (city, off_utc) in zones {
        g.line(pad, y, w - pad, y, 1.0 * s, theme.hairline());
        let zh = (utc.wHour as i32 + off_utc).rem_euclid(24);
        let zt = format!("{zh:02}:{:02}", utc.wMinute);
        g.text(city, &theme.font_name, 13.5 * s, true, theme.text_primary(), RectF { X: pad + 2.0 * s, Y: y + 6.0 * s, Width: w * 0.55, Height: 20.0 * s }, Align::Near, Align::Center);
        let sub = if off_utc >= 0 { format!("UTC+{off_utc}") } else { format!("UTC{off_utc}") };
        g.text(&sub, &theme.font_name, 10.0 * s, false, theme.text_tertiary(), RectF { X: pad + 2.0 * s, Y: y + 24.0 * s, Width: w * 0.55, Height: 14.0 * s }, Align::Near, Align::Center);
        g.text(&zt, &theme.font_name, 19.0 * s, false, theme.text_primary(), RectF { X: w * 0.55, Y: y + 6.0 * s, Width: w * 0.45 - pad, Height: 30.0 * s }, Align::Far, Align::Center);
        y += 42.0 * s;
    }
}

fn draw_analog_dial(g: &Gfx, cx: f32, cy: f32, diam: f32, now: &SYSTEMTIME, theme: &DeskTheme, s: f32) {
    let r = diam * 0.5 - 1.5 * s;
    let fill = if theme.is_light { 0x48FF_FFFF } else { 0x2C0C_0C10 };
    g.fill_circle(cx, cy, r, fill);
    g.stroke_circle(cx, cy, r, 1.0 * s, theme.hairline());

    for i in 0..60 {
        let major = i % 5 == 0;
        let ang = (i as f32 * 6.0 - 90.0) * PI / 180.0;
        let ro = r - 4.5 * s;
        let ri = r - (if major { 10.5 } else { 7.0 }) * s;
        let col = if major { theme.text_primary() } else { theme.text_tertiary() };
        g.line(cx + ri * ang.cos(), cy + ri * ang.sin(), cx + ro * ang.cos(), cy + ro * ang.sin(), (if major { 1.7 } else { 0.85 }) * s, col);
    }

    let nr = r - 20.0 * s;
    for (txt, idx) in [("12", 0), ("3", 3), ("6", 6), ("9", 9)] {
        let ang = (idx as f32 * 30.0 - 90.0) * PI / 180.0;
        let nx = cx + nr * ang.cos();
        let ny = cy + nr * ang.sin();
        g.text(txt, &theme.font_name, diam * 0.105, true, theme.text_primary(), RectF { X: nx - 14.0 * s, Y: ny - 10.0 * s, Width: 28.0 * s, Height: 20.0 * s }, Align::Center, Align::Center);
    }

    let h_rad = ((((now.wHour % 12) as f32) + now.wMinute as f32 / 60.0) * 30.0 - 90.0) * PI / 180.0;
    g.line(cx, cy, cx + r * 0.48 * h_rad.cos(), cy + r * 0.48 * h_rad.sin(), 3.4 * s, theme.text_primary());

    let m_rad = ((now.wMinute as f32 + now.wSecond as f32 / 60.0) * 6.0 - 90.0) * PI / 180.0;
    g.line(cx, cy, cx + r * 0.72 * m_rad.cos(), cy + r * 0.72 * m_rad.sin(), 2.3 * s, theme.text_primary());

    let s_rad = (now.wSecond as f32 * 6.0 - 90.0) * PI / 180.0;
    let orange = DeskTheme::APPLE_ORANGE.argb(255);
    g.line(cx - r * 0.16 * s_rad.cos(), cy - r * 0.16 * s_rad.sin(), cx + r * 0.80 * s_rad.cos(), cy + r * 0.80 * s_rad.sin(), 1.3 * s, orange);
    g.fill_circle(cx, cy, 3.3 * s, orange);
    g.stroke_circle(cx, cy, 3.3 * s, 1.0 * s, theme.text_primary());
}

pub fn draw_calendar(g: &Gfx, size: WidgetSize, theme: &DeskTheme, w: f32, h: f32, s: f32) {
    let now = local_time();
    let pad = 14.0 * s;
    let red = DeskTheme::APPLE_RED.argb(255);
    let dow = DAYS_LONG[(now.wDayOfWeek as usize).min(6)];
    let mon = MONTHS_LONG[((now.wMonth as usize).saturating_sub(1)).min(11)];

    if size == WidgetSize::Small {
        g.text(dow, &theme.font_name, 11.5 * s, true, red, RectF { X: pad, Y: pad, Width: w - pad * 2.0, Height: 16.0 * s }, Align::Near, Align::Center);
        g.text(&now.wDay.to_string(), &theme.font_name, 46.0 * s, false, theme.text_primary(), RectF { X: pad - 2.0 * s, Y: pad + 14.0 * s, Width: w - pad * 2.0, Height: 54.0 * s }, Align::Near, Align::Center);
        g.text(&format!("{mon} {}", now.wYear), &theme.font_name, 12.0 * s, true, theme.text_secondary(), RectF { X: pad, Y: h - pad - 32.0 * s, Width: w - pad * 2.0, Height: 16.0 * s }, Align::Near, Align::Center);
        let (doy, tot) = day_of_year(now.wYear, now.wMonth, now.wDay);
        g.text(&format!("Day {doy} of {tot}"), &theme.font_name, 10.5 * s, false, theme.text_tertiary(), RectF { X: pad, Y: h - pad - 15.0 * s, Width: w - pad * 2.0, Height: 15.0 * s }, Align::Near, Align::Center);
        return;
    }

    if size == WidgetSize::Medium {
        g.text(dow, &theme.font_name, 11.0 * s, true, red, RectF { X: pad, Y: pad, Width: 112.0 * s, Height: 16.0 * s }, Align::Near, Align::Center);
        g.text(&now.wDay.to_string(), &theme.font_name, 46.0 * s, false, theme.text_primary(), RectF { X: pad - 2.0 * s, Y: pad + 16.0 * s, Width: 112.0 * s, Height: 54.0 * s }, Align::Near, Align::Center);
        g.text(mon, &theme.font_name, 13.0 * s, true, theme.text_secondary(), RectF { X: pad, Y: h - pad - 34.0 * s, Width: 112.0 * s, Height: 18.0 * s }, Align::Near, Align::Center);
        g.text(&now.wYear.to_string(), &theme.font_name, 12.0 * s, false, theme.text_tertiary(), RectF { X: pad, Y: h - pad - 16.0 * s, Width: 112.0 * s, Height: 16.0 * s }, Align::Near, Align::Center);
        draw_month_grid(g, &now, theme, pad + 118.0 * s, pad + 2.0 * s, w - pad * 2.0 - 118.0 * s, h - pad * 2.0 - 4.0 * s, s, true);
        return;
    }

    g.text(&mon.to_ascii_uppercase(), &theme.font_name, 14.0 * s, true, red, RectF { X: pad, Y: pad, Width: w * 0.6, Height: 20.0 * s }, Align::Near, Align::Center);
    g.text(&now.wYear.to_string(), &theme.font_name, 14.0 * s, false, theme.text_tertiary(), RectF { X: w * 0.5, Y: pad, Width: w * 0.5 - pad, Height: 20.0 * s }, Align::Far, Align::Center);
    draw_month_grid(g, &now, theme, pad, pad + 32.0 * s, w - pad * 2.0, h - pad * 2.0 - 32.0 * s, s, false);
}

fn draw_month_grid(g: &Gfx, now: &SYSTEMTIME, theme: &DeskTheme, x: f32, y: f32, w: f32, h: f32, s: f32, compact: bool) {
    let cw = w / 7.0;
    let rh = h / 7.0;
    let hdr_sz = (if compact { 9.5 } else { 11.5 }) * s;
    let num_sz = (if compact { 10.5 } else { 13.5 }) * s;
    let dot_r = (if compact { 9.0 } else { 13.5 }) * s;
    for (i, d) in ["S", "M", "T", "W", "T", "F", "S"].iter().enumerate() {
        g.text(d, &theme.font_name, hdr_sz, true, theme.text_tertiary(), RectF { X: x + i as f32 * cw, Y: y, Width: cw, Height: rh }, Align::Center, Align::Center);
    }
    let first_dow = first_weekday_of_month(now.wYear, now.wMonth);
    let dim = days_in_month(now.wYear, now.wMonth);
    for day in 1..=dim {
        let cell = first_dow + (day - 1);
        let col = (cell % 7) as f32;
        let row = (cell / 7 + 1) as f32;
        let cx = x + col * cw;
        let cy = y + row * rh;
        let today = day == now.wDay as i32;
        if today {
            g.fill_circle(cx + cw * 0.5, cy + rh * 0.5, dot_r, DeskTheme::APPLE_RED.argb(255));
        }
        let fg = if today { 0xFFFF_FFFF } else { theme.text_primary() };
        g.text(&day.to_string(), &theme.font_name, num_sz, today, fg, RectF { X: cx, Y: cy, Width: cw, Height: rh }, Align::Center, Align::Center);
    }
}

fn is_leap(y: u16) -> bool { (y % 4 == 0 && y % 100 != 0) || y % 400 == 0 }

fn days_in_month(y: u16, m: u16) -> i32 {
    match m {
        1 | 3 | 5 | 7 | 8 | 10 | 12 => 31,
        4 | 6 | 9 | 11 => 30,
        2 => if is_leap(y) { 29 } else { 28 },
        _ => 30,
    }
}

fn day_of_year(y: u16, m: u16, d: u16) -> (i32, i32) {
    let mut sum = d as i32;
    for mm in 1..m { sum += days_in_month(y, mm); }
    (sum, if is_leap(y) { 366 } else { 365 })
}

fn first_weekday_of_month(year: u16, month: u16) -> i32 {
    let (mut y, mut m) = (year as i32, month as i32);
    if m < 3 { m += 12; y -= 1; }
    let h = (1 + (13 * (m + 1)) / 5 + y + y / 4 - y / 100 + y / 400) % 7;
    (h + 6).rem_euclid(7) // 0=Sunday..6=Saturday
}
