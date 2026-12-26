//! Calendar widget: today in compact sizes, the month grid with a Hijri badge, a circular selected day and a distinct today marker.

use std::sync::Mutex;
use windows_sys::Win32::Graphics::GdiPlus::GpGraphics;
use winrust_common::style;
use winrust_common::widgets::{Kind, Size};
use super::hijri;
use super::{lock, notify, timefmt};
use crate::chrome;
use crate::gfx;
use crate::text::{Texts, CENTER, LEFT, TAB};
use crate::theme::{to_argb, Ui, DISPLAY, MUT, PRI, SEC, TEXT};

const X0: f32 = 14.0;
const GY: f32 = 77.0;
const ROW_H: f32 = 29.5;

static SELECTED: Mutex<Option<u32>> = Mutex::new(None);

pub fn select(day: u32) {
    *lock(&SELECTED) = Some(day.clamp(1, 31));
    notify(Kind::Calendar);
}

pub fn reset_selection() {
    *lock(&SELECTED) = None;
}

fn selected(today: u16, year: i32, month: i32) -> u32 {
    let days = timefmt::days_in_month(year, month);
    lock(&SELECTED).map_or(today as u32, |d| d.clamp(1, days))
}

/// Day number under `(x, y)` in the 2x2 month grid, in card-relative DIP.
pub fn hit(ui: &Ui, x: f32, y: f32) -> Option<u32> {
    if ui.size != Size::Tall || x < X0 || y < GY {
        return None;
    }
    let now = timefmt::now();
    let colw = (ui.cw - 28.0) / 7.0;
    let col = ((x - X0) / colw).floor();
    let row = ((y - GY) / ROW_H).floor();
    if col < 0.0 || col > 6.0 || row < 0.0 {
        return None;
    }
    let idx = row as usize * 7 + col as usize;
    let cells = timefmt::month_cells(now.wYear as i32, now.wMonth as i32, timefmt::first_weekday());
    cells.get(idx).copied().flatten()
}

fn day_badge(g: *mut GpGraphics, ui: &Ui, t: &mut Texts, cx: f32, cy: f32, r: f32, today: u16, dip: f32) {
    let th = &ui.theme;
    unsafe { gfx::fill_circle(g, cx, cy, r, to_argb(th.accent, 0.95)) };
    t.add(ui, format!("{today}"), DISPLAY, 700, dip, (cx - r - 8.0, cy - r, (r + 8.0) * 2.0, r * 2.0), style::on_accent(), CENTER | TAB, 1.0);
}

fn hijri_pill(g: *mut GpGraphics, ui: &Ui, t: &mut Texts, x: f32, y: f32, w: f32, h: f32, text: &str, dip: f32) {
    let th = &ui.theme;
    unsafe { chrome::tonal_pill(g, ui, x, y, w, h, Some(th.accent)) };
    t.add(ui, text, TEXT, 500, dip, (x + 6.0, y, w - 12.0, h), th.text, CENTER | TAB, PRI);
}

pub fn draw(g: *mut GpGraphics, ui: &Ui, t: &mut Texts) {
    let now = timefmt::now();
    let th = &ui.theme;
    let (year, month, today) = (now.wYear as i32, now.wMonth as i32, now.wDay);
    let sel = selected(today, year, month);
    let show_hijri = crate::app::calendar_hijri();
    match ui.size {
        Size::Tall => draw_month(g, ui, t, &now, year, month, today, sel, show_hijri),
        Size::Wide => {
            day_badge(g, ui, t, 50.0, 60.0, 31.0, today, 42.0);
            let wd = timefmt::fmt_picture(&now, "dddd");
            let my = timefmt::fmt_picture(&now, "MMMM yyyy");
            t.add(ui, wd, TEXT, 600, 15.0, (96.0, 22.0, ui.cw - 110.0, 22.0), th.text, LEFT, PRI);
            t.add(ui, my, TEXT, 500, 11.5, (96.0, 46.0, ui.cw - 110.0, 18.0), th.text, LEFT | TAB, SEC);
            if show_hijri {
                let hy = hijri::format(year, month, today as i32);
                hijri_pill(g, ui, t, 96.0, 74.0, 164.0, 24.0, &hy, 9.0);
            } else {
                unsafe { gfx::fill_round(g, 96.0, 82.0, 120.0, 3.0, 1.5, to_argb(th.accent, 0.86)) };
            }
        }
        Size::One => {
            let cy = if show_hijri { 38.0 } else { 48.0 };
            day_badge(g, ui, t, ui.cw * 0.5, cy, 24.0, today, 30.0);
            let wd = timefmt::fmt_picture(&now, "ddd");
            let mn = timefmt::fmt_picture(&now, "MMM yyyy");
            t.add(ui, wd, TEXT, 600, 10.0, (6.0, cy + 29.0, ui.cw - 12.0, 16.0), th.text, CENTER, PRI);
            if show_hijri {
                t.add(ui, mn, TEXT, 500, 8.6, (6.0, cy + 44.0, ui.cw - 12.0, 14.0), th.text, CENTER | TAB, SEC);
                let hy = hijri::format(year, month, today as i32);
                hijri_pill(g, ui, t, 10.0, cy + 61.0, ui.cw - 20.0, 20.0, &hy, 7.8);
            } else {
                unsafe { chrome::tonal_pill(g, ui, 16.0, cy + 44.0, ui.cw - 32.0, 24.0, None) };
                t.add(ui, mn, TEXT, 500, 9.2, (18.0, cy + 44.0, ui.cw - 36.0, 24.0), th.text, CENTER | TAB, SEC);
            }
        }
    }
}

