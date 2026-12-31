//! Large Calendar card: month navigation header, 6-row grid with adjacent-month days, week-number column
//! and the selected-day footer band (weekday, optional Hijri date, ISO week and day-of-year).

use windows_sys::Win32::Foundation::SYSTEMTIME;
use windows_sys::Win32::Graphics::GdiPlus::GpGraphics;
use winrust_common::style;
use winrust_common::widgets::Size;
use winrust_common::{t, tf};
use super::calendar_model::{self, Date};
use super::{hijri, timefmt};
use crate::chrome;
use crate::gfx;
use crate::text::{Texts, CENTER, LEFT, TAB};
use crate::theme::{to_argb, Ui, DISPLAY, MUT, PRI, SEC, TEXT};

pub const PAD: f32 = 14.0;
pub const GRID_Y: f32 = 67.0;
pub const ROW_H: f32 = 24.0;
const FOOTER_Y: f32 = 216.0;
const FOOTER_H: f32 = 46.0;

type Rect = (f32, f32, f32, f32);

pub fn prev_rect() -> Rect {
    (12.0, 9.0, 26.0, 26.0)
}

pub fn next_rect(cw: f32) -> Rect {
    (cw - 38.0, 9.0, 26.0, 26.0)
}

pub fn today_rect(cw: f32) -> Rect {
    (cw * 0.5 - 27.0, 33.0, 54.0, 16.5)
}

pub fn contains(r: Rect, x: f32, y: f32) -> bool {
    x >= r.0 && x <= r.0 + r.2 && y >= r.1 && y <= r.1 + r.3
}

/// Grid column origin and width; a compact `Wk` column sits on the left when enabled.
pub fn grid_cols(ui: &Ui, week_numbers: bool) -> (f32, f32) {
    if week_numbers {
        (36.0, (ui.cw - PAD - 36.0) / 7.0)
    } else {
        (PAD, (ui.cw - PAD * 2.0) / 7.0)
    }
}

pub fn cell_index(ui: &Ui, x: f32, y: f32, week_numbers: bool) -> Option<usize> {
    if y < GRID_Y {
        return None;
    }
    let (x0, colw) = grid_cols(ui, week_numbers);
    if x < x0 {
        return None;
    }
    let col = ((x - x0) / colw).floor() as i32;
    let row = ((y - GRID_Y) / ROW_H).floor() as i32;
    if !(0..7).contains(&col) || !(0..6).contains(&row) {
        return None;
    }
    Some(row as usize * 7 + col as usize)
}

fn fit(text: &str, width: f32, max_dip: f32) -> f32 {
    let n = text.chars().count().max(1) as f32;
    (width / (n * 0.55)).clamp(10.5, max_dip)
}

fn stamp(d: Date) -> SYSTEMTIME {
    let mut st: SYSTEMTIME = unsafe { std::mem::zeroed() };
    st.wYear = d.year as u16;
    st.wMonth = d.month as u16;
    st.wDay = d.day as u16;
    st
}

fn month_title(year: i32, month: i32) -> String {
    let s = timefmt::fmt_picture(&stamp(Date { year, month, day: 1 }), "MMMM yyyy");
    if s.is_empty() { format!("{month:02}/{year}") } else { s }
}

fn weekday_name(d: Date) -> String {
    let s = timefmt::fmt_picture(&stamp(d), "dddd");
    if !s.is_empty() {
        return s;
    }
    let names = timefmt::weekday_names();
    names[timefmt::weekday(d.year, d.month, d.day as i32) as usize % 7].clone()
}

fn today_word() -> &'static str {
    t!("Сегодня", "Today", ar: "اليوم", cs: "Dnes", ja: "今日", pt: "Hoje", zh: "今天", es: "Hoy", de: "Heute", fr: "Aujourd’hui", tr: "Bugün", tw: "今天", ko: "오늘", uk: "Сьогодні")
}

fn week_line(d: Date) -> String {
    let (_, week) = calendar_model::iso_week(d.year, d.month, d.day);
    let doy = calendar_model::day_of_year(d.year, d.month, d.day);
    let days = calendar_model::days_in_year(d.year);
    tf!(
        "Неделя {0} · День {1} из {2}",
        "Week {0} · Day {1} of {2}",
        ar: "الأسبوع {0} · اليوم {1} من {2}",
        cs: "Týden {0} · Den {1} z {2}",
        ja: "第{0}週 · {1}日目 / {2}",
        pt: "Semana {0} · Dia {1} de {2}",
        zh: "第 {0} 周 · 第 {1} 天，共 {2} 天",
        es: "Semana {0} · Día {1} de {2}",
        de: "Woche {0} · Tag {1} von {2}",
        fr: "Semaine {0} · Jour {1} sur {2}",
        tr: "Hafta {0} · {1}/{2}. gün",
        tw: "第 {0} 週 · 第 {1} 天，共 {2} 天",
        ko: "{0}주차 · {1}일째 / {2}일",
        uk: "Тиждень {0} · День {1} з {2}",
        week,
        doy,
        days
    )
}

