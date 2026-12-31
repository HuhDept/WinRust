//! Paints the Weather widget: compact city cards for 1x1 and 2x1, and the rich 2x2 card in `weather_tall`.

use windows_sys::Win32::Graphics::GdiPlus::GpGraphics;
use winrust_common::widgets::{Size, Units};
use winrust_common::t;
use super::weather::{self, Now, Snap};
use super::weather_art;
use super::weather_fmt;
use super::weather_tall;
use crate::chrome;
use crate::icons;
use crate::text::{Texts, CENTER, LEFT, RIGHT, TAB};
use crate::theme::{Ui, DISPLAY, MUT, PRI, SEC, TEXT};

fn loading_text(snap: &Snap) -> &'static str {
    if snap.error {
        t!(
            "Нет данных", "No data",
            ja: "データなし", pt: "Sem dados", zh: "暂无数据", es: "Sin datos", de: "Keine Daten",
            fr: "Aucune donnée", tr: "Veri yok", tw: "沒有資料", ko: "데이터 없음", uk: "Немає даних"
        )
    } else {
        t!(
            "Загрузка…", "Loading…",
            ja: "読み込み中…", pt: "Carregando…", zh: "正在加载…", es: "Cargando…", de: "Wird geladen …",
            fr: "Chargement…", tr: "Yükleniyor…", tw: "載入中…", ko: "불러오는 중…", uk: "Завантаження…"
        )
    }
}

/// True when the click landed on the large card's Refresh button.
pub fn hit(ui: &Ui, x: f32, y: f32) -> bool {
    ui.size == Size::Tall && weather::snapshot().data.is_some() && weather_tall::refresh_hit(x, y)
}

fn stamp_style(ui: &Ui, offline: bool) -> (u32, f32) {
    if offline { (ui.theme.warn_text, PRI) } else { (ui.theme.text, MUT) }
}

fn draw_small(g: *mut GpGraphics, ui: &Ui, t: &mut Texts, snap: &Snap, d: &Now, units: Units, h24: bool, loc: &str) {
    let th = &ui.theme;
    let city_dip = weather_fmt::fit_dip(loc, 66.0, 11.0);
    t.add(ui, loc, DISPLAY, 600, city_dip, (10.0, 8.0, 66.0, 16.0), th.text, LEFT, PRI);
    let stamp = weather_fmt::short_stamp(snap.updated, snap.offline, h24);
    if !stamp.is_empty() {
        let dip = weather_fmt::fit_dip(&stamp, 46.0, 10.5);
        let (c, a) = stamp_style(ui, snap.offline);
        t.add(ui, stamp, TEXT, 500, dip, (78.0, 8.0, 46.0, 16.0), c, RIGHT | TAB, a);
    }
    let temp_s = weather_fmt::temp(d.temp_c, units);
    let temp_dip = weather_fmt::fit_dip(&temp_s, 80.0, 34.0);
    t.add(ui, temp_s, DISPLAY, 600, temp_dip, (10.0, 21.0, 80.0, 40.0), th.text, LEFT | TAB, PRI);
    unsafe { weather_art::hero(g, ui, d.code, d.is_day, 107.0, 46.0, 15.0) };
    let cond = weather_fmt::desc(d.code);
    let cond_dip = weather_fmt::fit_dip(cond, 116.0, 11.0);
    t.add(ui, cond, TEXT, 600, cond_dip, (8.0, 59.0, 116.0, 16.0), th.text, LEFT, PRI);

    unsafe { chrome::tonal_pill(g, ui, 10.0, 77.0, 112.0, 20.0, None) };
    let hilo = format!("H {}  L {}", weather_fmt::temp(d.tmax_c, units), weather_fmt::temp(d.tmin_c, units));
    let hilo_dip = weather_fmt::fit_dip(&hilo, 104.0, 11.0);
    t.add(ui, hilo, TEXT, 600, hilo_dip, (14.0, 77.0, 104.0, 20.0), th.text, CENTER | TAB, PRI);

    unsafe { chrome::tonal_pill(g, ui, 10.0, 101.0, 112.0, 20.0, None) };
    let feels = format!("{} {}", weather_fmt::feels_word(), weather_fmt::temp(d.feels_c, units));
    let feels_dip = weather_fmt::fit_dip(&feels, 104.0, 11.0);
    t.add(ui, feels, TEXT, 500, feels_dip, (14.0, 101.0, 104.0, 20.0), th.text, CENTER | TAB, SEC);
}

