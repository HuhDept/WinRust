//! Large Weather card: three-column hero band, five-metric info strip, six-hour forecast strip and
//! five-day forecast rows with cool-to-warm range bars.

use windows_sys::Win32::Graphics::GdiPlus::GpGraphics;
use winrust_common::style;
use winrust_common::widgets::Units;
use winrust_common::t;
use super::timefmt;
use super::weather_art;
use super::weather_fmt;
use super::weather_parse::{Now, Snap};
use crate::chrome;
use crate::gfx;
use crate::icons;
use crate::text::{Texts, CENTER, LEFT, RIGHT, TAB};
use crate::theme::{to_argb, Ui, DISPLAY, MUT, PRI, SEC, TEXT};

/// Top-right rounded Refresh button rectangle in card DIP.
pub const REFRESH: (f32, f32, f32, f32) = (238.0, 8.0, 24.0, 21.0);

pub fn refresh_hit(x: f32, y: f32) -> bool {
    let (rx, ry, rw, rh) = REFRESH;
    x >= rx - 2.0 && x <= rx + rw + 2.0 && y >= ry - 2.0 && y <= ry + rh + 2.0
}

fn day_label(i: usize, weekday: u32, names: &[String; 7]) -> String {
    if i == 0 {
        return t!("Сегодня", "Today", ja: "今日", pt: "Hoje", zh: "今天", es: "Hoy", de: "Heute", fr: "Aujourd’hui", tr: "Bugün", tw: "今天", ko: "오늘", uk: "Сьогодні").to_string();
    }
    let idx = weekday as usize % 7;
    if names[idx].is_empty() {
        ["Mon", "Tue", "Wed", "Thu", "Fri", "Sat", "Sun"][idx].to_string()
    } else {
        names[idx].clone()
    }
}

fn hero(g: *mut GpGraphics, ui: &Ui, t: &mut Texts, snap: &Snap, d: &Now, units: Units, h24: bool, loc: &str) {
    let th = &ui.theme;
    unsafe { weather_art::hero(g, ui, d.code, d.is_day, 38.0, 42.0, 22.0) };
    let temp_s = weather_fmt::temp_unit(d.temp_c, units);
    let temp_dip = weather_fmt::fit_dip(&temp_s, 100.0, 42.0);
    t.add(ui, temp_s, DISPLAY, 600, temp_dip, (68.0, 6.0, 100.0, 46.0), th.text, LEFT | TAB, PRI);
    let cond = weather_fmt::desc(d.code);
    let cond_dip = weather_fmt::fit_dip(cond, 96.0, 12.5);
    t.add(ui, cond, TEXT, 600, cond_dip, (70.0, 52.0, 96.0, 17.0), th.text, LEFT, PRI);

    let city_dip = weather_fmt::fit_dip(loc, 94.0, 12.0);
    t.add(ui, loc, DISPLAY, 700, city_dip, (168.0, 30.0, 94.0, 16.0), th.text, RIGHT, PRI);
    let feels = format!("{} {}", weather_fmt::feels_word(), weather_fmt::temp(d.feels_c, units));
    let feels_dip = weather_fmt::fit_dip(&feels, 94.0, 11.0);
    t.add(ui, feels, TEXT, 500, feels_dip, (168.0, 45.5, 94.0, 14.0), th.text, RIGHT | TAB, SEC);
    let hilo = format!("H {}  L {}", weather_fmt::temp(d.tmax_c, units), weather_fmt::temp(d.tmin_c, units));
    let hilo_dip = weather_fmt::fit_dip(&hilo, 94.0, 11.0);
    t.add(ui, hilo, TEXT, 500, hilo_dip, (168.0, 59.5, 94.0, 14.0), th.text, RIGHT | TAB, SEC);
    let stamp = weather_fmt::stamp(snap.updated, snap.offline, h24);
    if !stamp.is_empty() {
        let stamp_dip = weather_fmt::fit_dip(&stamp, 94.0, 10.5);
        let (c, a) = if snap.offline { (th.warn_text, PRI) } else { (th.text, MUT) };
        t.add(ui, stamp, TEXT, 500, stamp_dip, (168.0, 73.5, 94.0, 13.0), c, RIGHT | TAB, a);
    }
    let (rx, ry, rw, rh) = REFRESH;
    unsafe {
        chrome::tonal_pill(g, ui, rx, ry, rw, rh, Some(th.accent));
        icons::reset(g, rx + rw * 0.5, ry + rh * 0.5, 5.6, to_argb(th.accent, 0.96));
    }
}

fn metrics(g: *mut GpGraphics, ui: &Ui, t: &mut Texts, d: &Now, units: Units, h24: bool) {
    let th = &ui.theme;
    let items = weather_fmt::metric_pairs(d, units, h24, weather_fmt::now_minute(d));
    unsafe { chrome::tonal_panel(g, ui, 14.0, 90.0, 248.0, 32.0, 13.0) };
    let cw = 248.0 / 5.0;
    for (i, (label, value)) in items.iter().enumerate() {
        let x = 14.0 + i as f32 * cw;
        if i > 0 {
            unsafe { gfx::line(g, x, 95.0, x, 117.0, to_argb(th.text, 0.12), 1.0) };
        }
        let ldip = weather_fmt::fit_dip(label, cw - 4.0, 11.0);
        t.add(ui, label.as_str(), TEXT, 500, ldip, (x, 90.5, cw, 13.0), th.secondary, CENTER, PRI);
        let vdip = weather_fmt::fit_dip(value, cw - 4.0, 12.5);
        t.add(ui, value.as_str(), TEXT, 600, vdip, (x, 104.0, cw, 16.0), th.text, CENTER | TAB, PRI);
    }
}