fn chevron(g: *mut GpGraphics, ui: &Ui, r: Rect, left: bool) {
    let th = &ui.theme;
    let (cx, cy) = (r.0 + r.2 * 0.5, r.1 + r.3 * 0.5);
    let d = if left { -1.0 } else { 1.0 };
    let pts = [(cx - d * 2.6, cy - 4.2), (cx + d * 1.6, cy), (cx - d * 2.6, cy + 4.2)];
    unsafe {
        chrome::tonal_pill(g, ui, r.0, r.1, r.2, r.3, None);
        gfx::polyline(g, &pts, to_argb(th.text, SEC), 1.7);
    }
}

fn header(g: *mut GpGraphics, ui: &Ui, t: &mut Texts, cursor: Date, today: Date) {
    let th = &ui.theme;
    let prev = prev_rect();
    let next = next_rect(ui.cw);
    chevron(g, ui, prev, true);
    chevron(g, ui, next, false);
    let title = month_title(cursor.year, cursor.month);
    let title_dip = fit(&title, ui.cw - 90.0, 14.2);
    t.add(ui, title.as_str(), TEXT, 600, title_dip, (40.0, 8.0, ui.cw - 80.0, 26.0), th.text, CENTER | TAB, PRI);
    if (cursor.year, cursor.month) != (today.year, today.month) {
        let r = today_rect(ui.cw);
        unsafe { chrome::tonal_pill(g, ui, r.0, r.1, r.2, r.3, Some(th.accent)) };
        t.add(ui, today_word(), TEXT, 600, 10.5, (r.0 + 2.0, r.1, r.2 - 4.0, r.3), th.text, CENTER, PRI);
    }
}

fn weekday_header(ui: &Ui, t: &mut Texts, week_numbers: bool) {
    let th = &ui.theme;
    let first = timefmt::first_weekday();
    let names = timefmt::weekday_order(first);
    let (x0, colw) = grid_cols(ui, week_numbers);
    if week_numbers {
        t.add(ui, t!("Нед", "Wk", ar: "أسب", cs: "Týd", ja: "週", pt: "Sem", zh: "周", es: "Sem", de: "KW", fr: "Sem", tr: "Hf", tw: "週", ko: "주", uk: "Тиж"), TEXT, 600, 10.5, (PAD, 50.5, 20.0, 14.0), th.text, CENTER, MUT);
    }
    for (i, name) in names.iter().enumerate() {
        let wd = (first as usize + i) % 7;
        let alpha = if wd >= 5 { MUT } else { SEC };
        let dip = fit(name, colw - 2.0, 11.0);
        t.add(ui, name.as_str(), TEXT, 600, dip, (x0 + i as f32 * colw, 50.5, colw, 14.0), th.text, CENTER, alpha);
    }
}

