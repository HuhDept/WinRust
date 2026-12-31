//! Paints the Battery widget with a rounded charge ring, status pill, remaining time and battery glyph.

use windows_sys::Win32::Graphics::GdiPlus::GpGraphics;
use winrust_common::widgets::Size;
use winrust_common::{t, tf};
use super::sysinfo::{self, hm, Batt};
use crate::chrome;
use crate::gfx;
use crate::icons;
use crate::text::{Texts, CENTER, LEFT, TAB};
use crate::theme::{to_argb, Theme, Ui, DISPLAY, PRI, SEC, TEXT};

fn batt_color(th: &Theme, b: &Batt) -> u32 {
    if b.charging {
        th.accent
    } else if b.pct < 20 {
        th.bad
    } else if b.pct < 40 {
        th.warn
    } else {
        th.good
    }
}

fn batt_status(b: &Batt) -> &'static str {
    if b.charging {
        t!("Зарядка", "Charging", ja: "充電中", pt: "Carregando", zh: "正在充电", es: "Cargando", de: "Lädt", fr: "En charge", tr: "Şarj oluyor", tw: "充電中", ko: "충전 중", uk: "Зарядка")
    } else if b.ac {
        t!("От сети", "Plugged in", ja: "電源接続", pt: "Na tomada", zh: "已接通电源", es: "Enchufado", de: "Angeschlossen", fr: "Branché", tr: "Prizde", tw: "已插電", ko: "전원 연결", uk: "Від мережі")
    } else {
        t!("От батареи", "On battery", ja: "バッテリー駆動", pt: "Na bateria", zh: "使用电池", es: "Con batería", de: "Akku", fr: "Sur batterie", tr: "Pil", tw: "使用電池", ko: "배터리 사용", uk: "Від батареї")
    }
}

fn remaining(b: &Batt) -> String {
    match b.secs {
        Some(secs) if !b.ac && secs >= 60 => {
            let (h, m) = hm(secs);
            if h > 0 {
                tf!("{} ч {} мин", "{} h {} min", ja: "{} 時間 {} 分", pt: "{} h {} min", zh: "{} 小时 {} 分钟", es: "{} h {} min", de: "{} Std. {} Min.", fr: "{} h {} min", tr: "{} sa {} dk", tw: "{} 小時 {} 分鐘", ko: "{}시간 {}분", uk: "{} год {} хв", h, m)
            } else {
                tf!("{} мин", "{} min", ja: "{} 分", pt: "{} min", zh: "{} 分钟", es: "{} min", de: "{} Min.", fr: "{} min", tr: "{} dk", tw: "{} 分鐘", ko: "{}분", uk: "{} хв", m)
            }
        }
        _ => String::new(),
    }
}

fn battery_glyph(g: *mut GpGraphics, th: &Theme, x: f32, y: f32, w: f32, h: f32, b: &Batt) {
    let outline = to_argb(th.text, 0.82);
    let fill = to_argb(batt_color(th, b), 0.95);
    unsafe {
        gfx::stroke_round(g, x, y, w, h, 7.0, outline, 1.8);
        gfx::fill_round(g, x + w + 2.0, y + h * 0.28, 5.0, h * 0.44, 2.0, outline);
        let iw = w - 8.0;
        let fw = (iw * b.pct as f32 / 100.0).max(if b.pct > 0 { 6.0 } else { 0.0 }).min(iw);
        if fw > 0.0 {
            gfx::fill_round(g, x + 4.0, y + 4.0, fw, h - 8.0, 4.0, fill);
        }
        if b.charging {
            icons::bolt(g, x + w * 0.5, y + h * 0.5, h * 0.34, to_argb(th.bg, 0.9));
        }
    }
}