fn draw_wide(g: *mut GpGraphics, ui: &Ui, t: &mut Texts, snap: &Snap, d: &Now, units: Units, h24: bool, loc: &str) {
    let th = &ui.theme;
    let city_dip = weather_fmt::fit_dip(loc, 144.0, 12.0);
    t.add(ui, loc, DISPLAY, 700, city_dip, (16.0, 8.0, 144.0, 17.0), th.text, LEFT, PRI);
    let stamp = weather_fmt::stamp(snap.updated, snap.offline, h24);
    if !stamp.is_empty() {
        let dip = weather_fmt::fit_dip(&stamp, 96.0, 10.5);
        let (c, a) = stamp_style(ui, snap.offline);
        t.add(ui, stamp, TEXT, 500, dip, (164.0, 8.0, 96.0, 17.0), c, RIGHT | TAB, a);
    }
    let temp_s = weather_fmt::temp_unit(d.temp_c, units);
    let temp_dip = weather_fmt::fit_dip(&temp_s, 140.0, 54.0);
    t.add(ui, temp_s, DISPLAY, 600, temp_dip, (16.0, 20.0, 142.0, 58.0), th.text, LEFT | TAB, PRI);
    unsafe { weather_art::hero(g, ui, d.code, d.is_day, 228.0, 48.0, 25.0) };
    let cond = weather_fmt::desc(d.code);
    let cond_dip = weather_fmt::fit_dip(cond, 146.0, 13.0);
    t.add(ui, cond, TEXT, 600, cond_dip, (18.0, 75.0, 146.0, 18.0), th.text, LEFT, PRI);
    let hilo = format!("H {}  L {}", weather_fmt::temp(d.tmax_c, units), weather_fmt::temp(d.tmin_c, units));
    let hilo_dip = weather_fmt::fit_dip(&hilo, 140.0, 11.0);
    t.add(ui, hilo, TEXT, 500, hilo_dip, (18.0, 94.0, 146.0, 17.0), th.text, LEFT | TAB, SEC);

    unsafe { chrome::tonal_pill(g, ui, 168.0, 82.0, 94.0, 21.0, None) };
    let feels = format!("{} {}", weather_fmt::feels_word(), weather_fmt::temp(d.feels_c, units));
    let feels_dip = weather_fmt::fit_dip(&feels, 84.0, 11.0);
    t.add(ui, feels, TEXT, 600, feels_dip, (173.0, 82.0, 84.0, 21.0), th.text, CENTER | TAB, PRI);

    let short = weather_fmt::short_metrics(d, units);
    let short_dip = weather_fmt::fit_dip(&short, 84.0, 11.0);
    unsafe { chrome::tonal_pill(g, ui, 168.0, 106.0, 94.0, 20.0, None) };
    t.add(ui, short, TEXT, 500, short_dip, (173.0, 106.0, 84.0, 20.0), th.text, CENTER | TAB, SEC);
}

pub fn draw(g: *mut GpGraphics, ui: &Ui, t: &mut Texts) {
    let snap = weather::snapshot();
    let units = crate::app::weather_units();
    let h24 = crate::app::clock_24h();
    let loc = weather_fmt::city_name(&crate::app::weather_location());
    let Some(d) = snap.data.as_ref() else {
        let cy = if ui.size == Size::Tall { 138.0 } else { 66.0 };
        let sub = loading_text(&snap);
        unsafe { chrome::draw_empty_state(g, ui, t, cy, icons::cloud, ui.kind.title(), sub, None) };
        return;
    };
    match ui.size {
        Size::One => draw_small(g, ui, t, &snap, d, units, h24, &loc),
        Size::Wide => draw_wide(g, ui, t, &snap, d, units, h24, &loc),
        Size::Tall => weather_tall::draw(g, ui, t, &snap, d, units, h24, &loc),
    }
}
