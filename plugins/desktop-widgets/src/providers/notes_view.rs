//! Paints the Notes / To-Do widget: rounded header with a note badge, recent checklist lines and an empty-state CTA.

use windows_sys::Win32::Graphics::GdiPlus::GpGraphics;
use winrust_common::style;
use winrust_common::widgets::Size;
use winrust_common::t;
use super::notes;
use crate::chrome;
use crate::gfx;
use crate::icons;
use crate::text::{Texts, CENTER, LEFT, TAB};
use crate::theme::{to_argb, Ui, PRI, SEC, TEXT};

fn notes_title() -> &'static str {
    t!(
        "Заметки",
        "Notes",
        ja: "メモ",
        pt: "Notas",
        zh: "笔记",
        es: "Notas",
        de: "Notizen",
        fr: "Notes",
        tr: "Notlar",
        tw: "筆記",
        ko: "메모",
        uk: "Нотатки"
    )
}

fn empty_texts() -> (&'static str, &'static str, &'static str) {
    let title = t!(
        "Пока нет заметок",
        "No notes yet",
        ja: "メモはまだありません",
        pt: "Ainda não há notas",
        zh: "还没有笔记",
        es: "Aún no hay notas",
        de: "Noch keine Notizen",
        fr: "Aucune note pour l’instant",
        tr: "Henüz not yok",
        tw: "尚無筆記",
        ko: "아직 메모가 없습니다",
        uk: "Ще немає нотаток"
    );
    let sub = t!(
        "Добавьте заметку",
        "Add a note or to-do",
        ja: "メモやタスクを追加",
        pt: "Adicione uma nota ou tarefa",
        zh: "添加笔记或待办",
        es: "Añade una nota o tarea",
        de: "Notiz oder Aufgabe hinzufügen",
        fr: "Ajoutez une note ou une tâche",
        tr: "Not veya görev ekleyin",
        tw: "新增筆記或待辦",
        ko: "메모나 할 일 추가",
        uk: "Додайте нотатку"
    );
    let cta = t!(
        "+ Новая заметка",
        "+ New note",
        ja: "+ 新しいメモ",
        pt: "+ Nova nota",
        zh: "+ 新建笔记",
        es: "+ Nueva nota",
        de: "+ Neue Notiz",
        fr: "+ Nouvelle note",
        tr: "+ Yeni not",
        tw: "+ 新增筆記",
        ko: "+ 새 메모",
        uk: "+ Нова нотатка"
    );
    (title, sub, cta)
}

fn rows(ui: &Ui) -> usize {
    match ui.size {
        Size::One => 3,
        Size::Wide => 4,
        Size::Tall => 10,
    }
}

fn row_h(ui: &Ui) -> f32 {
    match ui.size {
        Size::One => 20.5,
        Size::Wide => 22.0,
        Size::Tall => 21.5,
    }
}

fn row_y(ui: &Ui, i: usize) -> f32 {
    let top = match ui.size {
        Size::One => 34.0,
        Size::Wide => 35.0,
        Size::Tall => 50.0,
    };
    top + i as f32 * row_h(ui)
}

/// Index of the checklist line under `(x, y)`, in card-relative DIP.
pub fn hit(ui: &Ui, x: f32, y: f32, lines: &[notes::Line]) -> Option<usize> {
    if x < 10.0 || x > ui.cw - 10.0 {
        return None;
    }
    let max = rows(ui).min(lines.len());
    let rh = row_h(ui);
    for i in 0..max {
        let top = row_y(ui, i);
        if y >= top && y < top + rh && lines[i].todo.is_some() {
            return Some(i);
        }
    }
    None
}

