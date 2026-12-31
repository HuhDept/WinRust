//! Shared Material You card chrome: layered glass, tonal pills, rounded rings, pill buttons and empty states.

use windows_sys::Win32::Graphics::GdiPlus::*;
use winrust_common::style;
use winrust_common::widgets::Size;
use crate::gfx;
use crate::text::{Texts, CENTER};
use crate::theme::{to_argb, Ui, MUT, PRI, TEXT};

fn round_r(ui: &Ui, h: f32) -> f32 {
    if ui.theme.square { 3.0f32.min(h * 0.5) } else { h * 0.5 }
}

/// The layered frosted card: soft shadow, tinted translucent base, diagonal sheen, hairline border and top rim.
pub unsafe fn draw_glass_card(g: *mut GpGraphics, ui: &Ui, hover: bool) {
    unsafe {
        let th = &ui.theme;
        let (w, h, r) = (ui.cw, ui.ch, ui.radius);
        let layers = 7;
        for i in (1..=layers).rev() {
            let e = i as f32 * 0.8;
            let a = if th.light { 0.026 } else { 0.030 } * (layers + 1 - i) as f32;
            gfx::fill_round(g, -e, -e + 1.8, w + 2.0 * e, h + 2.0 * e, r + e, gfx::argb(0x000000, a));
        }
        let top = if hover { th.card_hover_top } else { th.card_top };
        gfx::fill_round_grad(g, 0.0, 0.0, w, h, r, top, th.card_bottom);
        let path = gfx::rr_path(0.0, 0.0, w, h, r);
        if !path.is_null() {
            if GdipSetClipPath(g, path, CombineModeReplace) == 0 {
                let p1 = PointF { X: 0.0, Y: 0.0 };
                let p2 = PointF { X: w * 0.9, Y: h * 0.95 };
                let a = if th.light { 0.11 } else { 0.075 };
                let c1 = gfx::argb(0xFFFFFF, a);
                let c2 = gfx::argb(0xFFFFFF, 0.0);
                let mut br: *mut GpLineGradient = std::ptr::null_mut();
                if GdipCreateLineBrush(&p1, &p2, c1, c2, WrapModeTile, &mut br) == 0 && !br.is_null() {
                    GdipFillRectangle(g, br as *mut GpBrush, 0.0, 0.0, w, h);
                    GdipDeleteBrush(br as *mut GpBrush);
                }
                // faint cool shade at the bottom so the surface reads as glass, not a flat fill
                let p3 = PointF { X: w * 0.5, Y: h * 0.55 };
                let p4 = PointF { X: w * 0.5, Y: h };
                let sh = gfx::argb(0x000000, if th.light { 0.05 } else { 0.10 });
                let mut br2: *mut GpLineGradient = std::ptr::null_mut();
                if GdipCreateLineBrush(&p3, &p4, gfx::argb(0x000000, 0.0), sh, WrapModeTile, &mut br2) == 0 && !br2.is_null() {
                    GdipFillRectangle(g, br2 as *mut GpBrush, 0.0, 0.0, w, h);
                    GdipDeleteBrush(br2 as *mut GpBrush);
                }
                GdipResetClip(g);
            }
            GdipDeletePath(path);
        }
        let bw = 1.0;
        let bc = if hover { th.border_hover } else { th.border };
        gfx::stroke_round(g, bw * 0.5, bw * 0.5, w - bw, h - bw, (r - bw * 0.5).max(0.0), bc, bw);
        gfx::top_rim(g, w, r, th.rim, 1.0);
    }
}

/// A rounded rectangle filled with a left-to-right two-colour gradient.
pub unsafe fn hgrad_round(g: *mut GpGraphics, x: f32, y: f32, w: f32, h: f32, r: f32, left: u32, right: u32) {
    unsafe {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        let path = gfx::rr_path(x, y, w, h, r);
        if path.is_null() {
            return;
        }
        let p1 = PointF { X: x, Y: y + h * 0.5 };
        let p2 = PointF { X: x + w, Y: y + h * 0.5 };
        let mut br: *mut GpLineGradient = std::ptr::null_mut();
        if GdipCreateLineBrush(&p1, &p2, left, right, WrapModeTile, &mut br) == 0 && !br.is_null() {
            GdipFillPath(g, br as *mut GpBrush, path);
            GdipDeleteBrush(br as *mut GpBrush);
        }
        GdipDeletePath(path);
    }
}

