//! Paints the Cleanup widget as a compact Microsoft PC Manager style "PC Boost" card:
//! header badge/title/status pill, side-by-side Memory and Temporary files metric cards, a status line
//! with circular rescan button, and a full-width Boost button.

use windows_sys::Win32::Graphics::GdiPlus::GpGraphics;
use winrust_common::widgets::Size;
use super::cleanup;
use super::cleanup_text::{boost_word, fit_dip, mem_summary, memory_word, pill_status, status_line, temp_sub, temp_word};
use super::sysinfo::{self, pct};
use crate::chrome;
use crate::icons;
use crate::text::{Texts, CENTER, LEFT, TAB};
use crate::theme::{to_argb, Theme, Ui, DISPLAY, PRI, SEC, TEXT};

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Hit {
    Scan,
    Clean,
}

#[derive(Clone, Copy)]
struct Card {
    x: f32,
    y: f32,
    w: f32,
    h: f32,
}

struct Layout {
    badge: (f32, f32, f32),
    title: (f32, f32, f32, f32),
    title_dip: f32,
    pill: (f32, f32, f32, f32),
    pill_dip: f32,
    mem: Card,
    tmp: Card,
    pad: f32,
    status: (f32, f32, f32, f32),
    status_dip: f32,
    scan: (f32, f32, f32),
    boost: (f32, f32, f32, f32),
    boost_dip: f32,
}

fn layout(size: Size) -> Layout {
    match size {
        Size::One => Layout {
            badge: (18.0, 18.0, 7.5),
            title: (29.0, 10.0, 42.0, 16.0),
            title_dip: 9.2,
            pill: (72.0, 11.0, 50.0, 15.0),
            pill_dip: 6.2,
            mem: Card { x: 10.0, y: 30.0, w: 53.0, h: 50.0 },
            tmp: Card { x: 69.0, y: 30.0, w: 53.0, h: 50.0 },
            pad: 7.0,
            status: (11.0, 84.0, 96.0, 14.0),
            status_dip: 6.6,
            scan: (118.0, 91.0, 7.0),
            boost: (10.0, 102.0, 112.0, 22.0),
            boost_dip: 8.8,
        },
        Size::Wide => Layout {
            badge: (22.0, 18.0, 8.5),
            title: (36.0, 8.0, 120.0, 20.0),
            title_dip: 11.6,
            pill: (182.0, 9.0, 78.0, 18.0),
            pill_dip: 7.6,
            mem: Card { x: 16.0, y: 30.0, w: 118.0, h: 50.0 },
            tmp: Card { x: 142.0, y: 30.0, w: 118.0, h: 50.0 },
            pad: 9.0,
            status: (18.0, 86.0, 210.0, 16.0),
            status_dip: 7.8,
            scan: (248.0, 94.0, 8.5),
            boost: (16.0, 104.0, 244.0, 20.0),
            boost_dip: 9.4,
        },
        Size::Tall => Layout {
            badge: (32.0, 27.0, 11.5),
            title: (50.0, 14.0, 104.0, 24.0),
            title_dip: 13.5,
            pill: (160.0, 16.0, 100.0, 20.0),
            pill_dip: 8.2,
            mem: Card { x: 16.0, y: 50.0, w: 118.0, h: 112.0 },
            tmp: Card { x: 142.0, y: 50.0, w: 118.0, h: 112.0 },
            pad: 10.0,
            status: (18.0, 171.0, 208.0, 20.0),
            status_dip: 9.2,
            scan: (244.0, 181.0, 11.0),
            boost: (16.0, 218.0, 244.0, 40.0),
            boost_dip: 12.5,
        },
    }
}

pub fn hit(ui: &Ui, x: f32, y: f32) -> Option<Hit> {
    let l = layout(ui.size);
    let in_scan = {
        let (dx, dy) = (x - l.scan.0, y - l.scan.1);
        dx * dx + dy * dy <= (l.scan.2 + 1.5) * (l.scan.2 + 1.5)
    };
    let in_clean = x >= l.boost.0 && x < l.boost.0 + l.boost.2 && y >= l.boost.1 && y < l.boost.1 + l.boost.3;
    if in_scan {
        Some(Hit::Scan)
    } else if in_clean {
        Some(Hit::Clean)
    } else {
        None
    }
}

