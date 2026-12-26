//! Paints the Weather widget: layered multi-tone weather vectors, tonal stats and hourly strip, and min/max bars.

use windows_sys::Win32::Graphics::GdiPlus::GpGraphics;
use winrust_common::style;
use winrust_common::widgets::{Size, Units};
use winrust_common::t;
use super::weather::{self, Now, Snap};
use super::timefmt;
use crate::chrome;
use crate::gfx;
use crate::icons;
use crate::text::{Texts, CENTER, LEFT, RIGHT, TAB};
use crate::theme::{moon_color, to_argb, Ui, DISPLAY, PRI, SEC, TEXT};

fn desc(code: u8) -> &'static str {
    match code {
        0 => t!("Ясно", "Clear"),
        1 => t!("Почти ясно", "Mostly clear"),
        2 => t!("Переменная облачность", "Partly cloudy"),
        3 => t!("Пасмурно", "Overcast"),
        45 | 48 => t!("Туман", "Fog"),
        51..=57 => t!("Морось", "Drizzle"),
        61..=67 => t!("Дождь", "Rain"),
        71..=77 => t!("Снег", "Snow"),
        80..=82 => t!("Ливни", "Showers"),
        85 | 86 => t!("Снегопад", "Snow showers"),
        95..=99 => t!("Гроза", "Thunderstorm"),
        _ => t!("Облачно", "Cloudy"),
    }
}

pub fn temp(c: f64, units: Units) -> String {
    let v = weather::convert(c, units).round();
    let v = if v == 0.0 { 0.0 } else { v };
    format!("{}°", v as i64)
}

fn wind(kmh: f64, units: Units) -> String {
    match units {
        Units::Celsius => format!("{kmh:.0} km/h"),
        Units::Fahrenheit => format!("{:.0} mph", kmh * 0.621_371),
    }
}

fn feels_word() -> &'static str {
    t!("Ощущается", "Feels", ja: "体感", pt: "Sensação", zh: "体感", es: "Sensación", de: "Gefühlt", fr: "Ressenti", tr: "Hissedilen", tw: "體感", ko: "체감", uk: "Відчувається")
}

fn loading_text(snap: &Snap) -> &'static str {
    if snap.error {
        t!(
            "Нет данных",
            "No data",
            ja: "データなし",
            pt: "Sem dados",
            zh: "暂无数据",
            es: "Sin datos",
            de: "Keine Daten",
            fr: "Aucune donnée",
            tr: "Veri yok",
            tw: "沒有資料",
            ko: "데이터 없음",
            uk: "Немає даних"
        )
    } else {
        t!(
            "Загрузка…",
            "Loading…",
            ja: "読み込み中…",
            pt: "Carregando…",
            zh: "正在加载…",
            es: "Cargando…",
            de: "Wird geladen …",
            fr: "Chargement…",
            tr: "Yükleniyor…",
            tw: "載入中…",
            ko: "불러오는 중…",
            uk: "Завантаження…"
        )
    }
}

fn mini_icon(g: *mut GpGraphics, ui: &Ui, code: u8, day: bool, cx: f32, cy: f32, r: f32) {
    let th = &ui.theme;
    let mink = moon_color(th);
    unsafe {
        match (code, day) {
            (0, false) => icons::moon(g, cx, cy, r * 0.9, to_argb(mink, 0.93)),
            (0..=2, false) => icons::partly_moon(g, cx, cy, r, to_argb(mink, 0.88), to_argb(th.text, 0.93)),
            _ => icons::weather(g, code, cx, cy, r, to_argb(th.text, 0.93), to_argb(th.warn, 0.98), to_argb(th.accent, 0.96), to_argb(style::WARN, 0.98)),
        }
    }
}

fn icon(g: *mut GpGraphics, snap: &Snap, ui: &Ui, cx: f32, cy: f32, r: f32) {
    let (code, day) = snap.data.as_ref().map_or((3, true), |d| (d.code, d.is_day));
    mini_icon(g, ui, code, day, cx, cy, r);
}

fn fit_label(text: &str, width: f32, max_dip: f32) -> f32 {
    let n = text.chars().count().max(1) as f32;
    (width / (n * 0.56)).clamp(7.0, max_dip)
}

