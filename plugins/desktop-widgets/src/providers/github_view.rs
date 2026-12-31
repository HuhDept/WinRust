//! Paints the GitHub Activity widget: setup/settings empty states and an Android-style profile with tonal stat panels.

use windows_sys::Win32::Graphics::GdiPlus::GpGraphics;
use winrust_common::widgets::Size;
use winrust_common::tr;
use super::github;
use crate::chrome;
use crate::gfx;
use crate::icons;
use crate::text::{Texts, CENTER, LEFT, TAB};
use crate::theme::{to_argb, Ui, DISPLAY, PRI, SEC, TEXT};

fn empty_cy(ui: &Ui) -> f32 {
    if ui.size == Size::Tall { 138.0 } else { 66.0 }
}

fn open_settings_label() -> &'static str {
    tr!("desktop_widgets.open_settings")
}

fn disabled_texts() -> (&'static str, &'static str) {
    let title = tr!("desktop_widgets.github_is_off");
    let sub = tr!("desktop_widgets.turn_it_on_in_settings_widgets");
    (title, sub)
}

fn username_texts() -> (&'static str, &'static str) {
    let title = tr!("desktop_widgets.no_username_set");
    let sub = tr!("desktop_widgets.add_your_github_handle_in_settings_widgets");
    (title, sub)
}

fn loading_texts() -> (&'static str, &'static str) {
    let title = tr!("desktop_widgets.loading");
    let sub = tr!("desktop_widgets.fetching_github_activity");
    (title, sub)
}

fn error_texts() -> (&'static str, &'static str) {
    let title = tr!("desktop_widgets.no_github_data");
    let sub = tr!("desktop_widgets.check_your_connection_or_username_in_settings");
    (title, sub)
}

fn stat_labels() -> [&'static str; 3] {
    [
        tr!("desktop_widgets.repos"),
        tr!("desktop_widgets.followers"),
        tr!("desktop_widgets.following"),
    ]
}

/// Whether a click on the empty-state CTA should open Settings → Widgets.
pub fn hit(ui: &Ui, x: f32, y: f32) -> bool {
    let snap = github::snapshot();
    let needs_cta = !snap.enabled || snap.user.is_empty() || (snap.data.is_none() && snap.error);
    if !needs_cta {
        return false;
    }
    let (bx, by, bw, bh) = chrome::empty_cta_rect(ui, empty_cy(ui));
    x >= bx && x < bx + bw && y >= by && y < by + bh
}

fn avatar(g: *mut GpGraphics, ui: &Ui, t: &mut Texts, cx: f32, cy: f32, r: f32, login: &str, dip: f32) {
    let th = &ui.theme;
    unsafe {
        gfx::fill_circle(g, cx, cy, r, to_argb(th.accent, 0.16));
        gfx::stroke_circle(g, cx, cy, r - 0.5, 1.0, to_argb(th.accent, 0.34));
    }
    let initial = login.chars().next().map(|c| c.to_uppercase().to_string()).unwrap_or_default();
    t.add(ui, initial, DISPLAY, 700, dip, (cx - r, cy - r, r * 2.0, r * 2.0), th.text, CENTER, PRI);
}

fn stat_panel(g: *mut GpGraphics, ui: &Ui, t: &mut Texts, label: &str, value: u32, x: f32, y: f32, w: f32, h: f32, value_dip: f32, label_dip: f32) {
    let th = &ui.theme;
    let r = if h > 70.0 { 22.0 } else { 15.0 };
    unsafe { chrome::tonal_panel(g, ui, x, y, w, h, r) };
    let vh = value_dip + 8.0;
    let vy = y + (h * 0.16).max(6.0);
    let lh = label_dip + 4.0;
    let ly = y + h - lh - if h > 70.0 { 10.0 } else { 6.0 };
    t.add(ui, value.to_string(), DISPLAY, 600, value_dip, (x, vy, w, vh), th.text, CENTER | TAB, PRI);
    t.add(ui, label, TEXT, 500, label_dip, (x + 2.0, ly, w - 4.0, lh), th.text, CENTER, SEC);
}