fn hourly(g: *mut GpGraphics, ui: &Ui, t: &mut Texts, d: &Now, units: Units, h24: bool) {
    let th = &ui.theme;
    if d.hourly.is_empty() {
        return;
    }
    unsafe { chrome::tonal_panel(g, ui, 14.0, 127.0, 248.0, 45.0, 16.0) };
    let n = d.hourly.len().min(6);
    let cw = 240.0 / n as f32;
    for (i, h) in d.hourly.iter().take(6).enumerate() {
        let x = 18.0 + i as f32 * cw;
        let first = i == 0;
        if first {
            unsafe { chrome::tonal_pill(g, ui, x + 1.0, 129.0, cw - 2.0, 41.0, Some(th.accent)) };
        }
        let label = weather_fmt::hour_label(h.hour, h24);
        let l_dip = weather_fmt::fit_dip(&label, cw - 4.0, 10.5);
        t.add(ui, label, TEXT, if first { 600 } else { 500 }, l_dip, (x, 127.5, cw, 13.0), th.text, CENTER, if first { PRI } else { SEC });
        unsafe { weather_art::mini(g, ui, h.code, h.is_day, x + cw * 0.5, 146.5, 6.4) };
        let temp_s = weather_fmt::temp(h.temp_c, units);
        let t_dip = weather_fmt::fit_dip(&temp_s, cw - 4.0, 12.0);
        t.add(ui, temp_s, DISPLAY, 600, t_dip, (x, 153.5, cw, 15.0), th.text, CENTER | TAB, PRI);
    }
}

fn daily(g: *mut GpGraphics, ui: &Ui, t: &mut Texts, d: &Now, units: Units) {
    let th = &ui.theme;
    if d.days.is_empty() {
        return;
    }
    let days = &d.days[..d.days.len().min(5)];
    let (mut gmin, mut gmax) = (f64::INFINITY, f64::NEG_INFINITY);
    for day in days {
        gmin = gmin.min(day.min_c);
        gmax = gmax.max(day.max_c);
    }
    let span = (gmax - gmin).max(0.5);
    let names = timefmt::weekday_names();
    let cool = style::mix(th.accent, 0x00FF_9C5B, 0.55);
    let warm = style::mix(th.warn, 0x0040_A0FF, 0.55);
    for (i, day) in days.iter().enumerate() {
        let top = 176.0 + i as f32 * 18.8;
        let cy = top + 9.0;
        let label = day_label(i, day.weekday, &names);
        let label_dip = weather_fmt::fit_dip(&label, 44.0, 11.5);
        t.add(ui, label, TEXT, 600, label_dip, (18.0, top, 44.0, 18.0), th.text, LEFT, if i == 0 { PRI } else { SEC });
        unsafe { weather_art::mini(g, ui, day.code, !(i == 0 && !d.is_day), 78.0, cy, 6.4) };
        let lo = weather_fmt::temp(day.min_c, units);
        let lo_dip = weather_fmt::fit_dip(&lo, 29.0, 12.0);
        t.add(ui, lo, TEXT, 500, lo_dip, (90.0, top, 29.0, 18.0), th.text, RIGHT | TAB, SEC);
        let l = ((day.min_c - gmin) / span).clamp(0.0, 1.0) as f32;
        let r = ((day.max_c - gmin) / span).clamp(0.0, 1.0) as f32;
        let (bx, bw, by, bh) = (125.0, 91.0, cy - 2.3, 4.6);
        unsafe {
            gfx::fill_round(g, bx, by, bw, bh, 2.3, th.track);
            let x = (bx + l * bw).min(bx + bw - 6.0);
            let w = ((r - l) * bw).max(6.0).min(bx + bw - x);
            let (c0, c1) = (style::mix(cool, warm, l), style::mix(cool, warm, r));
            chrome::hgrad_round(g, x, by, w, bh, 2.3, to_argb(c0, 0.92), to_argb(c1, 0.96));
        }
        let hi = weather_fmt::temp(day.max_c, units);
        let hi_dip = weather_fmt::fit_dip(&hi, 38.0, 12.0);
        t.add(ui, hi, TEXT, 600, hi_dip, (222.0, top, 38.0, 18.0), th.text, RIGHT | TAB, PRI);
    }
}

pub fn draw(g: *mut GpGraphics, ui: &Ui, t: &mut Texts, snap: &Snap, d: &Now, units: Units, h24: bool, loc: &str) {
    hero(g, ui, t, snap, d, units, h24, loc);
    metrics(g, ui, t, d, units, h24);
    hourly(g, ui, t, d, units, h24);
    daily(g, ui, t, d, units);
}
