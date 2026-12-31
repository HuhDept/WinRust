//! Paints the PC Boost (Cleanup) card in all sizes: Smart Boost banner, header with rescan/settings,
//! side-by-side Memory and Temporary files columns with vertical bars, feedback line and Boost button.

use windows_sys::Win32::Graphics::GdiPlus::GpGraphics;
use winrust_common::style;
use winrust_common::widgets::Size;
use super::cleanup;
pub use super::cleanup_layout::Hit;
use super::cleanup_layout::{self, Layout, Rect};
use super::cleanup_text as txt;
use super::sysinfo::{self, pct};
use crate::chrome;
use crate::gfx;
use crate::icons;
use crate::text::{Texts, CENTER, LEFT, RIGHT, TAB};
use crate::theme::{to_argb, Theme, Ui, DISPLAY, MUT, PRI, SEC, TEXT};

pub fn hit(ui: &Ui, x: f32, y: f32) -> Option<Hit> {
    cleanup_layout::hit(ui, x, y)
}

fn mem_color(th: &Theme, pct: f32) -> u32 {
    if pct >= 92.0 {
        th.bad
    } else if pct >= 85.0 {
        th.warn
    } else {
        th.good
    }
}

fn temp_color(th: &Theme, bytes: u64, threshold_mb: u32) -> u32 {
    let mb = bytes as f64 / 1_048_576.0;
    let threshold = threshold_mb.max(1) as f64;
    if mb >= threshold * 3.0 {
        th.bad
    } else if mb >= threshold {
        th.warn
    } else {
        th.good
    }
}

struct Values {
    mem_pct: f32,
    mem_value: String,
    mem_sub: String,
    temp_value: String,
    temp_sub: String,
    smart: String,
    feedback: String,
}

fn values(snap: &cleanup::Snap, size: Size, threshold_mb: u32) -> Values {
    let (used, total) = sysinfo::mem_now();
    let mem_pct = pct(used, total);
    let smart = if size == Size::One {
        txt::smart_title_short(mem_pct, snap.size, threshold_mb)
    } else {
        txt::smart_title(mem_pct, snap.size, threshold_mb)
    };
    let feedback = if size == Size::One { txt::compact_feedback_line(snap) } else { txt::feedback_line(snap) };
    Values {
        mem_pct,
        mem_value: format!("{mem_pct:.0}%"),
        mem_sub: txt::mem_summary_values(used, total, size == Size::One),
        temp_value: cleanup::fmt_bytes(snap.size),
        temp_sub: if size == Size::One { txt::temp_sub_compact(snap) } else { txt::temp_sub(snap) },
        smart: smart.to_string(),
        feedback,
    }
}

fn draw_banner(g: *mut GpGraphics, ui: &Ui, t: &mut Texts, l: &Layout, title: &str) {
    let th = &ui.theme;
    let r = l.banner;
    unsafe {
        chrome::tonal_pill(g, ui, r.x, r.y, r.w, r.h, Some(th.accent));
        chrome::icon_badge(g, l.gauge.0, l.gauge.1, l.gauge.2, icons::gauge, th.accent);
    }
    let dip = txt::fit_dip(title, l.banner_title.w, if ui.size == Size::Tall { 11.5 } else if ui.size == Size::Wide { 11.0 } else { 10.5 });
    t.add(ui, title, TEXT, 600, dip, (l.banner_title.x, l.banner_title.y, l.banner_title.w, l.banner_title.h), th.text, LEFT, PRI);
    if let Some(sr) = l.banner_sub {
        let sub = txt::smart_subtitle();
        let sdip = txt::fit_dip(sub, sr.w, 10.5);
        t.add(ui, sub, TEXT, 500, sdip, (sr.x, sr.y, sr.w, sr.h), th.text, LEFT, SEC);
    }
}