fn header(g: *mut GpGraphics, ui: &Ui, t: &mut Texts) {
    let th = &ui.theme;
    let (bx, by, br, tx, ty, tdip, px, py, pr) = match ui.size {
        Size::One => (19.0, 20.0, 9.5, 34.0, 8.0, 11.0, 112.0, 20.0, 9.0),
        Size::Wide => (21.0, 20.0, 10.0, 38.0, 10.0, 11.8, 254.0, 20.0, 10.0),
        Size::Tall => (28.0, 28.0, 13.5, 49.0, 13.0, 14.0, 246.0, 28.0, 13.0),
    };
    unsafe { chrome::icon_badge(g, bx, by, br, icons::doc, th.accent) };
    let tw = match ui.size {
        Size::One => 66.0,
        Size::Wide => 118.0,
        Size::Tall => 105.0,
    };
    t.add(ui, notes_title(), TEXT, 600, tdip, (tx, ty, tw, tdip + 10.0), th.text, LEFT, PRI);
    unsafe {
        gfx::fill_circle(g, px, py, pr, to_argb(th.accent, 0.16));
        gfx::stroke_circle(g, px, py, pr - 0.5, 1.0, to_argb(th.accent, 0.30));
        icons::plus(g, px, py, pr * 0.42, to_argb(th.accent, 0.95));
    }
}

fn more_pill(g: *mut GpGraphics, ui: &Ui, t: &mut Texts, label: &str) {
    let th = &ui.theme;
    let (x, y, w, h) = match ui.size {
        Size::One => (ui.cw - 46.0, ui.ch - 24.0, 34.0, 18.0),
        Size::Wide => (ui.cw - 116.0, 10.0, 36.0, 20.0),
        Size::Tall => (ui.cw - 118.0, 14.0, 42.0, 24.0),
    };
    unsafe { chrome::tonal_pill(g, ui, x, y, w, h, None) };
    let dip = if ui.size == Size::Tall { 11.0 } else { 10.5 };
    t.add(ui, label, TEXT, 600, dip, (x, y, w, h), th.text, CENTER | TAB, SEC);
}

pub fn draw(g: *mut GpGraphics, ui: &Ui, t: &mut Texts) {
    let lines = notes::snapshot();
    let th = &ui.theme;
    if lines.is_empty() {
        let (title, sub, cta) = empty_texts();
        let cy = if ui.size == Size::Tall { 138.0 } else { 66.0 };
        unsafe { chrome::draw_empty_state(g, ui, t, cy, icons::doc, title, sub, Some(cta)) };
        return;
    }
    header(g, ui, t);
    let max = rows(ui).min(lines.len());
    let left = match ui.size {
        Size::One => 12.0,
        Size::Wide => 14.0,
        Size::Tall => 16.0,
    };
    let right = ui.cw - left;
    let rh = row_h(ui);
    let sz = if ui.size == Size::Tall { 14.0 } else { 13.0 };
    let dip = if ui.size == Size::One { 11.0 } else { 12.0 };
    for (i, line) in lines.iter().take(max).enumerate() {
        let y = row_y(ui, i);
        let mut tx = left;
        if let Some(done) = line.todo {
            let bx = left;
            let by = y + (rh - sz) * 0.5;
            if done {
                unsafe {
                    gfx::fill_round(g, bx, by, sz, sz, 4.0, to_argb(th.accent, 0.95));
                    gfx::polyline(
                        g,
                        &[(bx + sz * 0.22, by + sz * 0.52), (bx + sz * 0.43, by + sz * 0.74), (bx + sz * 0.80, by + sz * 0.30)],
                        to_argb(style::on_accent(), 1.0),
                        (sz * 0.13).max(1.4),
                    );
                }
            } else {
                unsafe {
                    gfx::fill_round(g, bx, by, sz, sz, 4.0, to_argb(th.text, 0.07));
                    gfx::stroke_round(g, bx + 0.65, by + 0.65, sz - 1.3, sz - 1.3, 4.0, to_argb(th.text, 0.42), 1.25);
                }
            }
            tx = left + sz + 8.0;
        }
        let (color, alpha, weight) = match line.todo {
            Some(true) => (th.secondary, PRI, 500),
            Some(false) => (th.text, PRI, 600),
            None => (th.text, PRI, 500),
        };
        t.add(ui, line.text.as_str(), TEXT, weight, dip, (tx, y, (right - tx).max(10.0), rh), color, LEFT, alpha);
    }
    if lines.len() > max {
        let more = format!("+{}", lines.len() - max);
        more_pill(g, ui, t, &more);
    }
}
