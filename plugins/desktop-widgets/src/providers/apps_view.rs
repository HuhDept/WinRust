//! Paints the Favorite Apps folder grid and hit-tests app tiles, the add tile and the empty-state CTA.

use windows_sys::Win32::Graphics::GdiPlus::GpGraphics;
use winrust_common::widgets::Size;
use winrust_common::t;
use super::apps::{self, AppEntry};
use crate::chrome;
use crate::gfx;
use crate::icons;
use crate::text::{Texts, CENTER};
use crate::theme::{to_argb, Ui, DISPLAY, PRI, SEC, TEXT};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hit {
    App(usize),
    Add,
}

fn grid(size: Size) -> (usize, usize) {
    match size {
        Size::One => (2, 2),
        Size::Wide => (4, 2),
        Size::Tall => (4, 3),
    }
}

fn empty_cy(ui: &Ui) -> f32 {
    if ui.size == Size::Tall { 138.0 } else { 66.0 }
}

fn tile_rect(ui: &Ui, i: usize, cols: usize) -> (f32, f32, f32, f32) {
    let (pad, top, rows) = match ui.size {
        Size::One => (8.0, 8.0, 2.0),
        Size::Wide => (12.0, 10.0, 2.0),
        Size::Tall => (14.0, 14.0, 3.0),
    };
    let tw = (ui.cw - pad * 2.0) / cols as f32;
    let th = (ui.ch - top - pad) / rows;
    let col = (i % cols) as f32;
    let row = (i / cols) as f32;
    (pad + col * tw, top + row * th, tw, th)
}

fn tile_index(ui: &Ui, x: f32, y: f32, i: usize, cols: usize) -> bool {
    let (tx, ty, tw, th) = tile_rect(ui, i, cols);
    x >= tx && x < tx + tw && y >= ty && y < ty + th
}

pub fn hit(ui: &Ui, x: f32, y: f32, count: usize) -> Option<Hit> {
    if count == 0 {
        let (bx, by, bw, bh) = chrome::empty_cta_rect(ui, empty_cy(ui));
        if x >= bx && x < bx + bw && y >= by && y < by + bh {
            return Some(Hit::Add);
        }
        return None;
    }
    let (cols, rows) = grid(ui.size);
    let cap = cols * rows;
    let shown = count.min(cap);
    for i in 0..shown {
        if tile_index(ui, x, y, i, cols) {
            return Some(Hit::App(i));
        }
    }
    if count < cap && tile_index(ui, x, y, count, cols) {
        return Some(Hit::Add);
    }
    None
}

pub(crate) fn add_label() -> &'static str {
    t!(
        "Добавить",
        "Add",
        ja: "追加",
        pt: "Adicionar",
        zh: "添加",
        es: "Añadir",
        de: "Hinzufügen",
        fr: "Ajouter",
        tr: "Ekle",
        tw: "新增",
        ko: "추가",
        uk: "Додати"
    )
}

fn empty_texts() -> (&'static str, &'static str) {
    let title = t!(
        "Пока нет приложений",
        "No apps yet",
        ja: "アプリはまだありません",
        pt: "Ainda não há apps",
        zh: "还没有应用",
        es: "Aún no hay apps",
        de: "Noch keine Apps",
        fr: "Aucune app pour l’instant",
        tr: "Henüz uygulama yok",
        tw: "尚無應用程式",
        ko: "아직 앱이 없습니다",
        uk: "Ще немає програм"
    );
    let sub = t!(
        "Закрепите приложения",
        "Pin your favorite apps",
        ja: "お気に入りを追加",
        pt: "Fixe seus apps favoritos",
        zh: "固定常用应用",
        es: "Fija tus apps favoritas",
        de: "Lieblings-Apps anheften",
        fr: "Épinglez vos apps",
        tr: "Uygulamalarınızı sabitleyin",
        tw: "釘選常用應用程式",
        ko: "자주 쓰는 앱 고정",
        uk: "Закріпіть програми"
    );
    (title, sub)
}

fn tile_metrics(w: f32, h: f32) -> (f32, f32, f32, f32, f32) {
    let icon = (w.min(h) * 0.62).clamp(32.0, 42.0);
    let label_h = 16.0;
    let top = (h - icon - 4.0 - label_h) * 0.5;
    let ix = (w - icon) * 0.5;
    let radius = (icon * 0.38).clamp(13.0, 16.0);
    (ix, top, icon, radius, label_h)
}

