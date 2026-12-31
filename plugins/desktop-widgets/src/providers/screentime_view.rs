//! Paints the Screen Time widget: an opt-in empty state with a settings CTA, or today's top apps in tonal panels.

use windows_sys::Win32::Graphics::GdiPlus::GpGraphics;
use winrust_common::widgets::Size;
use winrust_common::tr;
use super::screentime;
use crate::chrome;
use crate::gfx;
use crate::icons;
use crate::text::{Texts, CENTER, LEFT, RIGHT, TAB};
use crate::theme::{to_argb, Ui, DISPLAY, PRI, SEC, TEXT};

fn empty_cy(ui: &Ui) -> f32 {
    if ui.size == Size::Tall { 138.0 } else { 66.0 }
}

fn screen_title() -> &'static str {
    tr!("desktop_widgets.screen_time")
}

fn open_settings_label() -> &'static str {
    tr!("desktop_widgets.open_settings_2")
}

fn disabled_texts() -> (&'static str, &'static str) {
    let title = tr!("desktop_widgets.screen_time_is_off");
    let sub = tr!("desktop_widgets.turn_it_on_in_settings_widgets_2");
    (title, sub)
}

fn empty_day_texts() -> (&'static str, &'static str) {
    let title = tr!("desktop_widgets.no_data_for_today_yet");
    let sub = tr!("desktop_widgets.use_your_pc_and_check_back_later");
    (title, sub)
}

/// Only the disabled state carries a clickable CTA (opens Settings → Widgets).
pub fn hit(ui: &Ui, x: f32, y: f32) -> bool {
    let snap = screentime::snapshot();
    if snap.enabled {
        return false;
    }
    let (bx, by, bw, bh) = chrome::empty_cta_rect(ui, empty_cy(ui));
    x >= bx && x < bx + bw && y >= by && y < by + bh
}

fn header(g: *mut GpGraphics, ui: &Ui, t: &mut Texts, total: &str) {
    let th = &ui.theme;
    let (bx, by, br, tx, ty, tdip, pill_x, pill_y, pill_w, pill_h, pill_dip) = match ui.size {
        Size::One => (20.0, 20.0, 9.5, 34.0, 8.5, 11.0, 10.0, 34.0, 112.0, 24.0, 12.5),
        Size::Wide => (22.0, 20.0, 10.5, 39.0, 9.0, 12.2, ui.cw - 108.0, 10.0, 96.0, 22.0, 10.8),
        Size::Tall => (28.0, 28.0, 13.5, 49.0, 13.0, 13.5, ui.cw - 114.0, 14.0, 100.0, 28.0, 11.2),
    };
    unsafe { chrome::icon_badge(g, bx, by, br, icons::clock, th.accent) };
    let tw = if ui.size == Size::One { ui.cw - tx - 10.0 } else { (pill_x - tx - 6.0).max(40.0) };
    t.add(ui, screen_title(), TEXT, 600, tdip, (tx, ty, tw, tdip + 10.0), th.text, LEFT, PRI);
    unsafe { chrome::tonal_pill(g, ui, pill_x, pill_y, pill_w, pill_h, Some(th.accent)) };
    t.add(ui, total, DISPLAY, 600, pill_dip, (pill_x + 4.0, pill_y, pill_w - 8.0, pill_h), th.text, CENTER | TAB, PRI);
}

fn draw_rows(g: *mut GpGraphics, ui: &Ui, t: &mut Texts, snap: &screentime::Snap) {
    let th = &ui.theme;
    let max = match ui.size {
        Size::One => 2,
        Size::Wide => 3,
        Size::Tall => 7,
    };
    match ui.size {
        Size::One => {
            for (i, (name, secs)) in snap.apps.iter().take(max).enumerate() {
                let y = 64.0 + i as f32 * 30.0;
                let frac = if snap.total > 0 { *secs as f32 / snap.total as f32 } else { 0.0 };
                t.add(ui, name.as_str(), TEXT, 600, 11.0, (12.0, y - 1.0, 72.0, 16.0), th.text, LEFT, PRI);
                t.add(ui, screentime::fmt_duration(*secs), TEXT, 500, 11.0, (84.0, y - 1.0, 36.0, 16.0), th.text, RIGHT | TAB, SEC);
                unsafe { chrome::progress_bar(g, ui, 12.0, y + 17.0, 108.0, 4.0, frac, to_argb(th.accent, 0.95)) };
            }
        }
        Size::Wide => {
            for (i, (name, secs)) in snap.apps.iter().take(max).enumerate() {
                let y = 42.0 + i as f32 * 27.0;
                let frac = if snap.total > 0 { *secs as f32 / snap.total as f32 } else { 0.0 };
                t.add(ui, name.as_str(), TEXT, 600, 12.0, (14.0, y - 1.0, 176.0, 17.0), th.text, LEFT, PRI);
                t.add(ui, screentime::fmt_duration(*secs), TEXT, 500, 11.5, (196.0, y - 1.0, ui.cw - 210.0, 17.0), th.text, RIGHT | TAB, SEC);
                unsafe { chrome::progress_bar(g, ui, 14.0, y + 17.0, ui.cw - 28.0, 4.0, frac, to_argb(th.accent, 0.95)) };
            }
        }
        Size::Tall => {
            for (i, (name, secs)) in snap.apps.iter().take(max).enumerate() {
                let y = 56.0 + i as f32 * 29.0;
                let frac = if snap.total > 0 { *secs as f32 / snap.total as f32 } else { 0.0 };
                unsafe {
                    chrome::tonal_panel(g, ui, 16.0, y, ui.cw - 32.0, 26.0, 13.0);
                    gfx::fill_circle(g, 27.5, y + 10.5, 3.0, to_argb(th.accent, 0.95));
                }
                t.add(ui, name.as_str(), TEXT, 600, 12.0, (36.0, y + 1.0, 140.0, 17.0), th.text, LEFT, PRI);
                t.add(ui, screentime::fmt_duration(*secs), TEXT, 500, 11.5, (178.0, y + 1.0, 76.0, 17.0), th.text, RIGHT | TAB, SEC);
                unsafe { chrome::progress_bar(g, ui, 36.0, y + 18.5, 214.0, 3.5, frac, to_argb(th.accent, 0.95)) };
            }
        }
    }
}

pub fn draw(g: *mut GpGraphics, ui: &Ui, t: &mut Texts) {
    let snap = screentime::snapshot();
    let cy = empty_cy(ui);
    if !snap.enabled {
        let (title, sub) = disabled_texts();
        unsafe { chrome::draw_empty_state(g, ui, t, cy, icons::clock, title, sub, Some(open_settings_label())) };
        return;
    }
    if snap.apps.is_empty() {
        let (title, sub) = empty_day_texts();
        unsafe { chrome::draw_empty_state(g, ui, t, cy, icons::clock, title, sub, None) };
        return;
    }
    let total = screentime::fmt_duration(snap.total);
    header(g, ui, t, &total);
    draw_rows(g, ui, t, &snap);
}
