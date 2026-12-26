//! Clock widget: local time with a muted AM/PM pill, greeting and date pills, seconds rail and a 2x2 city grid.

use windows_sys::Win32::Graphics::GdiPlus::GpGraphics;
use winrust_common::widgets::Size;
use winrust_common::t;
use super::timefmt;
use crate::chrome;
use crate::gfx;
use crate::icons;
use crate::text::{Texts, CENTER, LEFT, RIGHT, TAB};
use crate::theme::{moon_color, to_argb, Ui, DISPLAY, MUT, PRI, SEC, TEXT};

fn greeting(hour: u16) -> &'static str {
    if (5..12).contains(&hour) {
        t!("Доброе утро", "Good morning", ja: "おはようございます", pt: "Bom dia", zh: "早上好", es: "Buenos días", de: "Guten Morgen", fr: "Bonjour", tr: "Günaydın", tw: "早安", ko: "좋은 아침입니다", uk: "Доброго ранку")
    } else if (12..18).contains(&hour) {
        t!("Добрый день", "Good afternoon", ja: "こんにちは", pt: "Boa tarde", zh: "下午好", es: "Buenas tardes", de: "Guten Tag", fr: "Bon après-midi", tr: "İyi günler", tw: "午安", ko: "좋은 오후입니다", uk: "Доброго дня")
    } else {
        t!("Добрый вечер", "Good evening", ja: "こんばんは", pt: "Boa noite", zh: "晚上好", es: "Buenas noches", de: "Guten Abend", fr: "Bonsoir", tr: "İyi akşamlar", tw: "晚安", ko: "좋은 저녁입니다", uk: "Доброго вечора")
    }
}

