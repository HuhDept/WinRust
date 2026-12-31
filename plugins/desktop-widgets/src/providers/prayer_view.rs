//! Paints the Prayer Times card in three sizes: compact countdown and five-segment bar, wide upcoming strip,
//! and large split band with the solar arc.

use windows_sys::Win32::Foundation::SYSTEMTIME;
use windows_sys::Win32::Graphics::GdiPlus::GpGraphics;
use winrust_common::widgets::Size;
use winrust_common::t;
use super::{prayer, prayer_art, prayer_fmt, prayer_solar, timefmt};
use crate::chrome;
use crate::gfx;
use crate::icons;
use crate::text::{Texts, CENTER, LEFT, TAB};
use crate::theme::{to_argb, Ui, DISPLAY, PRI, SEC, TEXT};

fn empty_sub() -> &'static str {
    t!(
        "Проверьте координаты и метод расчёта",
        "Check coordinates and calculation method",
        ja: "座標と計算方法を確認してください",
        pt: "Verifique as coordenadas e o método",
        zh: "请检查坐标和计算方法",
        es: "Comprueba las coordenadas y el método",
        de: "Koordinaten und Methode prüfen",
        fr: "Vérifiez les coordonnées et la méthode",
        tr: "Koordinaten ve yöntemi kontrol edin",
        tw: "請檢查座標與計算方式",
        ko: "좌표와 계산 방법을 확인하세요",
        uk: "Перевірте координати та метод розрахунку"
    )
}

/// Locale-correct clock time for a decimal hour, with the 12-hour marker when the user chose it.
fn clock_label(h: f64, h24: bool) -> String {
    let total = ((h.rem_euclid(24.0) * 60.0).round() as u32) % (24 * 60);
    let mut st: SYSTEMTIME = unsafe { std::mem::zeroed() };
    st.wYear = 2000;
    st.wMonth = 1;
    st.wDay = 1;
    st.wHour = (total / 60) as u16;
    st.wMinute = (total % 60) as u16;
    timefmt::fmt_time_in(&st, h24)
}

fn header(g: *mut GpGraphics, ui: &Ui, t: &mut Texts, now: &SYSTEMTIME, m: f32, y: f32, dip: f32, loc: &str) {
    let th = &ui.theme;
    let amber = prayer_art::amber(th);
    let date = timefmt::fmt_picture(now, "MMM d");
    let hijri = prayer_fmt::hijri_short(now.wYear as i32, now.wMonth as i32, now.wDay as i32);
    let date_w = 48.0;
    t.add(ui, date, TEXT, 600, dip, (m, y, date_w, 17.0), amber, LEFT | TAB, PRI);
    let moon_x = m + date_w + 6.0;
    unsafe { icons::moon(g, moon_x, y + 8.5, 3.4, to_argb(amber, 0.96)) };
    let hx = m + date_w + 14.0;
    let chip_w = 96.0;
    let chip_x = ui.cw - m - chip_w;
    let text_w = (chip_x - 8.0 - hx).max(40.0);
    t.add(ui, hijri, TEXT, 600, dip, (hx, y, text_w, 17.0), amber, LEFT | TAB, PRI);
    unsafe { chrome::tonal_pill(g, ui, chip_x, y - 1.0, chip_w, 20.0, None) };
    t.add(ui, format!("↗ {loc}"), TEXT, 500, 11.0, (chip_x + 4.0, y - 1.0, chip_w - 8.0, 20.0), th.text, CENTER, SEC);
}

struct Strip {
    x: f32,
    w: f32,
    code_y: f32,
    code_h: f32,
    time_y: f32,
    time_h: f32,
    code_dip: f32,
    time_dip: f32,
    dot_y: f32,
}