/// A nested tonal pill (radius = half height): neutral wash or a tinted colour wash.
pub unsafe fn tonal_pill(g: *mut GpGraphics, ui: &Ui, x: f32, y: f32, w: f32, h: f32, tint: Option<u32>) {
    unsafe {
        let th = &ui.theme;
        let r = round_r(ui, h);
        let (fill, edge) = match tint {
            Some(c) => (to_argb(c, 0.17), to_argb(c, 0.30)),
            None => {
                if th.light { (gfx::argb(0x000000, 0.055), gfx::argb(0x000000, 0.07)) } else { (gfx::argb(0xFFFFFF, 0.07), gfx::argb(0xFFFFFF, 0.09)) }
            }
        };
        gfx::fill_round(g, x, y, w, h, r, fill);
        gfx::stroke_round(g, x + 0.5, y + 0.5, w - 1.0, h - 1.0, (r - 0.5).max(0.0), edge, 1.0);
    }
}

/// A rounded tonal panel (inner well) with a hairline edge.
pub unsafe fn tonal_panel(g: *mut GpGraphics, ui: &Ui, x: f32, y: f32, w: f32, h: f32, r: f32) {
    unsafe {
        let th = &ui.theme;
        let (fill, edge) = if th.light {
            (gfx::argb(0x000000, 0.045), gfx::argb(0x000000, 0.065))
        } else {
            (gfx::argb(0xFFFFFF, 0.06), gfx::argb(0xFFFFFF, 0.085))
        };
        let rr = if th.square { r.min(3.0) } else { r };
        gfx::fill_round(g, x, y, w, h, rr, fill);
        gfx::stroke_round(g, x + 0.5, y + 0.5, w - 1.0, h - 1.0, (rr - 0.5).max(0.0), edge, 1.0);
    }
}

/// A smooth progress ring with rounded end caps, starting at 12 o'clock.
pub unsafe fn progress_ring(g: *mut GpGraphics, ui: &Ui, cx: f32, cy: f32, r: f32, width: f32, frac: f32, color_argb: u32) {
    unsafe {
        gfx::stroke_circle(g, cx, cy, r, width, ui.theme.track);
        let f = frac.clamp(0.0, 1.0);
        if f >= 0.999 {
            gfx::stroke_circle(g, cx, cy, r, width, color_argb);
        } else if f > 0.004 {
            gfx::arc(g, cx, cy, r, width, color_argb, -90.0, 360.0 * f);
        }
    }
}

/// A rounded progress bar on the theme track.
pub unsafe fn progress_bar(g: *mut GpGraphics, ui: &Ui, x: f32, y: f32, w: f32, h: f32, frac: f32, color_argb: u32) {
    unsafe {
        let r = h * 0.5;
        gfx::fill_round(g, x, y, w, h, r, ui.theme.track);
        let fw = w * frac.clamp(0.0, 1.0);
        if fw > 0.5 {
            gfx::fill_round(g, x, y, fw.max(h).min(w), h, r, color_argb);
        }
    }
}

/// A pill button; accent buttons use the theme accent and its readable on-accent ink.
pub unsafe fn pill_button(g: *mut GpGraphics, ui: &Ui, x: f32, y: f32, w: f32, h: f32, label: &str, accent: bool, enabled: bool, dip: f32, t: &mut Texts) {
    unsafe {
        let th = &ui.theme;
        let r = round_r(ui, h);
        if accent && enabled {
            let top = to_argb(style::mix(th.accent, 0xFFFFFF, 0.18), 0.98);
            gfx::fill_round_grad(g, x, y, w, h, r, top, to_argb(th.accent, 0.94));
        } else {
            tonal_pill(g, ui, x, y, w, h, if accent { Some(th.accent) } else { None });
        }
    }
    let th = &ui.theme;
    let fg = if accent && enabled { style::on_accent() } else { th.text };
    let alpha = if enabled { 1.0 } else { MUT };
    t.add(ui, label, TEXT, 600, dip, (x, y, w, h), fg, CENTER, alpha);
}

