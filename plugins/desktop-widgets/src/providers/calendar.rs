//! Calendar widget: today in compact sizes, and the navigable month grid with a rich selected-day footer band.

use std::sync::Mutex;
use windows_sys::Win32::Graphics::GdiPlus::GpGraphics;
use winrust_common::style;
use winrust_common::widgets::{Kind, Size};
use super::calendar_model::{self, Date};
use super::{calendar_view, hijri, lock, notify, timefmt};
use crate::chrome;
use crate::gfx;
use crate::text::{Texts, CENTER, LEFT, TAB};
use crate::theme::{to_argb, Ui, DISPLAY, PRI, SEC, TEXT};

static CURSOR: Mutex<Option<Date>> = Mutex::new(None);

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Hit {
    Prev,
    Next,
    Today,
    Day(Date),
}

fn today_of(now: &windows_sys::Win32::Foundation::SYSTEMTIME) -> Date {
    Date { year: now.wYear as i32, month: now.wMonth as i32, day: now.wDay as u32 }
}

fn cursor(today: Date) -> Date {
    lock(&CURSOR).map_or(today, |d| calendar_model::date(d.year, d.month, d.day))
}

fn set_cursor(d: Date) {
    *lock(&CURSOR) = Some(calendar_model::date(d.year, d.month, d.day));
    notify(Kind::Calendar);
}

pub fn reset_selection() {
    *lock(&CURSOR) = None;
}

pub fn apply(hit: Hit) {
    let now = timefmt::now();
    let today = today_of(&now);
    let cur = cursor(today);
    match hit {
        Hit::Prev => set_cursor(calendar_model::step_date_month(cur, -1)),
        Hit::Next => set_cursor(calendar_model::step_date_month(cur, 1)),
        Hit::Today => {
            *lock(&CURSOR) = None;
            notify(Kind::Calendar);
        }
        Hit::Day(d) => set_cursor(d),
    }
}

/// Navigation or day under `(x, y)` in the 2x2 month grid, in card-relative DIP.
pub fn hit(ui: &Ui, x: f32, y: f32) -> Option<Hit> {
    if ui.size != Size::Tall {
        return None;
    }
    let now = timefmt::now();
    let today = today_of(&now);
    let cur = cursor(today);
    if calendar_view::contains(calendar_view::prev_rect(), x, y) {
        return Some(Hit::Prev);
    }
    if calendar_view::contains(calendar_view::next_rect(ui.cw), x, y) {
        return Some(Hit::Next);
    }
    if (cur.year, cur.month) != (today.year, today.month) && calendar_view::contains(calendar_view::today_rect(ui.cw), x, y) {
        return Some(Hit::Today);
    }
    let week_numbers = crate::app::calendar_week_numbers();
    let idx = calendar_view::cell_index(ui, x, y, week_numbers)?;
    let cells = calendar_model::grid_cells(cur.year, cur.month, timefmt::first_weekday());
    cells.get(idx).map(|c| Hit::Day(c.date))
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
    let show_hijri = crate::app::calendar_hijri();
    match ui.size {
        Size::Tall => {
            let cur = cursor(today_of(&now));
            calendar_view::draw_tall(g, ui, t, &now, cur, show_hijri, crate::app::calendar_week_numbers());
        }
        Size::Wide => {
            day_badge(g, ui, t, 50.0, 60.0, 31.0, today, 42.0);
            let wd = timefmt::fmt_picture(&now, "dddd");
            let my = timefmt::fmt_picture(&now, "MMMM yyyy");
            t.add(ui, wd, TEXT, 600, 15.0, (96.0, 22.0, ui.cw - 110.0, 22.0), th.text, LEFT, PRI);
            t.add(ui, my, TEXT, 500, 11.5, (96.0, 46.0, ui.cw - 110.0, 18.0), th.text, LEFT | TAB, SEC);
            if show_hijri {
                let hy = hijri::format(year, month, today as i32);
                hijri_pill(g, ui, t, 96.0, 74.0, 164.0, 24.0, &hy, 11.0);
            } else {
                unsafe { gfx::fill_round(g, 96.0, 82.0, 120.0, 3.0, 1.5, to_argb(th.accent, 0.86)) };
            }
        }
        Size::One => {
            let cy = if show_hijri { 34.0 } else { 44.0 };
            day_badge(g, ui, t, ui.cw * 0.5, cy, 24.0, today, 30.0);
            let wd = timefmt::fmt_picture(&now, "ddd");
            let mn = timefmt::fmt_picture(&now, "MMM yyyy");
            t.add(ui, wd, TEXT, 600, 11.0, (6.0, cy + 28.0, ui.cw - 12.0, 16.0), th.text, CENTER, PRI);
            if show_hijri {
                t.add(ui, mn, TEXT, 500, 11.0, (6.0, cy + 44.0, ui.cw - 12.0, 15.0), th.text, CENTER | TAB, SEC);
                let hy = hijri::format_compact(year, month, today as i32);
                hijri_pill(g, ui, t, 10.0, cy + 60.0, ui.cw - 20.0, 20.0, &hy, 11.0);
            } else {
                unsafe { chrome::tonal_pill(g, ui, 16.0, cy + 44.0, ui.cw - 32.0, 24.0, None) };
                t.add(ui, mn, TEXT, 500, 11.0, (18.0, cy + 44.0, ui.cw - 36.0, 24.0), th.text, CENTER | TAB, SEC);
            }
        }
    }
}