fn mem_color(th: &Theme, pct: f32) -> u32 {
    if pct >= 92.0 {
        th.bad
    } else if pct >= 85.0 {
        th.warn
    } else {
        th.accent
    }
}

fn temp_color(th: &Theme, bytes: u64) -> u32 {
    if bytes >= 1536 * 1024 * 1024 {
        th.bad
    } else if bytes >= 256 * 1024 * 1024 {
        th.warn
    } else {
        th.accent
    }
}

fn metric_card(g: *mut GpGraphics, ui: &Ui, t: &mut Texts, card: Card, pad: f32, caption: &str, value: &str, sub: &str, frac: f32, color: u32) {
    let th = &ui.theme;
    let (x, y, w, h) = (card.x, card.y, card.w, card.h);
    let r = match ui.size {
        Size::Tall => 18.0,
        Size::Wide => 13.0,
        Size::One => 10.0,
    };
    unsafe { chrome::tonal_panel(g, ui, x, y, w, h, r) };
    let inner = w - pad * 2.0;
    match ui.size {
        Size::Tall => {
            t.add(ui, caption, TEXT, 600, fit_dip(caption, inner, 9.0), (x + pad, y + 10.0, inner, 14.0), th.text, LEFT, SEC);
            t.add(ui, value, DISPLAY, 700, fit_dip(value, inner, 23.5), (x + pad, y + 26.0, inner, 42.0), th.text, LEFT | TAB, PRI);
            t.add(ui, sub, TEXT, 500, fit_dip(sub, inner, 8.2), (x + pad, y + 68.0, inner, 16.0), th.text, LEFT | TAB, SEC);
            unsafe { chrome::progress_bar(g, ui, x + pad, y + h - 16.0, inner, 5.0, frac, to_argb(color, 0.94)) };
        }
        Size::Wide => {
            t.add(ui, caption, TEXT, 500, fit_dip(caption, inner, 7.2), (x + pad, y + 4.0, inner, 12.0), th.text, LEFT, SEC);
            t.add(ui, value, DISPLAY, 700, fit_dip(value, inner, 14.5), (x + pad, y + 14.0, inner, 20.0), th.text, LEFT | TAB, PRI);
            t.add(ui, sub, TEXT, 500, fit_dip(sub, inner, 7.2), (x + pad, y + 32.0, inner, 11.0), th.text, LEFT | TAB, SEC);
            unsafe { chrome::progress_bar(g, ui, x + pad, y + 43.5, inner, 3.6, frac, to_argb(color, 0.94)) };
        }
        Size::One => {
            t.add(ui, caption, TEXT, 500, fit_dip(caption, inner, 6.8), (x + pad, y + 4.5, inner, 10.5), th.text, LEFT, SEC);
            t.add(ui, value, DISPLAY, 700, fit_dip(value, inner, 12.0), (x + pad, y + 15.0, inner, 17.0), th.text, LEFT | TAB, PRI);
            t.add(ui, sub, TEXT, 500, fit_dip(sub, inner, 6.2), (x + pad, y + 32.0, inner, 10.5), th.text, LEFT | TAB, SEC);
            unsafe { chrome::progress_bar(g, ui, x + pad, y + 44.0, inner, 3.0, frac, to_argb(color, 0.94)) };
        }
    }
}