fn draw_header(g: *mut GpGraphics, ui: &Ui, t: &mut Texts, l: &Layout, scanning: bool) {
    let th = &ui.theme;
    unsafe { chrome::icon_badge(g, l.badge.0, l.badge.1, l.badge.2, icons::shield, th.accent) };
    let title = txt::boost_title();
    let tdip = txt::fit_dip(title, l.title.w, if ui.size == Size::Tall { 13.5 } else if ui.size == Size::Wide { 12.0 } else { 10.5 });
    t.add(ui, title, TEXT, 700, tdip, (l.title.x, l.title.y, l.title.w, l.title.h), th.text, LEFT, PRI);
    let (sx, sy, sr) = l.rescan;
    unsafe {
        chrome::circle_button_bg(g, ui, sx, sy, sr, false, !scanning);
        let sc = if scanning { to_argb(th.text, MUT) } else { to_argb(th.accent, 0.94) };
        icons::reset(g, sx, sy, sr * 0.58, sc);
    }
    let link = if ui.size == Size::One { txt::set_smart_boost_tiny() } else { txt::set_smart_boost() };
    let ldip = txt::fit_dip(link, l.set_link.w, if ui.size == Size::Tall { 11.0 } else if ui.size == Size::Wide { 11.0 } else { 10.5 });
    t.add(ui, link, TEXT, 600, ldip, (l.set_link.x, l.set_link.y, l.set_link.w, l.set_link.h), th.accent_text, RIGHT, PRI);
}

fn metric_column(
    g: *mut GpGraphics,
    ui: &Ui,
    t: &mut Texts,
    card: Rect,
    label: &str,
    value: &str,
    sub: &str,
    frac: f32,
    color: u32,
) {
    let th = &ui.theme;
    let radius = match ui.size {
        Size::Tall => 16.0,
        Size::Wide => 12.0,
        Size::One => 10.0,
    };
    unsafe { chrome::tonal_panel(g, ui, card.x, card.y, card.w, card.h, radius) };
    let (bar_x, bar_y, bar_h, bar_w, text_x, text_w) = match ui.size {
        Size::Tall => (card.x + 12.0, card.y + 15.0, card.h - 30.0, 3.0, card.x + 20.0, card.w - 26.0),
        Size::Wide => (card.x + 9.0, card.y + 7.0, card.h - 14.0, 3.0, card.x + 19.0, card.w - 25.0),
        Size::One => (card.x + 5.5, card.y + 7.0, card.h - 14.0, 3.0, card.x + 10.5, card.w - 12.0),
    };
    unsafe {
        gfx_bar(g, ui, bar_x, bar_y, bar_w, bar_h, frac, color);
    }
    match ui.size {
        Size::Tall => {
            t.add(ui, value, DISPLAY, 700, txt::fit_dip(value, text_w, 24.0), (text_x, card.y + 11.0, text_w, 34.0), th.text, LEFT | TAB, PRI);
            t.add(ui, label, TEXT, 600, txt::fit_dip(label, text_w, 11.5), (text_x, card.y + 47.0, text_w, 14.0), th.text, LEFT, SEC);
            t.add(ui, sub, TEXT, 500, txt::fit_dip(sub, text_w, 11.0), (text_x, card.y + 62.0, text_w, 14.0), th.text, LEFT | TAB, SEC);
        }
        Size::Wide => {
            t.add(ui, value, DISPLAY, 700, txt::fit_dip(value, text_w, 13.0), (text_x, card.y + 1.0, text_w, 18.0), th.text, LEFT | TAB, PRI);
            t.add(ui, label, TEXT, 600, txt::fit_dip(label, text_w, 10.5), (text_x, card.y + 15.0, text_w, 13.0), th.text, LEFT, SEC);
            t.add(ui, sub, TEXT, 500, txt::fit_dip(sub, text_w, 10.5), (text_x, card.y + 27.0, text_w, 13.0), th.text, LEFT | TAB, SEC);
        }
        Size::One => {
            t.add(ui, value, DISPLAY, 700, txt::fit_dip(value, text_w, 13.0), (text_x, card.y + 1.0, text_w, 16.0), th.text, LEFT | TAB, PRI);
            t.add(ui, label, TEXT, 600, txt::fit_dip(label, text_w, 10.5), (text_x, card.y + 15.0, text_w, 13.0), th.text, LEFT, SEC);
            t.add(ui, sub, TEXT, 500, txt::fit_dip(sub, text_w, 10.5), (text_x, card.y + 27.0, text_w, 13.0), th.text, LEFT | TAB, SEC);
        }
    }
}