/// Background of a circular icon button.
pub unsafe fn circle_button_bg(g: *mut GpGraphics, ui: &Ui, cx: f32, cy: f32, r: f32, accent: bool, enabled: bool) {
    unsafe {
        let th = &ui.theme;
        if accent && enabled {
            gfx::fill_circle(g, cx, cy, r, to_argb(th.accent, 0.96));
        } else {
            let a = if !enabled { 0.035 } else if th.light { 0.055 } else { 0.08 };
            let c = if th.light { gfx::argb(0x000000, a) } else { gfx::argb(0xFFFFFF, a) };
            gfx::fill_circle(g, cx, cy, r, c);
            let edge = if th.light { gfx::argb(0x000000, 0.07) } else { gfx::argb(0xFFFFFF, 0.09) };
            gfx::stroke_circle(g, cx, cy, r - 0.5, 1.0, edge);
        }
    }
}

/// A circular icon badge with a tinted wash, hairline edge and vector glyph inside.
pub unsafe fn icon_badge(g: *mut GpGraphics, cx: f32, cy: f32, r: f32, icon: unsafe fn(*mut GpGraphics, f32, f32, f32, u32), tint: u32) {
    unsafe {
        gfx::fill_circle(g, cx, cy, r, to_argb(tint, 0.16));
        gfx::stroke_circle(g, cx, cy, r - 0.5, 1.0, to_argb(tint, 0.30));
        icon(g, cx, cy, r * 0.54, to_argb(tint, 0.96));
    }
}

fn empty_title_dip(size: Size) -> f32 {
    if size == Size::Tall { 15.0 } else if size == Size::Wide { 13.0 } else { 12.0 }
}

fn empty_sub_dip(size: Size) -> f32 {
    if size == Size::Tall { 11.5 } else { 11.0 }
}

/// The CTA rectangle of an empty state drawn at `cy`, so views can hit-test their button.
pub fn empty_cta_rect(ui: &Ui, cy: f32) -> (f32, f32, f32, f32) {
    let big = ui.size == Size::Tall;
    let (br, top) = if big { (24.0, cy - 66.0) } else if ui.size == Size::Wide { (17.0, cy - 40.0) } else { (15.0, cy - 42.0) };
    let ty = top + br * 2.0 + if big { 14.0 } else { 8.0 };
    let title_d = empty_title_dip(ui.size);
    let sy = ty + title_d + 5.0;
    let sub_d = empty_sub_dip(ui.size);
    let (bw, bh, by) = if big {
        (132.0, 32.0, sy + sub_d + 16.0)
    } else if ui.size == Size::Wide {
        (112.0, 24.0, sy + sub_d + 8.0)
    } else {
        (82.0, 22.0, sy + sub_d + 7.0)
    };
    (ui.cw * 0.5 - bw * 0.5, by, bw, bh)
}

