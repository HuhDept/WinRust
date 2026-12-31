//! Paints the Focus timer: radial progress ring, segmented mode pill bar and circular transport controls.

use windows_sys::Win32::Graphics::GdiPlus::GpGraphics;
use winrust_common::style;
use winrust_common::widgets::{FocusMode, Size, FOCUS_MODES};
use winrust_common::t;
use super::focus;
use crate::chrome;
use crate::gfx;
use crate::icons;
use crate::text::{Texts, CENTER, TAB};
use crate::theme::{to_argb, Ui, DISPLAY, PRI, SEC, TEXT};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hit {
    Reset,
    Toggle,
    Mode,
}

/// Button centres in card-relative DIP: (reset, toggle, skip, y, hit half-size).
fn controls(size: Size) -> (f32, f32, f32, f32, f32) {
    match size {
        Size::One => (30.0, 66.0, 102.0, 112.0, 11.0),
        Size::Wide => (164.0, 199.0, 234.0, 100.0, 14.0),
        Size::Tall => (90.0, 138.0, 186.0, 232.0, 22.0),
    }
}

fn mode_bar(size: Size) -> (f32, f32, f32, f32) {
    match size {
        Size::One => (4.0, 10.0, 124.0, 18.0),
        Size::Wide => (136.0, 18.0, 126.0, 24.0),
        Size::Tall => (18.0, 18.0, 240.0, 30.0),
    }
}

pub fn hit(ui: &Ui, x: f32, y: f32) -> Option<Hit> {
    let (bx, by, bw, bh) = mode_bar(ui.size);
    if x >= bx && x < bx + bw && y >= by && y < by + bh {
        return Some(Hit::Mode);
    }
    let (rx, tx, mx, cy, half) = controls(ui.size);
    if (y - cy).abs() > half {
        return None;
    }
    if (x - rx).abs() <= half {
        Some(Hit::Reset)
    } else if (x - tx).abs() <= half {
        Some(Hit::Toggle)
    } else if (x - mx).abs() <= half {
        Some(Hit::Mode)
    } else {
        None
    }
}

fn mode_labels() -> [&'static str; 4] {
    [
        t!("Фокус", "Focus", ja: "集中", pt: "Foco", zh: "专注", es: "Enfoque", de: "Fokus", fr: "Focus", tr: "Odak", tw: "專注", ko: "집중", uk: "Фокус"),
        t!("Короткий", "Short", ja: "短休憩", pt: "Curto", zh: "短休", es: "Corto", de: "Kurz", fr: "Court", tr: "Kısa", tw: "短休", ko: "짧게", uk: "Короткий"),
        t!("Длинный", "Long", ja: "長休憩", pt: "Longo", zh: "长休", es: "Largo", de: "Lang", fr: "Long", tr: "Uzun", tw: "長休", ko: "길게", uk: "Довгий"),
        t!("Секундомер", "Stop", ja: "計測", pt: "Cronômetro", zh: "秒表", es: "Crono", de: "Stopp", fr: "Chrono", tr: "Kronometre", tw: "碼錶", ko: "스톱워치", uk: "Секундомір"),
    ]
}

fn mode_labels_short() -> [&'static str; 4] {
    [
        t!("Фокус", "Focus", ar: "تركيز", cs: "Fokus", ja: "集中", pt: "Foco", zh: "专注", es: "Enfoque", de: "Fokus", fr: "Focus", tr: "Odak", tw: "專注", ko: "집중", uk: "Фокус"),
        t!("Кор.", "Short", ar: "قصير", cs: "Krátká", ja: "短", pt: "Curto", zh: "短", es: "Corto", de: "Kurz", fr: "Court", tr: "Kısa", tw: "短", ko: "짧게", uk: "Кор."),
        t!("Длин.", "Long", ar: "طويل", cs: "Dlouhá", ja: "長", pt: "Longo", zh: "长", es: "Largo", de: "Lang", fr: "Long", tr: "Uzun", tw: "長", ko: "길게", uk: "Довг."),
        t!("Сек.", "Stop", ar: "إيقاف", cs: "Stopky", ja: "計測", pt: "Cronô.", zh: "秒表", es: "Crono", de: "Stopp", fr: "Chrono", tr: "Kron.", tw: "碼錶", ko: "스톱", uk: "Сек."),
    ]
}

fn status_word(running: bool) -> &'static str {
    if running {
        t!("Идёт", "Running", ja: "実行中", pt: "Em andamento", zh: "进行中", es: "En curso", de: "Läuft", fr: "En cours", tr: "Çalışıyor", tw: "進行中", ko: "진행 중", uk: "Триває")
    } else {
        t!("Пауза", "Paused", ja: "一時停止", pt: "Pausado", zh: "已暂停", es: "En pausa", de: "Pausiert", fr: "En pause", tr: "Duraklatıldı", tw: "已暫停", ko: "일시 중지", uk: "Пауза")
    }
}