fn grid(g: *mut GpGraphics, ui: &Ui, t: &mut Texts, cursor: Date, today: Date, week_numbers: bool) {
    let th = &ui.theme;
    let first = timefmt::first_weekday();
    let cells = calendar_model::grid_cells(cursor.year, cursor.month, first);
    let (x0, colw) = grid_cols(ui, week_numbers);
    if week_numbers {
        for row in 0..6 {
            let slice = &cells[row * 7..row * 7 + 7];
            let monday = slice.iter().find(|c| timefmt::weekday(c.date.year, c.date.month, c.date.day as i32) == 0)
                .map_or(slice[0].date, |c| c.date);
            let (_, week) = calendar_model::iso_week(monday.year, monday.month, monday.day);
            let y = GRID_Y + row as f32 * ROW_H;
            let alpha = if row == 0 { SEC } else { MUT };
            t.add(ui, format!("{week}"), TEXT, 500, 10.5, (PAD, y, 20.0, ROW_H), th.text, CENTER | TAB, alpha);
        }
    }
    for (idx, cell) in cells.iter().enumerate() {
        let col = idx % 7;
        let row = idx / 7;
        let cx = x0 + col as f32 * colw + colw * 0.5;
        let cy = GRID_Y + row as f32 * ROW_H + ROW_H * 0.5;
        let is_today = cell.date == today;
        let is_sel = cell.date == cursor;
        if is_today && !is_sel {
            unsafe {
                gfx::stroke_circle(g, cx, cy, 9.6, 1.4, to_argb(th.accent, 0.86));
                gfx::fill_circle(g, cx, cy + 10.7, 1.1, to_argb(th.accent, 0.92));
            }
        }
        if is_sel {
            if th.square {
                unsafe { gfx::fill_round(g, cx - 10.0, cy - 10.0, 20.0, 20.0, 3.0, to_argb(th.accent, 0.96)) };
            } else {
                unsafe { gfx::fill_circle(g, cx, cy, 10.1, to_argb(th.accent, 0.96)) };
            }
            if is_today {
                unsafe { gfx::stroke_circle(g, cx, cy, 11.8, 1.0, to_argb(th.accent, 0.55)) };
            }
        }
        let (color, alpha) = if is_sel {
            (style::on_accent(), 1.0)
        } else if is_today {
            (th.text, PRI)
        } else if cell.in_month {
            (th.secondary, PRI)
        } else {
            (th.muted, PRI)
        };
        let weight = if is_sel || is_today { 700 } else { 500 };
        let dip = fit(&cell.date.day.to_string(), colw - 4.0, 11.5);
        t.add(ui, format!("{}", cell.date.day), TEXT, weight, dip, (cx - colw * 0.5, cy - 11.0, colw, 22.0), color, CENTER | TAB, alpha);
    }
}

fn footer(g: *mut GpGraphics, ui: &Ui, t: &mut Texts, cursor: Date, show_hijri: bool) {
    let th = &ui.theme;
    let (x, w) = (PAD, ui.cw - PAD * 2.0);
    unsafe { chrome::tonal_panel(g, ui, x, FOOTER_Y, w, FOOTER_H, 15.0) };
    let (cx, cy, r) = (x + 21.0, FOOTER_Y + FOOTER_H * 0.5, 13.0);
    unsafe {
        if th.square {
            gfx::fill_round(g, cx - r, cy - r, r * 2.0, r * 2.0, 4.0, to_argb(th.accent, 0.95));
        } else {
            gfx::fill_circle(g, cx, cy, r, to_argb(th.accent, 0.95));
        }
    }
    t.add(ui, format!("{}", cursor.day), DISPLAY, 700, 14.0, (cx - r - 2.0, cy - r, (r + 2.0) * 2.0, r * 2.0), style::on_accent(), CENTER | TAB, 1.0);
    let tx = x + 44.0;
    let tw = w - 44.0 - 10.0;
    let weekday = weekday_name(cursor);
    let week = week_line(cursor);
    if show_hijri {
        let hy = hijri::format_long(cursor.year, cursor.month, cursor.day as i32);
        t.add(ui, weekday.as_str(), TEXT, 700, fit(&weekday, tw, 11.5), (tx, FOOTER_Y + 3.0, tw, 14.0), th.text, LEFT, PRI);
        t.add(ui, hy.as_str(), TEXT, 500, fit(&hy, tw, 11.0), (tx, FOOTER_Y + 17.0, tw, 14.0), th.text, LEFT, SEC);
        t.add(ui, week.as_str(), TEXT, 500, fit(&week, tw, 11.0), (tx, FOOTER_Y + 31.0, tw, 13.0), th.text, LEFT | TAB, MUT);
    } else {
        t.add(ui, weekday.as_str(), TEXT, 700, fit(&weekday, tw, 11.5), (tx, FOOTER_Y + 9.0, tw, 16.0), th.text, LEFT, PRI);
        t.add(ui, week.as_str(), TEXT, 500, fit(&week, tw, 11.0), (tx, FOOTER_Y + 26.0, tw, 14.0), th.text, LEFT | TAB, MUT);
    }
}

pub fn draw_tall(g: *mut GpGraphics, ui: &Ui, t: &mut Texts, now: &SYSTEMTIME, cursor: Date, show_hijri: bool, week_numbers: bool) {
    debug_assert_eq!(ui.size, Size::Tall);
    let today = Date { year: now.wYear as i32, month: now.wMonth as i32, day: now.wDay as u32 };
    header(g, ui, t, cursor, today);
    weekday_header(ui, t, week_numbers);
    grid(g, ui, t, cursor, today, week_numbers);
    footer(g, ui, t, cursor, show_hijri);
}