/// Tinted icon badge with a short title, one-line subtitle and an optional pill CTA.
/// Returns the CTA rectangle in card DIP when one was drawn.
pub unsafe fn draw_empty_state(
    g: *mut GpGraphics,
    ui: &Ui,
    t: &mut Texts,
    cy: f32,
    icon: unsafe fn(*mut GpGraphics, f32, f32, f32, u32),
    title: &str,
    sub: &str,
    cta: Option<&str>,
) -> Option<(f32, f32, f32, f32)> {
    let th = &ui.theme;
    let big = ui.size == Size::Tall;
    let (br, top) = if big { (24.0, cy - 66.0) } else if ui.size == Size::Wide { (17.0, cy - 40.0) } else { (15.0, cy - 42.0) };
    let cx = ui.cw * 0.5;
    unsafe { icon_badge(g, cx, top + br, br, icon, th.accent) };
    let ty = top + br * 2.0 + if big { 14.0 } else { 8.0 };
    let title_d = empty_title_dip(ui.size);
    t.add(ui, title, TEXT, 600, title_d, (4.0, ty, ui.cw - 8.0, title_d + 6.0), th.text, CENTER, PRI);
    let sy = ty + title_d + 5.0;
    let sub_d = empty_sub_dip(ui.size);
    t.add(ui, sub, TEXT, 500, sub_d, (2.0, sy, ui.cw - 4.0, sub_d + 6.0), th.secondary, CENTER, PRI);
    let label = cta?;
    let (bx, by, bw, bh) = empty_cta_rect(ui, cy);
    let dip = if big { 12.0 } else { 11.0 };
    unsafe { pill_button(g, ui, bx, by, bw, bh, label, true, true, dip, t) };
    Some((bx, by, bw, bh))
}

/// Clips a diagonal album-art colour wash to a rounded rectangle (used behind active media).
pub unsafe fn color_wash(g: *mut GpGraphics, x: f32, y: f32, w: f32, h: f32, r: f32, tone: u32) {
    unsafe {
        let path = gfx::rr_path(x, y, w, h, r);
        if path.is_null() {
            return;
        }
        if GdipSetClipPath(g, path, CombineModeReplace) == 0 {
            let p1 = PointF { X: x, Y: y };
            let p2 = PointF { X: x + w, Y: y + h };
            let mut br: *mut GpLineGradient = std::ptr::null_mut();
            if GdipCreateLineBrush(&p1, &p2, to_argb(tone, 0.32), to_argb(tone, 0.02), WrapModeTile, &mut br) == 0 && !br.is_null() {
                GdipFillRectangle(g, br as *mut GpBrush, x, y, w, h);
                GdipDeleteBrush(br as *mut GpBrush);
            }
            let mut br2: *mut GpLineGradient = std::ptr::null_mut();
            if GdipCreateLineBrush(&p2, &p1, to_argb(tone, 0.18), to_argb(tone, 0.0), WrapModeTile, &mut br2) == 0 && !br2.is_null() {
                GdipFillRectangle(g, br2 as *mut GpBrush, x, y, w, h);
                GdipDeleteBrush(br2 as *mut GpBrush);
            }
            GdipResetClip(g);
        }
        GdipDeletePath(path);
    }
}

/// Localized widget name centred in the reserved slot below the glass card.
pub unsafe fn card_label(g: *mut GpGraphics, ui: &Ui, t: &mut Texts) {
    if !crate::app::show_labels() {
        return;
    }
    let th = &ui.theme;
    let title = ui.kind.title();
    let chars = title.chars().count() as f32;
    let dip = if chars > 14.0 { 11.0 } else { 11.6 };
    let h = 17.0;
    let w = (chars * dip * 0.62 + 20.0).clamp(40.0, (ui.cw - 16.0).max(40.0));
    let x = (ui.cw - w) * 0.5;
    let y = ui.ch + 3.0;
    let r = if th.square { 3.0 } else { h * 0.5 };
    let fill = gfx::argb(0x000000, if th.light { 0.66 } else { 0.62 });
    unsafe {
        gfx::fill_round(g, x, y, w, h, r, fill);
        gfx::stroke_round(g, x + 0.5, y + 0.5, w - 1.0, h - 1.0, (r - 0.5).max(0.0), gfx::argb(0xFFFFFF, 0.18), 1.0);
    }
    t.add(ui, title, TEXT, 600, dip, (x + 5.0, y, w - 10.0, h), 0xFFFFFF, CENTER, 1.0);
}

/// A tiny coloured status dot used at the start of pills.
pub unsafe fn dot(g: *mut GpGraphics, cx: f32, cy: f32, r: f32, color: u32) {
    unsafe { gfx::fill_circle(g, cx, cy, r, to_argb(color, 0.96)) }
}
