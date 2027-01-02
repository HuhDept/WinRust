//! What floats over the page: the bar at the bottom and the open drop-down list.

use super::*;

fn panel_rect(cw: i32, ch: i32, dpi: i32, height: i32) -> RECT {
    let p = |v: i32| v * dpi / 96;
    let (cl, cr) = col(cw, dpi);
    let w = (cr - cl - 2*p(space::CONTROL)).max(0).min(p(banner::WIDTH));
    let left = cl + (cr - cl - w) / 2;
    let bottom = ch - p(space::PAGE);
    RECT { left, top: bottom - p(height), right: left + w, bottom }
}

pub(crate) fn message_rect(cw: i32, ch: i32, dpi: i32) -> RECT {
    panel_rect(cw, ch, dpi, banner::MESSAGE_H)
}

pub(crate) struct PromptLayout {
    pub panel: RECT,
    pub field: RECT,
    pub edit: RECT,
    pub accept: RECT,
    pub cancel: RECT,
}

pub(crate) fn prompt_layout(cw: i32, ch: i32, dpi: i32) -> PromptLayout {
    let p = |v: i32| v * dpi / 96;
    let panel = panel_rect(cw, ch, dpi, banner::PROMPT_HEIGHT);
    let inner = inset(panel, p(FORM_PAD));
    let button = |right| RECT { left: right - p(FIELD_H), top: inner.bottom - p(FIELD_H), right, bottom: inner.bottom };
    let cancel = button(inner.right);
    let accept = button(cancel.left - p(space::COMPACT));
    let field = RECT { left: inner.left, right: accept.left - p(space::COMPACT), ..accept };
    let edit = RECT { left: field.left + p(control::TEXT_PAD), right: (field.right - p(control::TEXT_PAD)).max(field.left + p(control::TEXT_PAD)), ..field };
    PromptLayout { panel, field, edit, accept, cancel }
}

/// The safe action stays on the right, with a gap between the two actions even on a narrow window.
pub(crate) fn mode_panel(cw: i32, ch: i32, dpi: i32) -> (RECT, RECT, RECT) {
    let p = |v: i32| v * dpi / 96;
    let panel = panel_rect(cw, ch, dpi, banner::HEIGHT);
    let inner = inset(panel, p(FORM_PAD));
    let w = ((inner.right - inner.left - p(space::CONTROL)) / 2).min(p(banner::ACTION_W));
    let revert = RECT { left: inner.right - w, top: inner.bottom - p(FIELD_H), ..inner };
    let keep = RECT { left: revert.left - p(space::CONTROL) - w, right: revert.left - p(space::CONTROL), ..revert };
    (panel, keep, revert)
}

#[test]
fn prompt_controls_fit_even_at_minimum_width() {
    for dpi in [96, 106, 120, 144, 168, 192] {
        let p = |v: i32| v * dpi / 96;
        for w in [680, 1010, 1920] {
            let PromptLayout { panel, field, edit, accept, cancel } = prompt_layout(p(w), p(440), dpi);
            assert!(panel.top > p(HEAD));
            assert_eq!(field.left - panel.left, panel.bottom - field.bottom);
            assert_eq!(field.bottom - field.top, p(FIELD_H));
            assert!(field.left < edit.left && edit.right < field.right && edit.right - edit.left > p(200));
            assert!(field.right < accept.left && accept.right < cancel.left && cancel.right < panel.right);
        }
    }
}

#[test]
fn mode_buttons_are_disjoint_and_within_the_banner() {
    for dpi in [96, 120, 144, 192] {
        for w in [680, 1010, 1920] {
            let (panel, left, right) = mode_panel(w * dpi / 96, 440 * dpi / 96, dpi);
            assert!(panel.left < left.left && left.right < right.left && right.right < panel.right);
            assert!(panel.top > HEAD * dpi / 96 && left.top > panel.top && left.bottom < panel.bottom);
        }
    }
}

