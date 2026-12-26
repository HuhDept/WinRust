//! Paints the System widget: dual CPU/RAM rings, a 60-sample CPU sparkline and a network/disk I/O pill.

use windows_sys::Win32::Graphics::GdiPlus::GpGraphics;
use winrust_common::widgets::Size;
use winrust_common::t;
use super::sysinfo::{self, fmt_size, pct, Sys};
use crate::chrome;
use crate::gfx;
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

/// Compact rate without the `/s` suffix so two readouts fit inside one pill.
fn fmt_bps(v: f32) -> String {
    const K: f32 = 1024.0;
    const M: f32 = 1_048_576.0;
    const G: f32 = 1_073_741_824.0;
    let v = v.max(0.0);
    if v >= 999.5 * M {
        let g = v / G;
        if g < 9.95 { format!("{g:.1}G") } else { format!("{g:.0}G") }
    } else if v >= 999.5 * K {
        format!("{:.0}M", v / M)
    } else if v >= 999.5 {
        format!("{:.0}K", v / K)
    } else {
        format!("{v:.0}B")
    }
}

fn net_word() -> &'static str {
    t!("Сеть", "Net", ja: "ネット", pt: "Rede", zh: "网络", es: "Red", de: "Netz", fr: "Réseau", tr: "Ağ", tw: "網路", ko: "네트워크", uk: "Мережа")
}

fn disk_word() -> &'static str {
    t!("Диск", "Disk", ja: "ディスク", pt: "Disco", zh: "磁盘", es: "Disco", de: "Disk", fr: "Disque", tr: "Disk", tw: "磁碟", ko: "디스크", uk: "Диск")
}

fn sparkline(g: *mut GpGraphics, ui: &Ui, hist: &[f32], x: f32, y: f32, w: f32, h: f32) {
    let th = &ui.theme;
    if hist.is_empty() {
        return;
    }
    let peak = hist.iter().copied().fold(0.0f32, f32::max);
    let scale = (peak * 1.08).clamp(25.0, 100.0);
    let n = hist.len();
    let mut pts: Vec<(f32, f32)> = Vec::with_capacity(n);
    for (i, &v) in hist.iter().enumerate() {
        let px = x + if n > 1 { w * i as f32 / (n - 1) as f32 } else { 0.0 };
        let f = (v.clamp(0.0, 100.0) / scale).clamp(0.0, 1.0);
        pts.push((px, y + h - h * f));
    }
    let mut area: Vec<(f32, f32)> = Vec::with_capacity(n + 2);
    area.push((x, y + h));
    area.extend_from_slice(&pts);
    area.push((x + w, y + h));
    unsafe {
        gfx::poly(g, &area, to_argb(th.accent, 0.15));
        gfx::line(g, x, y + h, x + w, y + h, to_argb(th.text, 0.16), 1.0);
        gfx::polyline(g, &pts, to_argb(th.accent, 0.92), 1.7);
    }
}

#[allow(clippy::too_many_arguments)]
fn ring(g: *mut GpGraphics, ui: &Ui, cx: f32, cy: f32, r: f32, w: f32, frac: f32, color: u32, t: &mut Texts, label: &str, hero: f32) {
    let th = &ui.theme;
    unsafe { chrome::progress_ring(g, ui, cx, cy, r, w, frac, to_argb(color, 0.96)) };
    let (pct_off, lbl_off, ld) = match ui.size {
        Size::Tall => (7.0, 12.0, 9.8),
        Size::Wide => (4.5, 6.5, 7.6),
        _ => (3.5, 5.0, 6.8),
    };
    let (pc, lc) = (cy - pct_off, cy + lbl_off);
    let bh = hero * 1.24;
    t.add(ui, format!("{:.0}%", frac * 100.0), DISPLAY, 600, hero, (cx - r, pc - bh * 0.5, r * 2.0, bh), th.text, CENTER | TAB, PRI);
    t.add(ui, label, TEXT, 600, ld, (cx - r, lc - (ld + 6.0) * 0.5, r * 2.0, ld + 6.0), th.text, CENTER, SEC);
}

fn io_pill(g: *mut GpGraphics, ui: &Ui, s: &Sys, x: f32, y: f32, w: f32, h: f32, t: &mut Texts) {
    let th = &ui.theme;
    unsafe { chrome::tonal_pill(g, ui, x, y, w, h, None) };
    let net = net_word();
    let disk = disk_word();
    let net_txt = if ui.size == Size::One {
        format!("↓{} ↑{}", fmt_bps(s.net_in), fmt_bps(s.net_out))
    } else {
        format!("{net} ↓{} ↑{}", fmt_bps(s.net_in), fmt_bps(s.net_out))
    };
    let disk_txt = format!("{disk} R {} W {}", fmt_bps(s.disk_read), fmt_bps(s.disk_write));
    let dip = if ui.size == Size::Tall { 9.5 } else if ui.size == Size::Wide { 8.8 } else { 7.8 };
    let pad = if ui.size == Size::Tall { 14.0 } else if ui.size == Size::Wide { 12.0 } else { 8.0 };
    if ui.size == Size::One {
        t.add(ui, net_txt, TEXT, 500, dip, (x + 4.0, y, w - 8.0, h), th.text, CENTER | TAB, PRI);
        return;
    }
    let avail = (w - pad * 2.0).max(1.0);
    let nl = net_txt.chars().count().max(1) as f32;
    let dl = disk_txt.chars().count().max(1) as f32;
    let net_w = ((avail - 6.0) * nl / (nl + dl)).clamp(avail * 0.40, avail * 0.56);
    t.add(ui, net_txt, TEXT, 500, dip, (x + pad, y, net_w, h), th.text, LEFT | TAB, PRI);
    t.add(ui, disk_txt, TEXT, 500, dip, (x + pad + net_w + 6.0, y, avail - net_w - 6.0, h), th.text, RIGHT | TAB, PRI);
}