fn draw_profile(g: *mut GpGraphics, ui: &Ui, t: &mut Texts, d: &github::Stats) {
    let th = &ui.theme;
    let title = if d.name.is_empty() { d.login.as_str() } else { d.name.as_str() };
    let handle = format!("@{}", d.login);
    let labels = stat_labels();
    let values = [d.repos, d.followers, d.following];
    match ui.size {
        Size::One => {
            avatar(g, ui, t, 66.0, 34.0, 19.0, &d.login, 20.0);
            t.add(ui, handle.as_str(), TEXT, 600, 11.0, (6.0, 57.0, ui.cw - 12.0, 17.0), th.text, CENTER | TAB, PRI);
            for (i, (label, value)) in labels.iter().zip(values.iter()).take(2).enumerate() {
                let y = 78.0 + i as f32 * 24.0;
                unsafe { chrome::tonal_pill(g, ui, 12.0, y, ui.cw - 24.0, 21.0, None) };
                let text = format!("{value}  {label}");
                t.add(ui, text, TEXT, 500, 11.0, (14.0, y, ui.cw - 28.0, 21.0), th.text, CENTER | TAB, PRI);
            }
        }
        Size::Wide => {
            avatar(g, ui, t, 32.0, 36.0, 17.0, &d.login, 18.0);
            t.add(ui, title, TEXT, 600, 14.0, (58.0, 18.0, ui.cw - 72.0, 22.0), th.text, LEFT, PRI);
            t.add(ui, handle.as_str(), TEXT, 500, 11.0, (58.0, 39.5, ui.cw - 72.0, 17.0), th.text, LEFT | TAB, SEC);
            let w = (ui.cw - 24.0 - 12.0) / 3.0;
            for i in 0..3 {
                let x = 12.0 + i as f32 * (w + 6.0);
                stat_panel(g, ui, t, labels[i], values[i], x, 68.0, w, 50.0, 19.0, 11.0);
            }
        }
        Size::Tall => {
            avatar(g, ui, t, 138.0, 62.0, 29.0, &d.login, 31.0);
            t.add(ui, title, TEXT, 600, 16.5, (18.0, 98.0, ui.cw - 36.0, 24.0), th.text, CENTER, PRI);
            t.add(ui, handle.as_str(), TEXT, 500, 11.5, (18.0, 124.0, ui.cw - 36.0, 18.0), th.text, CENTER | TAB, SEC);
            let w = (ui.cw - 36.0 - 12.0) / 3.0;
            for i in 0..3 {
                let x = 18.0 + i as f32 * (w + 6.0);
                stat_panel(g, ui, t, labels[i], values[i], x, 164.0, w, 88.0, 24.0, 11.0);
            }
        }
    }
}

pub fn draw(g: *mut GpGraphics, ui: &Ui, t: &mut Texts) {
    let snap = github::snapshot();
    let cy = empty_cy(ui);
    if !snap.enabled {
        let (title, sub) = disabled_texts();
        unsafe { chrome::draw_empty_state(g, ui, t, cy, icons::code, title, sub, Some(open_settings_label())) };
        return;
    }
    if snap.user.is_empty() {
        let (title, sub) = username_texts();
        unsafe { chrome::draw_empty_state(g, ui, t, cy, icons::code, title, sub, Some(open_settings_label())) };
        return;
    }
    let Some(d) = snap.data.as_ref() else {
        if snap.error {
            let (title, sub) = error_texts();
            unsafe { chrome::draw_empty_state(g, ui, t, cy, icons::code, title, sub, Some(open_settings_label())) };
        } else {
            let (title, sub) = loading_texts();
            unsafe { chrome::draw_empty_state(g, ui, t, cy, icons::code, title, sub, None) };
        }
        return;
    };
    draw_profile(g, ui, t, d);
}