/// Lift banners and lists off the rows they cover. The sign selects the
/// shadow direction so it falls away from the open dropdown's trigger.
unsafe fn floating_surface(mem: HDC, r: RECT, t: &Theme, dpi: i32, list: bool, progress: f32) {
    let p = |v| v * dpi / 96;
    let d = if list { diameter::CONTROL } else { diameter::GROUP };
    let rad = if t.square { 0 } else { p(d) };
    unsafe {
        glass::with_canvas(mem, |g| {
            if !t.contrast {
                let dy = p(popup::SHADOW_Y) * if progress < 0.0 { -1 } else { 1 };
                for i in (1..=popup::SHADOW_SPREAD).rev() {
                    let spread = p(i);
                    let s = inset(r, -spread);
                    let alpha = (popup::SHADOW_SPREAD + 1 - i) as f32 * if t.light { popup::LIGHT_STEP } else { popup::DARK_STEP };
                    glass::fill_rounded_on(g, RECT { top: s.top + dy, bottom: s.bottom + dy, ..s },
                        0, alpha * progress.abs(), if t.square { 0 } else { rad + 2 * spread });
                }
            } else {
                glass::fill_rounded_on(g, inset(r, -p(text_entry::UNDERLINE)), t.fg, 1.0, rad);
            }
            glass::fill_rounded_on(g, r, if list { t.field() } else { t.banner() }, 1.0, rad);
        });
    }
}

/// The floating bar at the bottom: a display change to confirm, a prompt, or a message.
pub(super) unsafe fn paint_bar(mem: HDC, a: &App, t: &Theme, cw: i32, ch: i32) {
    unsafe {
        let p = |v: i32| v * a.dpi / 96;
        let rd = |v: i32| if t.square { 0 } else { p(v) };
        let body = a.fonts[0];
        if a.pending > 0 {
            let (panel, keep, revert) = mode_panel(cw, ch, a.dpi);
            let msg = trf!("rust_settings.reverting_display_changes_in_s", a.pending);
            let back = tr!("rust_settings.revert");
            let yes = tr!("rust_settings.keep_changes");
            floating_surface(mem, panel, t, a.dpi, false, 1.0);
            glass::with_canvas(mem, |g| {
                glass::fill_rounded_on(g, revert, t.banner_field(), 1.0, rd(diameter::CONTROL));
                glass::fill_rounded_on(g, keep, t.accent, 1.0, rd(diameter::CONTROL));
            });
            banner_text(mem, a, t, &msg, panel, keep.top, t.fg);
            text(mem, body, back, revert, t.fg, DT_CENTER);
            text(mem, body, yes, keep, t.on_accent, DT_CENTER);
        } else if let Some(pr) = &a.prompt {
            let mut layout = prompt_layout(cw, ch, a.dpi);
            let header = prompt::measure(mem, a, pr, &mut layout.panel);
            let PromptLayout { panel, field, accept, cancel, .. } = layout;
            floating_surface(mem, panel, t, a.dpi, false, 1.0);
            glass::with_canvas(mem, |g| {
                glass::edit_on(g, field, t, a.dpi, GetFocus() == a.edit as HWND, t.banner_field());
                glass::fill_rounded_on(g, accept, t.accent, 1.0, rd(diameter::CONTROL));
                glass::fill_rounded_on(g, cancel, t.banner_field(), 1.0, rd(diameter::CONTROL));
            });
            let mut ink = Ink::new(panel, 1.0);
            header.paint(&mut ink, t);
            ink.icon(glyph_size::BUTTON, "\u{E73E}", accept, t.on_accent, DT_CENTER);
            ink.icon(glyph_size::CHEVRON, "\u{E711}", cancel, t.fg, DT_CENTER);
            ink.flush(mem, panel, a.dpi, &a.fonts);
        } else if let Some(m) = &a.msg {
            let r = message_rect(cw, ch, a.dpi);
            floating_surface(mem, r, t, a.dpi, false, 1.0);
            banner_text(mem, a, t, m, r, r.bottom - p(FORM_PAD), t.fg);
        }
    }
}