fn mem_summary(s: &Sys) -> String {
    let used = fmt_size(s.mem_used).replace(" GB", "").replace(" TB", "");
    format!("{used} / {}", fmt_size(s.mem_total))
}

fn draw_wide(g: *mut GpGraphics, ui: &Ui, s: &Sys, t: &mut Texts) {
    let th = &ui.theme;
    let cpu = s.cpu.clamp(0.0, 100.0);
    let mem = pct(s.mem_used, s.mem_total);
    ring(g, ui, 48.0, 44.0, 25.0, 6.0, cpu / 100.0, load_color(th, cpu), t, "CPU", 13.5);
    ring(g, ui, 116.0, 44.0, 25.0, 6.0, mem / 100.0, load_color(th, mem), t, "RAM", 13.5);
    unsafe { chrome::tonal_panel(g, ui, 154.0, 20.0, 106.0, 60.0, 14.0) };
    t.add(ui, "CPU · 60s", TEXT, 500, 8.0, (164.0, 24.0, 86.0, 12.0), th.text, LEFT, SEC);
    sparkline(g, ui, &s.cpu_hist, 162.0, 38.0, 90.0, 34.0);
    t.add(ui, mem_summary(s), TEXT, 500, 8.6, (72.0, 74.0, 88.0, 14.0), th.text, CENTER | TAB, SEC);
    io_pill(g, ui, s, 16.0, 96.0, 244.0, 26.0, t);
}

fn draw_tall(g: *mut GpGraphics, ui: &Ui, s: &Sys, t: &mut Texts) {
    let th = &ui.theme;
    let cpu = s.cpu.clamp(0.0, 100.0);
    let mem = pct(s.mem_used, s.mem_total);
    ring(g, ui, 82.0, 76.0, 46.0, 10.0, cpu / 100.0, load_color(th, cpu), t, "CPU", 24.0);
    ring(g, ui, 194.0, 76.0, 46.0, 10.0, mem / 100.0, load_color(th, mem), t, "RAM", 24.0);
    t.add(ui, mem_summary(s), TEXT, 500, 9.4, (124.0, 132.0, 140.0, 15.0), th.text, CENTER | TAB, SEC);
    unsafe { chrome::tonal_panel(g, ui, 18.0, 168.0, 240.0, 54.0, 16.0) };
    t.add(ui, "CPU · 60s", TEXT, 500, 8.5, (30.0, 172.0, 120.0, 12.0), th.text, LEFT, SEC);
    sparkline(g, ui, &s.cpu_hist, 30.0, 188.0, 216.0, 26.0);
    io_pill(g, ui, s, 18.0, 230.0, 240.0, 32.0, t);
}

pub fn draw(g: *mut GpGraphics, ui: &Ui, t: &mut Texts) {
    let Some(s) = sysinfo::snapshot() else {
        let sub = t!("Загрузка…", "Loading…", ja: "読み込み中…", pt: "Carregando…", zh: "正在加载…", es: "Cargando…", de: "Wird geladen …", fr: "Chargement…", tr: "Yükleniyor…", tw: "載入中…", ko: "불러오는 중…", uk: "Завантаження…");
        let cy = if ui.size == Size::Tall { 138.0 } else { 66.0 };
        unsafe { chrome::draw_empty_state(g, ui, t, cy, icons::code, ui.kind.title(), sub, None) };
        return;
    };
    let th = &ui.theme;
    let cpu = s.cpu.clamp(0.0, 100.0);
    let mem = pct(s.mem_used, s.mem_total);
    match ui.size {
        Size::One => {
            ring(g, ui, 40.0, 42.0, 22.0, 5.5, cpu / 100.0, load_color(th, cpu), t, "CPU", 11.5);
            ring(g, ui, 92.0, 42.0, 22.0, 5.5, mem / 100.0, load_color(th, mem), t, "RAM", 11.5);
            unsafe { chrome::tonal_panel(g, ui, 12.0, 84.0, 108.0, 18.0, 9.0) };
            sparkline(g, ui, &s.cpu_hist, 18.0, 88.0, 96.0, 10.0);
            io_pill(g, ui, &s, 10.0, 106.0, 112.0, 20.0, t);
        }
        Size::Wide => draw_wide(g, ui, &s, t),
        Size::Tall => draw_tall(g, ui, &s, t),
    }
}