fn day_label(i: usize, weekday: u32, names: &[String; 7]) -> String {
    if i == 0 {
        t!("Сегодня", "Today", ja: "今日", pt: "Hoje", zh: "今天", es: "Hoy", de: "Heute", fr: "Aujourd’hui", tr: "Bugün", tw: "今天", ko: "오늘", uk: "Сьогодні").to_string()
    } else {
        names[weekday as usize % 7].clone()
    }
}

fn stat_pills(g: *mut GpGraphics, ui: &Ui, t: &mut Texts, hum: &str, wind_s: &str, x: f32, y: f32, w: f32, single: bool) {
    let th = &ui.theme;
    if single {
        let pair = format!("{hum} · {wind_s}");
        unsafe { chrome::tonal_pill(g, ui, x, y, w, 20.0, None) };
        t.add(ui, pair, TEXT, 500, 8.8, (x + 4.0, y, w - 8.0, 20.0), th.text, CENTER | TAB, SEC);
        return;
    }
    unsafe {
        chrome::tonal_pill(g, ui, x, y, w, 20.0, None);
        chrome::tonal_pill(g, ui, x, y + 23.0, w, 20.0, None);
    }
    t.add(ui, hum, TEXT, 600, 9.0, (x + 4.0, y, w - 8.0, 20.0), th.text, CENTER | TAB, PRI);
    t.add(ui, wind_s, TEXT, 500, 9.0, (x + 4.0, y + 23.0, w - 8.0, 20.0), th.text, CENTER | TAB, SEC);
}

fn hourly_strip(g: *mut GpGraphics, ui: &Ui, t: &mut Texts, d: &Now, units: Units) {
    let th = &ui.theme;
    if d.hourly.is_empty() {
        return;
    }
    let n = d.hourly.len().min(6);
    let cw = 240.0 / n as f32;
    unsafe {
        chrome::tonal_panel(g, ui, 14.0, 112.0, 248.0, 42.0, 16.0);
        chrome::tonal_pill(g, ui, 18.0, 115.0, cw - 4.0, 36.0, Some(th.accent));
    }
    for (i, h) in d.hourly.iter().take(6).enumerate() {
        let x = 18.0 + i as f32 * cw;
        let primary = i == 0;
        t.add(ui, format!("{:02}", h.hour), TEXT, 500, 8.0, (x, 116.5, cw, 12.0), th.text, CENTER | TAB, if primary { PRI } else { SEC });
        t.add(ui, temp(h.temp_c, units), DISPLAY, 600, 11.5, (x, 127.5, cw, 18.0), th.text, CENTER | TAB, PRI);
    }
}

fn forecast_rows(g: *mut GpGraphics, ui: &Ui, t: &mut Texts, d: &Now, units: Units) {
    let th = &ui.theme;
    let days = &d.days;
    if days.is_empty() {
        return;
    }
    let (mut gmin, mut gmax) = (f64::INFINITY, f64::NEG_INFINITY);
    for day in days.iter().take(5) {
        gmin = gmin.min(day.min_c);
        gmax = gmax.max(day.max_c);
    }
    let span = (gmax - gmin).max(0.5);
    let names = timefmt::weekday_names();
    let cool = style::mix(th.accent, 0x00FF_9C5B, 0.55);
    let warm = style::mix(th.warn, 0x0040_A0FF, 0.55);
    for (i, day) in days.iter().take(5).enumerate() {
        let y = 159.0 + i as f32 * 22.0;
        let label = day_label(i, day.weekday, &names);
        t.add(ui, label.as_str(), TEXT, 600, fit_label(&label, 52.0, 9.0), (18.0, y, 52.0, 20.0), th.text, LEFT, if i == 0 { PRI } else { 0.86 });
        mini_icon(g, ui, day.code, i == 0 && !d.is_day, 78.0, y + 10.0, 7.4);
        t.add(ui, temp(day.min_c, units), TEXT, 500, 8.8, (92.0, y, 28.0, 20.0), th.text, RIGHT | TAB, SEC);
        let (bx, bw, by) = (126.0, 88.0, y + 7.6);
        let l = ((day.min_c - gmin) / span).clamp(0.0, 1.0) as f32;
        let r = ((day.max_c - gmin) / span).clamp(0.0, 1.0) as f32;
        unsafe {
            gfx::fill_round(g, bx, by, bw, 4.8, 2.4, th.track);
            let x = (bx + l * bw).min(bx + bw - 6.0);
            let w = ((r - l) * bw).max(6.0).min(bx + bw - x);
            let (c0, c1) = (style::mix(cool, warm, l), style::mix(cool, warm, r));
            chrome::hgrad_round(g, x, by, w, 4.8, 2.4, to_argb(c0, 0.92), to_argb(c1, 0.96));
        }
        t.add(ui, temp(day.max_c, units), TEXT, 600, 9.2, (220.0, y, 38.0, 20.0), th.text, RIGHT | TAB, PRI);
    }
}