fn cities() -> [(&'static str, i32); 4] {
    [
        (t!("Лос-Анджелес", "Los Angeles", ja: "ロサンゼルス", pt: "Los Angeles", zh: "洛杉矶", es: "Los Ángeles", de: "Los Angeles", fr: "Los Angeles", tr: "Los Angeles", tw: "洛杉磯", ko: "로스앤젤레스", uk: "Лос-Анджелес"), -8),
        (t!("Лондон", "London", ja: "ロンドン", pt: "Londres", zh: "伦敦", es: "Londres", de: "London", fr: "Londres", tr: "Londra", tw: "倫敦", ko: "런던", uk: "Лондон"), 0),
        (t!("Париж", "Paris", ja: "パリ", pt: "Paris", zh: "巴黎", es: "París", de: "Paris", fr: "Paris", tr: "Paris", tw: "巴黎", ko: "파리", uk: "Париж"), 1),
        (t!("Токио", "Tokyo", ja: "東京", pt: "Tóquio", zh: "东京", es: "Tokio", de: "Tokio", fr: "Tokyo", tr: "Tokyo", tw: "東京", ko: "도쿄", uk: "Токіо"), 9),
    ]
}

fn seconds_rail(g: *mut GpGraphics, ui: &Ui, x: f32, y: f32, w: f32, now: &windows_sys::Win32::Foundation::SYSTEMTIME) {
    let frac = ((now.wSecond as f32 + now.wMilliseconds as f32 / 1000.0) / 60.0).clamp(0.0, 1.0);
    let th = &ui.theme;
    unsafe {
        gfx::fill_round(g, x, y, w, 2.0, 1.0, th.track);
        let fw = (w * frac).max(2.0).min(w);
        gfx::fill_round(g, x, y, fw, 2.0, 1.0, to_argb(th.accent, 0.76));
    }
}

fn marker_pill(g: *mut GpGraphics, ui: &Ui, t: &mut Texts, x: f32, y: f32, w: f32, h: f32, marker: &str) {
    if marker.is_empty() {
        return;
    }
    let th = &ui.theme;
    unsafe { chrome::tonal_pill(g, ui, x, y, w, h, None) };
    t.add(ui, marker, TEXT, 600, h * 0.48, (x, y, w, h), th.text, CENTER, MUT);
}

fn text_pill(g: *mut GpGraphics, ui: &Ui, t: &mut Texts, x: f32, y: f32, w: f32, h: f32, text: &str, dip: f32, alpha: f32) {
    let th = &ui.theme;
    unsafe { chrome::tonal_pill(g, ui, x, y, w, h, None) };
    t.add(ui, text, TEXT, 500, dip, (x + 4.0, y, w - 8.0, h), th.text, CENTER, alpha);
}

fn city_grid(g: *mut GpGraphics, ui: &Ui, t: &mut Texts, h24: bool) {
    let th = &ui.theme;
    let utc = timefmt::utc_now();
    let names = cities();
    let (cw, ch) = (114.0, 54.0);
    for (i, (name, off)) in names.iter().enumerate() {
        let col = i % 2;
        let row = i / 2;
        let x = 18.0 + col as f32 * (cw + 12.0);
        let y = 148.0 + row as f32 * (ch + 6.0);
        unsafe { chrome::tonal_panel(g, ui, x, y, cw, ch, 16.0) };
        let st = timefmt::shift_hours(&utc, *off);
        let day = (6..18).contains(&st.wHour);
        t.add(ui, *name, TEXT, 500, 8.8, (x + 12.0, y + 7.0, 74.0, 14.0), th.text, LEFT, SEC);
        t.add(ui, timefmt::fmt_time_in(&st, h24), DISPLAY, 600, 14.0, (x + 12.0, y + 23.0, 94.0, 24.0), th.text, LEFT | TAB, PRI);
        let (ix, iy, ir) = (x + cw - 19.0, y + 15.0, 8.0);
        unsafe {
            if day {
                icons::sun(g, ix, iy, ir, to_argb(th.warn, 0.96));
            } else {
                icons::moon(g, ix, iy, ir * 0.95, to_argb(moon_color(th), 0.92));
            }
        }
    }
}

pub fn draw(g: *mut GpGraphics, ui: &Ui, t: &mut Texts) {
    let now = timefmt::now();
    let h24 = crate::app::clock_24h();
    let (time, marker) = timefmt::fmt_time_split(&now, h24);
    let hello = greeting(now.wHour);
    let date = timefmt::fmt_date_short(&now);
    let wd = timefmt::fmt_picture(&now, "ddd");
    let date_line = format!("{wd} {date}");
    let th = &ui.theme;
    match ui.size {
        Size::One => {
            if h24 {
                t.add(ui, time.as_str(), DISPLAY, 600, 39.0, (4.0, 18.0, ui.cw - 8.0, 48.0), th.text, CENTER | TAB, PRI);
            } else {
                t.add(ui, time.as_str(), DISPLAY, 600, 31.0, (8.0, 20.0, 84.0, 44.0), th.text, RIGHT | TAB, PRI);
                marker_pill(g, ui, t, 96.0, 34.0, 24.0, 17.0, marker.as_str());
            }
            text_pill(g, ui, t, 10.0, 66.0, 112.0, 20.0, hello, 9.0, SEC);
            text_pill(g, ui, t, 16.0, 90.0, 100.0, 20.0, date_line.as_str(), 9.2, PRI);
            seconds_rail(g, ui, 10.0, 120.0, 112.0, &now);
        }
        Size::Wide => {
            if h24 {
                t.add(ui, time.as_str(), DISPLAY, 600, 52.0, (14.0, 16.0, 150.0, 72.0), th.text, LEFT | TAB, PRI);
            } else {
                t.add(ui, time.as_str(), DISPLAY, 600, 38.0, (14.0, 16.0, 118.0, 72.0), th.text, RIGHT | TAB, PRI);
                marker_pill(g, ui, t, 136.0, 44.0, 28.0, 20.0, marker.as_str());
            }
            text_pill(g, ui, t, 172.0, 30.0, 90.0, 26.0, hello, 9.4, SEC);
            text_pill(g, ui, t, 172.0, 60.0, 90.0, 26.0, date_line.as_str(), 9.0, PRI);
            seconds_rail(g, ui, 14.0, 120.0, ui.cw - 28.0, &now);
        }
        Size::Tall => {
            if h24 {
                t.add(ui, time.as_str(), DISPLAY, 600, 62.0, (18.0, 16.0, 188.0, 78.0), th.text, LEFT | TAB, PRI);
            } else {
                t.add(ui, time.as_str(), DISPLAY, 600, 46.0, (18.0, 16.0, 160.0, 78.0), th.text, RIGHT | TAB, PRI);
                marker_pill(g, ui, t, 184.0, 46.0, 32.0, 22.0, marker.as_str());
            }
            text_pill(g, ui, t, 18.0, 98.0, 114.0, 24.0, hello, 10.0, SEC);
            text_pill(g, ui, t, 138.0, 98.0, 120.0, 24.0, date_line.as_str(), 9.5, PRI);
            seconds_rail(g, ui, 18.0, 131.0, 240.0, &now);
            city_grid(g, ui, t, h24);
        }
    }
}