/// Leave two lines for longer translated instructions and validation errors.
unsafe fn banner_text(mem: HDC, a: &App, t: &Theme, shown: &str, panel: RECT, end: i32, color: u32) {
    use winrust_common::dwrite::{draw_text, measure_text};
    let p = |v| v * a.dpi / 96;
    let color = winrust_common::ui::legible(color, t.banner(), surface::TEXT_TARGET);
    let mut label = inset(panel, p(FORM_PAD));
    label.bottom = (label.top + p(banner::LABEL)).min(end);
    let flags = DT_WORDBREAK | DT_NOPREFIX | DT_END_ELLIPSIS;
    unsafe {
        SetBkMode(mem, TRANSPARENT as _);
        for font in [a.fonts[0], a.fonts[3]] {
            SelectObject(mem, font as _);
            let h = measure_text(mem, shown, label.right - label.left, flags).1;
            if h <= label.bottom - label.top {
                label.top += (label.bottom - label.top - h) / 2;
                break;
            }
        }
        draw_text(mem, shown, label, color, flags);
    }
}

/// The open drop-down list: unfolds away from its row, items fade in, the current value has a check mark.
pub(super) unsafe fn paint_pick(mem: HDC, a: &App, t: &Theme, cw: i32, ch: i32) {
    unsafe {
        let p = |v: i32| v * a.dpi / 96;
        let rd = |v: i32| if t.square { 0 } else { p(v) };
        if let (Some((pr, n, down)), Some(pk)) = (pick_geom(a, cw, ch), a.pick.as_ref()) {
            let k = if winrust_common::motion::enabled() {
                let k = (pk.t0.elapsed().as_secs_f32() * 1000.0 / popup::OPEN_MS as f32).min(1.0);
                k * k * (3.0 - 2.0 * k)
            } else {
                1.0 // animation effects off: the list is open whole from its first frame
            };
            let hh = ((pr.bottom - pr.top) as f32 * (0.35 + 0.65 * k)) as i32;
            let r = if down { RECT { bottom: pr.top + hh, ..pr } } else { RECT { top: pr.bottom - hh, ..pr } };
            let surface = t.field();
            floating_surface(mem, r, t, a.dpi, true, if down { k } else { -k });
            let saved = SaveDC(mem);
            IntersectClipRect(mem, r.left, r.top + p(popup::GAP / 2), r.right, r.bottom - p(popup::GAP / 2));
            let mut ink = Ink::new(RECT { top: r.top + p(popup::GAP / 2), bottom: r.bottom - p(popup::GAP / 2), ..r }, 1.0);
            let tone = |c: u32| mix(surface, c, k);
            for j in 0..n {
                let idx = pk.top + j;
                let ir = RECT { left: pr.left + p(popup::PAD), top: pr.top + popup::item_edge(j, a.dpi), right: pr.right - p(popup::PAD), bottom: pr.top + popup::item_edge(j + 1, a.dpi) };
                let focused = pk.hover == Some(idx) && (pk.keyboard || t.contrast);
                if pk.hover == Some(idx) {
                    shape(mem, ir, if focused { tone(t.accent) } else { mix(surface, t.fg, surface::OPTION_HOVER * k) }, rd(diameter::MENU_ITEM));
                }
                let sel = pk.cur == Some(idx);
                ink.body(type_scale::BODY, &pk.items[idx], RECT { left: pr.left + p(control::TEXT_PAD), right: pr.right - p(control::ICON_SLOT), ..ir }, tone(if focused { t.on_accent } else { t.fg }), DT_LEFT);
                if sel {
                    ink.icon(glyph_size::CHECK, "\u{E73E}", RECT { left: pr.right - p(control::ICON_SLOT), right: pr.right, ..ir }, tone(if focused { t.on_accent } else { t.accent }), DT_CENTER);
                }
            }
            // a thin scroll thumb when not everything fits
            let total = pk.items.len();
            if total > n {
                let (th, tt) = (r.bottom - r.top - p(2 * space::COMPACT), r.top + p(space::COMPACT));
                let (a0, a1) = (tt + th * pk.top as i32 / total as i32, tt + th * (pk.top + n) as i32 / total as i32);
                let right = r.right - p(popup::PAD / 2);
                shape(mem, RECT { left: right - p(scrollbar::WIDTH), top: a0, right, bottom: a1 }, tone(t.dim), rd(scrollbar::WIDTH));
            }
            RestoreDC(mem, saved);
            ink.flush(mem, r, a.dpi, &a.fonts);
        }
    }
}