fn draw_tall(g: *mut GpGraphics, ui: &Ui, t: &mut Texts, snap: &Snap, d: &Now, units: Units) {
    let th = &ui.theme;
    t.add(ui, temp(d.temp_c, units), DISPLAY, 600, 48.0, (18.0, 8.0, 160.0, 54.0), th.text, LEFT | TAB, PRI);
    t.add(ui, desc(d.code), TEXT, 600, 13.0, (20.0, 62.0, 166.0, 19.0), th.text, LEFT, PRI);
    t.add(ui, format!("↑ {}  ↓ {}", temp(d.tmax_c, units), temp(d.tmin_c, units)), TEXT, 500, 10.2, (20.0, 80.0, 150.0, 15.0), th.text, LEFT | TAB, SEC);
    icon(g, snap, ui, 226.0, 52.0, 26.0);
    let feels = format!("{} {} · {:.0}% · {}", feels_word(), temp(d.feels_c, units), d.humidity, wind(d.wind_kmh, units));
    t.add(ui, feels, TEXT, 500, 8.8, (20.0, 96.0, 242.0, 13.0), th.text, LEFT | TAB, SEC);
    hourly_strip(g, ui, t, d, units);
    forecast_rows(g, ui, t, d, units);
}

pub fn draw(g: *mut GpGraphics, ui: &Ui, t: &mut Texts) {
    let snap = weather::snapshot();
    let units = crate::app::weather_units();
    let th = &ui.theme;
    let Some(d) = snap.data.as_ref() else {
        let cy = if ui.size == Size::Tall { 138.0 } else { 66.0 };
        let sub = loading_text(&snap);
        unsafe { chrome::draw_empty_state(g, ui, t, cy, icons::cloud, ui.kind.title(), sub, None) };
        return;
    };
    if ui.size == Size::Tall {
        draw_tall(g, ui, t, &snap, d, units);
        return;
    }
    let temp_main = temp(d.temp_c, units);
    let hi = temp(d.tmax_c, units);
    let lo = temp(d.tmin_c, units);
    let condition = desc(d.code);
    let hum = format!("{:.0}%", d.humidity);
    let wind_s = wind(d.wind_kmh, units);
    match ui.size {
        Size::One => {
            t.add(ui, temp_main, DISPLAY, 600, 34.0, (8.0, 14.0, 82.0, 46.0), th.text, LEFT | TAB, PRI);
            icon(g, &snap, ui, 108.0, 38.0, 16.0);
            t.add(ui, condition, TEXT, 600, 10.5, (12.0, 62.0, 108.0, 18.0), th.text, LEFT, PRI);
            unsafe { chrome::tonal_pill(g, ui, 10.0, 82.0, 112.0, 20.0, None) };
            t.add(ui, format!("↑ {hi}  ↓ {lo}"), TEXT, 600, 9.4, (14.0, 82.0, 104.0, 20.0), th.text, CENTER | TAB, PRI);
            stat_pills(g, ui, t, &hum, &wind_s, 10.0, 106.0, 112.0, true);
        }
        Size::Wide => {
            t.add(ui, temp_main, DISPLAY, 600, 58.0, (16.0, 14.0, 148.0, 70.0), th.text, LEFT | TAB, PRI);
            t.add(ui, condition, TEXT, 600, 13.0, (16.0, 84.0, 150.0, 20.0), th.text, LEFT, PRI);
            t.add(ui, format!("↑ {hi}  ↓ {lo}"), TEXT, 500, 10.8, (16.0, 106.0, 140.0, 16.0), th.text, LEFT | TAB, SEC);
            icon(g, &snap, ui, 224.0, 54.0, 28.0);
            stat_pills(g, ui, t, &hum, &wind_s, 170.0, 86.0, 92.0, false);
        }
        Size::Tall => {}
    }
}