fn strip(g: *mut GpGraphics, ui: &Ui, t: &mut Texts, times: &[f64; 6], next: usize, now_h: f64, h24: bool, s: &Strip) {
    let th = &ui.theme;
    let codes = prayer_fmt::codes();
    let col_w = s.w / 6.0;
    for i in 0..6 {
        let x = s.x + i as f32 * col_w;
        let is_next = i == next;
        let past = times[i] < now_h && !is_next;
        let (code_a, time_a, weight) = if is_next {
            (PRI, PRI, 700)
        } else if past {
            (SEC, SEC, 500)
        } else {
            (SEC, SEC, 600)
        };
        t.add(ui, codes[i], TEXT, if is_next { 700 } else { 600 }, s.code_dip, (x, s.code_y, col_w, s.code_h), th.text, CENTER, code_a);
        let time = prayer_fmt::fmt_short(times[i], h24);
        t.add(ui, time, DISPLAY, weight, s.time_dip, (x, s.time_y, col_w, s.time_h), th.text, CENTER | TAB, time_a);
        if is_next {
            unsafe { chrome::dot(g, x + col_w * 0.5, s.dot_y, 2.0, prayer_art::emerald(th)) };
        }
    }
}

fn draw_small(g: *mut GpGraphics, ui: &Ui, t: &mut Texts, times: &[f64; 6], next: usize, secs: u32, now: &SYSTEMTIME, h24: bool) {
    let th = &ui.theme;
    let names = prayer_fmt::names();
    let amber = prayer_art::amber(th);
    let em = prayer_art::emerald(th);
    let date = timefmt::fmt_picture(now, "MMM d");
    let hijri = prayer_fmt::hijri_short(now.wYear as i32, now.wMonth as i32, now.wDay as i32);
    t.add(ui, date, TEXT, 600, 11.0, (10.0, 5.5, 42.0, 16.0), amber, LEFT | TAB, PRI);
    unsafe { icons::moon(g, 55.0, 13.5, 2.9, to_argb(amber, 0.96)) };
    t.add(ui, hijri, TEXT, 600, 11.0, (61.0, 5.5, 63.0, 16.0), amber, LEFT | TAB, PRI);
    unsafe { prayer_art::prayer_icon(g, next, 30.0, 48.0, 12.5, to_argb(em, 0.97)) };
    t.add(ui, names[next], TEXT, 600, 11.5, (48.0, 27.0, 76.0, 17.0), th.text, LEFT, PRI);
    let time = clock_label(times[next], h24);
    let time_dip = prayer_fmt::fit_dip(&time, 76.0, 17.5);
    t.add(ui, time, DISPLAY, 600, time_dip, (48.0, 42.0, 76.0, 24.0), th.text, LEFT | TAB, PRI);
    let cd = prayer_fmt::countdown(secs);
    let cd_dip = prayer_fmt::fit_dip(&cd, 116.0, 18.2);
    t.add(ui, cd, DISPLAY, 700, cd_dip, (8.0, 68.0, 116.0, 25.0), th.text, CENTER | TAB, PRI);

    let codes = prayer_fmt::codes();
    let active = prayer_fmt::active_small(next);
    let (x, y, w, h, gap) = (8.0, 104.0, 116.0, 16.0, 2.0);
    let seg = (w - gap * 4.0) / 5.0;
    for (i, &idx) in prayer_fmt::FIVE_IDX.iter().enumerate() {
        let sx = x + i as f32 * (seg + gap);
        let selected = i == active;
        unsafe {
            if selected {
                gfx::fill_round(g, sx, y, seg, h, h * 0.5, to_argb(em, 0.98));
            } else {
                let fill = if th.light { gfx::argb(0x000000, 0.055) } else { gfx::argb(0xFFFFFF, 0.07) };
                let edge = if th.light { gfx::argb(0x000000, 0.065) } else { gfx::argb(0xFFFFFF, 0.09) };
                gfx::fill_round(g, sx, y, seg, h, h * 0.5, fill);
                gfx::stroke_round(g, sx + 0.5, y + 0.5, seg - 1.0, h - 1.0, (h - 1.0) * 0.5, edge, 1.0);
            }
        }
        let (ink, alpha, weight) = if selected { (prayer_art::emerald_ink(th), 1.0, 700) } else { (th.text, SEC, 600) };
        t.add(ui, codes[idx], TEXT, weight, 10.5, (sx, y, seg, h), ink, CENTER, alpha);
    }
}