fn status_pill(g: *mut GpGraphics, ui: &Ui, b: &Batt, x: f32, y: f32, w: f32, h: f32, dip: f32, t: &mut Texts) {
    let th = &ui.theme;
    let color = batt_color(th, b);
    unsafe {
        chrome::tonal_pill(g, ui, x, y, w, h, Some(color));
        chrome::dot(g, x + 13.0, y + h * 0.5, 3.0, color);
    }
    t.add(ui, batt_status(b), TEXT, 600, dip, (x + 20.0, y, w - 28.0, h), th.text, CENTER, PRI);
}

pub fn draw(g: *mut GpGraphics, ui: &Ui, t: &mut Texts) {
    let Some(b) = sysinfo::snapshot().and_then(|s| s.battery) else {
        let title = t!("Нет батареи", "No battery", ja: "バッテリーなし", pt: "Sem bateria", zh: "没有电池", es: "Sin batería", de: "Kein Akku", fr: "Pas de batterie", tr: "Pil yok", tw: "沒有電池", ko: "배터리 없음", uk: "Немає батареї");
        let sub = t!("Питание от сети", "Running on AC power", ja: "AC 電源で動作中", pt: "Alimentado pela rede", zh: "正在使用交流电源", es: "Funcionando con corriente", de: "Netzbetrieb", fr: "Alimenté sur secteur", tr: "AC güçle çalışıyor", tw: "使用交流電源", ko: "AC 전원 사용 중", uk: "Живлення від мережі");
        let cy = if ui.size == Size::Tall { 138.0 } else { 66.0 };
        unsafe { chrome::draw_empty_state(g, ui, t, cy, icons::bolt, title, sub, None) };
        return;
    };
    let th = &ui.theme;
    let color = batt_color(th, &b);
    let pct_txt = format!("{}%", b.pct);
    let rest = remaining(&b);
    match ui.size {
        Size::One => {
            unsafe { chrome::progress_ring(g, ui, 66.0, 44.0, 25.0, 6.5, b.pct as f32 / 100.0, to_argb(color, 0.96)) };
            t.add(ui, pct_txt, DISPLAY, 600, 17.0, (40.0, 31.0, 52.0, 26.0), th.text, CENTER | TAB, PRI);
            status_pill(g, ui, &b, 12.0, 78.0, 108.0, 22.0, 11.0, t);
            if !rest.is_empty() {
                t.add(ui, rest, TEXT, 500, 11.0, (8.0, 103.0, ui.cw - 16.0, 17.0), th.text, CENTER | TAB, SEC);
            }
        }
        Size::Wide => {
            unsafe { chrome::progress_ring(g, ui, 60.0, 64.0, 40.0, 8.5, b.pct as f32 / 100.0, to_argb(color, 0.96)) };
            t.add(ui, pct_txt, DISPLAY, 600, 22.0, (28.0, 46.0, 64.0, 36.0), th.text, CENTER | TAB, PRI);
            status_pill(g, ui, &b, 118.0, 22.0, 132.0, 28.0, 11.0, t);
            if !rest.is_empty() {
                t.add(ui, rest, DISPLAY, 600, 16.0, (118.0, 58.0, 132.0, 26.0), th.text, LEFT | TAB, PRI);
            }
            battery_glyph(g, th, 188.0, 96.0, 58.0, 22.0, &b);
        }
        Size::Tall => {
            unsafe { chrome::progress_ring(g, ui, 138.0, 90.0, 52.0, 10.5, b.pct as f32 / 100.0, to_argb(color, 0.96)) };
            t.add(ui, pct_txt, DISPLAY, 600, 30.0, (90.0, 66.0, 96.0, 46.0), th.text, CENTER | TAB, PRI);
            status_pill(g, ui, &b, 78.0, 158.0, 120.0, 28.0, 11.5, t);
            if !rest.is_empty() {
                t.add(ui, rest, TEXT, 500, 12.0, (18.0, 192.0, 240.0, 20.0), th.text, CENTER | TAB, SEC);
            }
            battery_glyph(g, th, 88.0, 224.0, 90.0, 28.0, &b);
        }
    }
}