pub fn draw(g: *mut GpGraphics, ui: &Ui, t: &mut Texts) {
    let snap = cleanup::snapshot();
    let th = &ui.theme;
    let l = layout(ui.size);
    let compact = ui.size == Size::One;
    let (status, status_color) = pill_status(&snap, th);
    unsafe { chrome::icon_badge(g, l.badge.0, l.badge.1, l.badge.2, icons::shield, th.accent) };
    t.add(ui, "PC Boost", TEXT, 600, l.title_dip, l.title, th.text, LEFT, PRI);
    unsafe { chrome::tonal_pill(g, ui, l.pill.0, l.pill.1, l.pill.2, l.pill.3, Some(status_color)) };
    t.add(ui, status.as_str(), TEXT, 600, fit_dip(&status, l.pill.2 - 8.0, l.pill_dip), (l.pill.0 + 4.0, l.pill.1, l.pill.2 - 8.0, l.pill.3), th.text, CENTER, PRI);

    let (mem_pct, mem_frac, mem_value, mem_sub) = match sysinfo::snapshot() {
        Some(s) if s.mem_total > 0 => {
            let p = pct(s.mem_used, s.mem_total);
            let v = format!("{p:.0}%");
            let sub = mem_summary(&s, compact);
            (p, (p / 100.0).clamp(0.0, 1.0), v, sub)
        }
        _ => (0.0, 0.0, "—".to_string(), "—".to_string()),
    };
    let mem_col = mem_color(th, mem_pct);
    let temp_value = cleanup::fmt_bytes(snap.size);
    let temp_sub = temp_sub(&snap, compact);
    let temp_frac = (snap.size as f64 / (2.0 * 1024.0 * 1024.0 * 1024.0)).clamp(0.0, 1.0) as f32;
    let temp_col = temp_color(th, snap.size);
    metric_card(g, ui, t, l.mem, l.pad, memory_word(ui.size), &mem_value, &mem_sub, mem_frac, mem_col);
    metric_card(g, ui, t, l.tmp, l.pad, temp_word(ui.size), &temp_value, &temp_sub, temp_frac, temp_col);

    let line = status_line(&snap, compact);
    t.add(ui, line.as_str(), TEXT, 500, fit_dip(&line, l.status.2, l.status_dip), l.status, th.text, LEFT | TAB, SEC);
    let (scx, scy, sr) = l.scan;
    unsafe {
        chrome::circle_button_bg(g, ui, scx, scy, sr, false, !snap.scanning);
        let sc = if snap.scanning { to_argb(th.text, 0.48) } else { to_argb(th.accent, 0.92) };
        icons::reset(g, scx, scy, sr * 0.54, sc);
        chrome::pill_button(g, ui, l.boost.0, l.boost.1, l.boost.2, l.boost.3, boost_word(), true, !snap.scanning, l.boost_dip, t);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn ui(size: Size) -> Ui {
        let (w, h) = crate::geom::window_px(size, 96);
        Ui::new(winrust_common::widgets::Kind::Cleanup, size, 96, w, h)
    }

    #[test]
    fn boost_and_scan_buttons_are_hit_testable() {
        for size in [Size::One, Size::Wide, Size::Tall] {
            let u = ui(size);
            let l = layout(size);
            assert_eq!(hit(&u, l.boost.0 + l.boost.2 * 0.5, l.boost.1 + l.boost.3 * 0.5), Some(Hit::Clean));
            assert_eq!(hit(&u, l.scan.0, l.scan.1), Some(Hit::Scan));
            assert_eq!(hit(&u, 0.0, 0.0), None);
        }
    }

    #[test]
    fn card_parts_stay_inside_each_size() {
        for size in [Size::One, Size::Wide, Size::Tall] {
            let (w, h) = crate::geom::window_px(size, 96);
            let u = Ui::new(winrust_common::widgets::Kind::Cleanup, size, 96, w, h);
            let l = layout(size);
            for card in [l.mem, l.tmp] {
                assert!(card.x >= 0.0 && card.y >= 0.0 && card.x + card.w <= u.cw && card.y + card.h <= u.ch);
            }
            assert!(l.boost.0 + l.boost.2 <= u.cw && l.boost.1 + l.boost.3 <= u.ch);
            assert!(l.pill.0 + l.pill.2 <= u.cw);
            assert!(l.status.0 + l.status.2 <= l.scan.0 - l.scan.2);
        }
    }
}