unsafe fn gfx_bar(g: *mut GpGraphics, ui: &Ui, x: f32, y: f32, w: f32, h: f32, frac: f32, color: u32) {
    unsafe {
        let th = &ui.theme;
        let r = w * 0.5;
        gfx::fill_round(g, x, y, w, h, r, th.track);
        let fh = (h * frac.clamp(0.0, 1.0)).max(if frac > 0.0 { 1.2 } else { 0.0 });
        if fh > 0.0 {
            gfx::fill_round(g, x, y + h - fh, w, fh, r, to_argb(color, 0.96));
        }
    }
}

unsafe fn boost_button(g: *mut GpGraphics, ui: &Ui, t: &mut Texts, r: Rect, dip: f32, enabled: bool) {
    unsafe {
        let th = &ui.theme;
        let radius = if th.square { 3.0f32.min(r.h * 0.5) } else { r.h * 0.5 };
        if enabled {
            let top = to_argb(style::mix(th.accent, 0xFFFFFF, 0.18), 0.98);
            gfx::fill_round_grad(g, r.x, r.y, r.w, r.h, radius, top, to_argb(th.accent, 0.94));
        } else {
            chrome::tonal_pill(g, ui, r.x, r.y, r.w, r.h, Some(th.accent));
        }
        let fg = if enabled { style::on_accent() } else { th.text };
        t.add(ui, txt::boost_word(), TEXT, 700, dip, (r.x, r.y, r.w, r.h), fg, CENTER, if enabled { 1.0 } else { MUT });
    }
}

pub fn draw(g: *mut GpGraphics, ui: &Ui, t: &mut Texts) {
    let snap = cleanup::snapshot();
    let th = &ui.theme;
    let l = cleanup_layout::layout(ui.size);
    let (threshold_mb, _, _, _) = crate::app::boost_config();
    let v = values(&snap, ui.size, threshold_mb);
    draw_banner(g, ui, t, &l, &v.smart);
    draw_header(g, ui, t, &l, snap.scanning);
    if let Some(hr) = l.helper {
        let wide_line = ui.size == Size::Wide && !v.feedback.is_empty();
        let text = if wide_line { v.feedback.as_str() } else { txt::boost_helper() };
        let dip = txt::fit_dip(text, hr.w, 11.0);
        let (ink, alpha) = if wide_line { (th.text, SEC) } else { (th.muted, PRI) };
        t.add(ui, text, TEXT, 500, dip, (hr.x, hr.y, hr.w, hr.h), ink, LEFT, alpha);
    }
    let mem_col = mem_color(th, v.mem_pct);
    let tmp_col = temp_color(th, snap.size, threshold_mb);
    let mem_frac = (v.mem_pct / 100.0).clamp(0.0, 1.0);
    let tmp_frac = (snap.size as f64 / (2.0 * 1024.0 * 1024.0 * 1024.0)).clamp(0.0, 1.0) as f32;
    metric_column(g, ui, t, l.mem, txt::memory_word(ui.size), &v.mem_value, &v.mem_sub, mem_frac, mem_col);
    metric_column(g, ui, t, l.tmp, txt::temp_word(ui.size), &v.temp_value, &v.temp_sub, tmp_frac, tmp_col);
    if let Some(sr) = l.status {
        if !v.feedback.is_empty() {
            let dip = txt::fit_dip(&v.feedback, sr.w, if ui.size == Size::Tall { 11.0 } else { 10.5 });
            t.add(ui, &v.feedback, TEXT, 500, dip, (sr.x, sr.y, sr.w, sr.h), th.text, LEFT | TAB, SEC);
        }
    }
    let dip = if ui.size == Size::Tall { 13.0 } else if ui.size == Size::Wide { 12.0 } else { 11.5 };
    unsafe { boost_button(g, ui, t, l.boost, dip, !snap.scanning) };
}