fn segmented(g: *mut GpGraphics, ui: &Ui, t: &mut Texts, active: usize) {
    let th = &ui.theme;
    let (x, y, w, h) = mode_bar(ui.size);
    let labels = if ui.size == Size::Tall { mode_labels() } else { mode_labels_short() };
    unsafe { chrome::tonal_panel(g, ui, x, y, w, h, h * 0.5) };
    let pad = if ui.size == Size::One { 2.0 } else { 3.0 };
    let seg = (w - pad * 2.0) / 4.0;
    let dip = match ui.size {
        Size::One => 10.5,
        Size::Wide => 11.0,
        Size::Tall => 11.5,
    };
    for (i, label) in labels.iter().enumerate() {
        let sx = x + pad + seg * i as f32;
        let (sy, sh) = (y + pad, h - pad * 2.0);
        if i == active {
            unsafe { gfx::fill_round(g, sx, sy, seg, sh, sh * 0.5, to_argb(th.accent, 0.96)) };
            t.add(ui, *label, TEXT, 600, dip, (sx, sy, seg, sh), style::on_accent(), CENTER, 0.98);
        } else {
            t.add(ui, *label, TEXT, 500, dip, (sx, sy, seg, sh), th.text, CENTER, SEC);
        }
    }
}

fn transport(g: *mut GpGraphics, ui: &Ui, s: &focus::Snap) {
    let th = &ui.theme;
    let (rx, tx, mx, cy, half) = controls(ui.size);
    let side = half * 0.82;
    let mid = half * 1.1;
    unsafe {
        chrome::circle_button_bg(g, ui, rx, cy, side, false, true);
        chrome::circle_button_bg(g, ui, mx, cy, side, false, true);
        chrome::circle_button_bg(g, ui, tx, cy, mid, true, true);
    }
    let fg = to_argb(th.text, PRI);
    let on = to_argb(style::on_accent(), 1.0);
    let k = half / 14.0;
    unsafe {
        icons::reset(g, rx, cy, 6.2 * k.max(0.75), fg);
        if s.running {
            icons::pause(g, tx, cy, 8.4 * k.max(0.75), on);
        } else {
            icons::play(g, tx + 1.0 * k, cy, 9.0 * k.max(0.75), on);
        }
        icons::next(g, mx, cy, 6.2 * k.max(0.75), fg);
    }
}

pub fn draw(g: *mut GpGraphics, ui: &Ui, t: &mut Texts) {
    let s = focus::snapshot();
    let th = &ui.theme;
    let time = focus::fmt(s.secs);
    let active = FOCUS_MODES.iter().position(|&m| m == s.mode).unwrap_or(0);
    let frac = if s.mode == FocusMode::Stopwatch {
        (s.secs % 60) as f32 / 60.0
    } else {
        (1.0 - s.frac).clamp(0.0, 1.0)
    };
    let ring_a = if s.running { 0.96 } else { 0.62 };
    segmented(g, ui, t, active);
    match ui.size {
        Size::One => {
            unsafe { chrome::progress_ring(g, ui, 66.0, 66.0, 26.0, 4.5, frac, to_argb(th.accent, ring_a)) };
            t.add(ui, time, DISPLAY, 600, 14.5, (36.0, 54.0, 60.0, 24.0), th.text, CENTER | TAB, 1.0);
        }
        Size::Wide => {
            unsafe { chrome::progress_ring(g, ui, 68.0, 66.0, 46.0, 6.8, frac, to_argb(th.accent, ring_a)) };
            t.add(ui, time, DISPLAY, 600, 24.5, (30.0, 50.0, 76.0, 32.0), th.text, CENTER | TAB, 1.0);
            let st = status_word(s.running);
            t.add(ui, st, TEXT, 600, 11.0, (140.0, 46.0, 122.0, 18.0), th.text, CENTER, SEC);
        }
        Size::Tall => {
            unsafe { chrome::progress_ring(g, ui, 138.0, 128.0, 72.0, 9.5, frac, to_argb(th.accent, ring_a)) };
            t.add(ui, time, DISPLAY, 600, 40.0, (64.0, 100.0, 148.0, 56.0), th.text, CENTER | TAB, 1.0);
            let st = status_word(s.running);
            t.add(ui, st, TEXT, 600, 11.5, (78.0, 158.0, 120.0, 18.0), th.text, CENTER, SEC);
        }
    }
    transport(g, ui, &s);
}
