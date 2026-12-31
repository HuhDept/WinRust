//! Paints the Storage widget: rounded usage ring, used/total summary, free-space pill and partition rows.

use windows_sys::Win32::Graphics::GdiPlus::GpGraphics;
use winrust_common::widgets::Size;
use winrust_common::{t, tf};
use super::sysinfo::{self, fmt_size, pct, Drive};
use crate::chrome;
use crate::icons;
use crate::text::{Texts, CENTER, LEFT, RIGHT, TAB};
use crate::theme::{to_argb, Theme, Ui, DISPLAY, PRI, SEC, TEXT};

fn load_color(th: &Theme, percent: f32) -> u32 {
    if percent >= 92.0 {
        th.bad
    } else if percent >= 85.0 {
        th.warn
    } else {
        th.accent
    }
}

fn drive_used(d: &Drive) -> f32 {
    pct(d.total.saturating_sub(d.free), d.total)
}

fn used_total(d: &Drive) -> String {
    format!("{} / {}", fmt_size(d.total.saturating_sub(d.free)), fmt_size(d.total))
}

fn free_label(d: &Drive) -> String {
    tf!(
        "{} свободно",
        "{} free",
        ja: "{} 空き",
        pt: "{} livre",
        zh: "{} 可用",
        es: "{} libre",
        de: "{} frei",
        fr: "{} libre",
        tr: "{} boş",
        tw: "{} 可用",
        ko: "{} 여유",
        uk: "{} вільно",
        fmt_size(d.free)
    )
}

fn no_disks_sub() -> &'static str {
    t!(
        "Нет дисков",
        "No disks",
        ja: "ディスクがありません",
        pt: "Sem discos",
        zh: "没有磁盘",
        es: "Sin discos",
        de: "Keine Laufwerke",
        fr: "Aucun disque",
        tr: "Disk yok",
        tw: "沒有磁碟",
        ko: "디스크 없음",
        uk: "Немає дисків"
    )
}

fn free_pill(g: *mut GpGraphics, ui: &Ui, d: &Drive, x: f32, y: f32, w: f32, h: f32, dip: f32, t: &mut Texts) {
    let th = &ui.theme;
    unsafe { chrome::tonal_pill(g, ui, x, y, w, h, Some(th.good)) };
    t.add(ui, free_label(d), TEXT, 600, dip, (x, y, w, h), th.text, CENTER | TAB, PRI);
}

fn partition_row(g: *mut GpGraphics, ui: &Ui, d: &Drive, x: f32, y: f32, w: f32, h: f32, t: &mut Texts) {
    let th = &ui.theme;
    let u = drive_used(d);
    let color = load_color(th, u);
    const LABEL_W: f32 = 86.0;
    let bar_x = x + 40.0;
    let bar_w = w - 40.0 - 10.0 - LABEL_W - 6.0;
    let label_x = x + w - 10.0 - LABEL_W;
    unsafe {
        chrome::tonal_panel(g, ui, x, y, w, h, 12.0);
        chrome::progress_bar(g, ui, bar_x, y + h * 0.5 - 3.0, bar_w, 6.0, u / 100.0, to_argb(color, 0.95));
    }
    t.add(ui, d.letter.as_str(), TEXT, 600, 11.0, (x + 10.0, y, 26.0, h), th.text, LEFT | TAB, PRI);
    t.add(ui, free_label(d), TEXT, 500, 11.0, (label_x, y, LABEL_W, h), th.text, RIGHT | TAB, SEC);
}

pub fn draw(g: *mut GpGraphics, ui: &Ui, t: &mut Texts) {
    let Some(s) = sysinfo::snapshot() else {
        draw_empty(g, ui, t);
        return;
    };
    let Some(first) = s.drives.first() else {
        draw_empty(g, ui, t);
        return;
    };
    let th = &ui.theme;
    let used = drive_used(first);
    let color = load_color(th, used);
    let pct_txt = format!("{used:.0}%");
    match ui.size {
        Size::One => {
            unsafe { chrome::progress_ring(g, ui, 66.0, 43.0, 25.0, 6.5, used / 100.0, to_argb(color, 0.96)) };
            t.add(ui, pct_txt, DISPLAY, 600, 17.0, (40.0, 30.0, 52.0, 26.0), th.text, CENTER | TAB, PRI);
            t.add(ui, used_total(first), TEXT, 600, 11.0, (6.0, 70.0, ui.cw - 12.0, 16.0), th.text, CENTER | TAB, PRI);
            free_pill(g, ui, first, 14.0, 92.0, ui.cw - 28.0, 22.0, 10.5, t);
        }
        Size::Wide => {
            unsafe { chrome::progress_ring(g, ui, 60.0, 64.0, 40.0, 8.5, used / 100.0, to_argb(color, 0.96)) };
            t.add(ui, pct_txt, DISPLAY, 600, 22.0, (28.0, 46.0, 64.0, 36.0), th.text, CENTER | TAB, PRI);
            t.add(ui, first.letter.as_str(), TEXT, 600, 12.0, (116.0, 18.0, 146.0, 18.0), th.text, LEFT | TAB, SEC);
            t.add(ui, used_total(first), DISPLAY, 600, 16.0, (116.0, 37.0, 146.0, 26.0), th.text, LEFT | TAB, PRI);
            free_pill(g, ui, first, 116.0, 68.0, 118.0, 22.0, 11.0, t);
            unsafe { chrome::progress_bar(g, ui, 116.0, 102.0, 146.0, 6.0, used / 100.0, to_argb(color, 0.95)) };
        }
        Size::Tall => {
            unsafe { chrome::progress_ring(g, ui, 138.0, 72.0, 42.0, 9.0, used / 100.0, to_argb(color, 0.96)) };
            t.add(ui, pct_txt, DISPLAY, 600, 25.0, (94.0, 52.0, 88.0, 40.0), th.text, CENTER | TAB, PRI);
            t.add(ui, used_total(first), DISPLAY, 600, 16.0, (18.0, 128.0, 130.0, 28.0), th.text, LEFT | TAB, PRI);
            free_pill(g, ui, first, 158.0, 129.0, 100.0, 26.0, 11.5, t);
            for (i, d) in s.drives.iter().take(3).enumerate() {
                partition_row(g, ui, d, 18.0, 168.0 + i as f32 * 33.0, 240.0, 28.0, t);
            }
        }
    }
}

fn draw_empty(g: *mut GpGraphics, ui: &Ui, t: &mut Texts) {
    let cy = if ui.size == Size::Tall { 138.0 } else { 66.0 };
    unsafe { chrome::draw_empty_state(g, ui, t, cy, icons::drive, ui.kind.title(), no_disks_sub(), None) };
}