fn draw_entry(g: *mut GpGraphics, ui: &Ui, t: &mut Texts, e: &AppEntry, x: f32, y: f32, w: f32, h: f32) {
    let th = &ui.theme;
    let (ox, oy, icon, r, label_h) = tile_metrics(w, h);
    let (ix, iy) = (x + ox, y + oy);
    unsafe {
        gfx::fill_round(g, ix, iy + 1.4, icon, icon, r, gfx::argb(0x000000, 0.16));
        gfx::fill_round(g, ix, iy, icon, icon, r, to_argb(th.accent, if th.light { 0.09 } else { 0.15 }));
        gfx::stroke_round(g, ix + 0.5, iy + 0.5, icon - 1.0, icon - 1.0, r, to_argb(th.accent, 0.24), 1.0);
    }
    if let Some(bits) = &e.icon {
        let pad = icon * 0.16;
        unsafe { gfx::draw_bits(g, bits.w, bits.h, &bits.bits, ix + pad, iy + pad, icon - pad * 2.0, icon - pad * 2.0) };
    } else {
        let ch = e.name.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
        t.add(ui, ch, DISPLAY, 700, icon * 0.40, (ix, iy, icon, icon), th.text, CENTER, PRI);
    }
    t.add(ui, e.name.as_str(), TEXT, 600, 11.5, (x + 2.0, iy + icon + 4.0, w - 4.0, label_h), th.text, CENTER, PRI);
}

fn draw_add(g: *mut GpGraphics, ui: &Ui, t: &mut Texts, x: f32, y: f32, w: f32, h: f32) {
    let th = &ui.theme;
    let (ox, oy, icon, r, label_h) = tile_metrics(w, h);
    let (ix, iy) = (x + ox, y + oy);
    unsafe {
        gfx::fill_round(g, ix, iy + 1.4, icon, icon, r, gfx::argb(0x000000, 0.12));
        gfx::fill_round(g, ix, iy, icon, icon, r, to_argb(th.accent, 0.07));
        gfx::stroke_round(g, ix + 0.7, iy + 0.7, icon - 1.4, icon - 1.4, r, to_argb(th.accent, 0.46), 1.2);
        icons::plus(g, ix + icon * 0.5, iy + icon * 0.5, icon * 0.25, to_argb(th.accent, 0.95));
    }
    t.add(ui, add_label(), TEXT, 500, 11.0, (x + 2.0, iy + icon + 4.0, w - 4.0, label_h), th.text, CENTER, SEC);
}

fn draw_slot(g: *mut GpGraphics, ui: &Ui, x: f32, y: f32, w: f32, h: f32) {
    let th = &ui.theme;
    let (ox, oy, icon, r, _) = tile_metrics(w, h);
    let (ix, iy) = (x + ox, y + oy);
    let fill = if th.light { gfx::argb(0x000000, 0.032) } else { gfx::argb(0xFFFFFF, 0.042) };
    let edge = if th.light { gfx::argb(0x000000, 0.045) } else { gfx::argb(0xFFFFFF, 0.055) };
    unsafe {
        gfx::fill_round(g, ix, iy, icon, icon, r, fill);
        gfx::stroke_round(g, ix + 0.5, iy + 0.5, icon - 1.0, icon - 1.0, r, edge, 1.0);
    }
}

pub fn draw(g: *mut GpGraphics, ui: &Ui, t: &mut Texts) {
    let snap = apps::snapshot();
    if snap.entries.is_empty() {
        let (title, sub) = empty_texts();
        let cy = empty_cy(ui);
        unsafe { chrome::draw_empty_state(g, ui, t, cy, icons::plus, title, sub, Some(add_label())) };
        return;
    }
    let (cols, rows) = grid(ui.size);
    let cap = cols * rows;
    let count = snap.entries.len();
    let shown = count.min(cap);
    for (i, e) in snap.entries.iter().take(shown).enumerate() {
        let (x, y, w, h) = tile_rect(ui, i, cols);
        draw_entry(g, ui, t, e, x, y, w, h);
    }
    if count < cap {
        let (x, y, w, h) = tile_rect(ui, count, cols);
        draw_add(g, ui, t, x, y, w, h);
        for i in (count + 1)..cap {
            let (x, y, w, h) = tile_rect(ui, i, cols);
            draw_slot(g, ui, x, y, w, h);
        }
    }
}