#[allow(clippy::too_many_arguments)]
fn draw_month(g: *mut GpGraphics, ui: &Ui, t: &mut Texts, now: &windows_sys::Win32::Foundation::SYSTEMTIME, year: i32, month: i32, today: u16, sel: u32, show_hijri: bool) {
    let th = &ui.theme;
    let title = timefmt::fmt_picture(now, "MMMM yyyy");
    let pill_w = 112.0;
    let pill_x = ui.cw - 14.0 - pill_w;
    let title_w = if show_hijri { pill_x - 20.0 } else { ui.cw - 30.0 };
    t.add(ui, title, TEXT, 600, 14.5, (16.0, 20.0, title_w, 28.0), th.text, LEFT, PRI);
    if show_hijri {
        let hy = hijri::format(year, month, sel as i32);
        hijri_pill(g, ui, t, pill_x, 19.0, pill_w, 26.0, &hy, 8.6);
    }
    let first = timefmt::first_weekday();
    let names = timefmt::weekday_order(first);
    let colw = (ui.cw - 28.0) / 7.0;
    for (i, name) in names.iter().enumerate() {
        let alpha = if i == 0 || i == 6 { MUT } else { SEC };
        t.add(ui, name.as_str(), TEXT, 600, 9.5, (X0 + i as f32 * colw, GY - 24.0, colw, 16.0), th.text, CENTER, alpha);
    }
    let cells = timefmt::month_cells(year, month, first);
    for (idx, cell) in cells.iter().enumerate() {
        let Some(day) = cell else { continue };
        let col = idx % 7;
        let row = idx / 7;
        let cx = X0 + col as f32 * colw + colw * 0.5;
        let cy = GY + row as f32 * ROW_H + ROW_H * 0.5;
        let is_today = *day == today as u32;
        let is_sel = *day == sel;
        if is_today && !is_sel {
            unsafe {
                gfx::stroke_circle(g, cx, cy, 10.5, 1.4, to_argb(th.accent, 0.85));
                gfx::fill_circle(g, cx, cy + 13.0, 1.4, to_argb(th.accent, 0.9));
            }
        }
        if is_sel {
            if th.square {
                unsafe { gfx::fill_round(g, cx - 11.0, cy - 11.0, 22.0, 22.0, 3.0, to_argb(th.accent, 0.96)) };
            } else {
                unsafe { gfx::fill_circle(g, cx, cy, 11.2, to_argb(th.accent, 0.96)) };
            }
            if is_today {
                unsafe { gfx::stroke_circle(g, cx, cy, 13.4, 1.0, to_argb(th.accent, 0.55)) };
            }
        }
        let color = if is_sel { style::on_accent() } else { th.text };
        let weight = if is_sel || is_today { 700 } else { 500 };
        let alpha = if is_sel || is_today { 1.0 } else { 0.90 };
        t.add(ui, format!("{day}"), TEXT, weight, 11.5, (cx - colw * 0.5, cy - 11.0, colw, 22.0), color, CENTER | TAB, alpha);
    }
}