fn draw_wide(g: *mut GpGraphics, ui: &Ui, t: &mut Texts, day: &prayer::Day, times: &[f64; 6], next: usize, secs: u32, now: &SYSTEMTIME, h24: bool, loc: &str) {
    let th = &ui.theme;
    let names = prayer_fmt::names();
    header(g, ui, t, now, 16.0, 8.0, 11.0, loc);
    let em = prayer_art::emerald(th);
    unsafe { prayer_art::prayer_icon(g, next, 30.0, 46.0, 12.5, to_argb(em, 0.97)) };
    let cd = prayer_fmt::countdown(secs);
    let hero = prayer_fmt::left_until(&cd, names[next]);
    let hero_dip = prayer_fmt::fit_dip(&hero, 212.0, 14.8);
    t.add(ui, hero, DISPLAY, 600, hero_dip, (48.0, 33.0, 212.0, 26.0), th.text, LEFT | TAB, PRI);
    let frac = prayer_fmt::progress(times, next, secs);
    unsafe { prayer_art::progress_bar(g, ui, 16.0, 71.0, 244.0, 6.0, frac) };
    let layout = Strip {
        x: 16.0, w: 244.0, code_y: 89.0, code_h: 14.0, time_y: 104.0, time_h: 18.0,
        code_dip: 10.5, time_dip: 12.5, dot_y: 85.0,
    };
    strip(g, ui, t, times, next, day.now_h, h24, &layout);
}

fn draw_tall(g: *mut GpGraphics, ui: &Ui, t: &mut Texts, day: &prayer::Day, times: &[f64; 6], next: usize, secs: u32, now: &SYSTEMTIME, h24: bool, loc: &str) {
    let th = &ui.theme;
    let names = prayer_fmt::names();
    header(g, ui, t, now, 18.0, 13.0, 11.5, loc);
    let em = prayer_art::emerald(th);
    unsafe { prayer_art::prayer_icon(g, next, 30.0, 68.0, 11.5, to_argb(em, 0.97)) };
    t.add(ui, names[next], TEXT, 600, 13.5, (47.0, 56.0, 91.0, 24.0), th.text, LEFT, PRI);
    let time = clock_label(times[next], h24);
    let time_dip = prayer_fmt::fit_dip(&time, 122.0, 29.5);
    t.add(ui, time, DISPLAY, 600, time_dip, (18.0, 84.0, 122.0, 42.0), th.text, LEFT | TAB, PRI);
    let cd = prayer_fmt::countdown(secs);
    let cd_dip = prayer_fmt::fit_dip(&cd, 122.0, 16.0);
    t.add(ui, cd, DISPLAY, 700, cd_dip, (18.0, 134.0, 122.0, 24.0), th.text, LEFT | TAB, PRI);
    unsafe { prayer_solar::draw(g, ui, t, times, day.now_h, 146.0, 166.0, 112.0, 68.0) };
    let frac = prayer_fmt::progress(times, next, secs);
    unsafe { prayer_art::progress_bar(g, ui, 18.0, 196.0, 240.0, 6.0, frac) };
    let layout = Strip {
        x: 18.0, w: 240.0, code_y: 219.0, code_h: 14.0, time_y: 234.0, time_h: 24.0,
        code_dip: 11.0, time_dip: 13.5, dot_y: 215.0,
    };
    strip(g, ui, t, times, next, day.now_h, h24, &layout);
}

pub fn draw(g: *mut GpGraphics, ui: &Ui, t: &mut Texts) {
    let day = prayer::today();
    let Some(times) = day.times else {
        let cy = if ui.size == Size::Tall { 138.0 } else { 66.0 };
        unsafe { chrome::draw_empty_state(g, ui, t, cy, icons::clock, ui.kind.title(), empty_sub(), None) };
        return;
    };
    let (next, secs) = day.next.unwrap_or((0, 0));
    let now = timefmt::now();
    let h24 = crate::app::clock_24h();
    let (lat, lon) = crate::app::prayer_coords();
    let loc = prayer_fmt::location_label(&crate::app::weather_location(), lat, lon);
    match ui.size {
        Size::One => draw_small(g, ui, t, &times, next, secs, &now, h24),
        Size::Wide => draw_wide(g, ui, t, &day, &times, next, secs, &now, h24, &loc),
        Size::Tall => draw_tall(g, ui, t, &day, &times, next, secs, &now, h24, &loc),
    }
}
