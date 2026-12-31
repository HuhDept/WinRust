//! Pure painter for the Action Center panel: dark/light backgrounds, group headers,
//! "Clear all" buttons, and the 4×N Quick Actions grid with Expand/Collapse.

#![allow(unsafe_op_in_unsafe_fn)]

use super::*;
use winrust_common::style::Pal;

/// Panel background color (dark Tier 1).
const BG_DARK: u32 = 0xFF_1F_1F_1F;
/// Panel background color (light Tier 1).
const BG_LIGHT: u32 = 0xFF_F2_F2_F2;

/// Paints the whole Action Center panel into `dc`.
pub unsafe fn paint_action_center(
    dc: HDC,
    rc: RECT,
    pal: &Pal,
    expanded: bool,
    tile_count: usize,
    _f_txt: HFONT,
    f_small: HFONT,
    f_semi: HFONT,
    f_glyph: HFONT,
) {
    let light = style().light();
    let base = if light { BG_LIGHT } else { BG_DARK };
    let edge = mix(base, pal.text, 0.08);

    // Square corners (0 px radius) per spec.
    fill(dc, rc, base, 0);
    fill(dc, RECT { left: rc.left, top: rc.top, right: rc.right, bottom: rc.top + sc(1) }, edge, 0);
    fill(dc, RECT { left: rc.left, top: rc.bottom - sc(1), right: rc.right, bottom: rc.bottom }, edge, 0);
    fill(dc, RECT { left: rc.left, top: rc.top, right: rc.left + sc(1), bottom: rc.bottom }, edge, 0);
    fill(dc, RECT { left: rc.right - sc(1), top: rc.top, right: rc.right, bottom: rc.bottom }, edge, 0);

    let pad = sc(12);
    let mut y = rc.top + pad;

    // ---- Group headers + Clear all ----
    let head_h = sc(28);
    fill(dc, RECT { left: rc.left + pad, top: y, right: rc.right - pad, bottom: y + head_h }, mix(base, pal.text, 0.03), sc(6));
    SelectObject(dc, f_semi);
    text(dc, "Notificaciones", RECT { left: rc.left + pad + sc(8), top: y, right: rc.right - pad - sc(80), bottom: y + head_h }, pal.text, DT_LEFT | DT_VCENTER);
    SelectObject(dc, f_small);
    text(dc, "Borrar todo", RECT { right: rc.right - pad - sc(4), top: y, bottom: y + head_h, left: rc.right - pad - sc(72) }, pal.dim, DT_RIGHT | DT_VCENTER);
    y += head_h + sc(8);

    // ---- Quick Actions grid header + Expand/Collapse ----
    let qhead_h = sc(28);
    fill(dc, RECT { left: rc.left + pad, top: y, right: rc.right - pad, bottom: y + qhead_h }, mix(base, pal.text, 0.03), sc(6));
    SelectObject(dc, f_semi);
    text(dc, "Acciones rápidas", RECT { left: rc.left + pad + sc(8), top: y, right: rc.right - pad - sc(80), bottom: y + qhead_h }, pal.text, DT_LEFT | DT_VCENTER);
    let label = if expanded { "Contraer" } else { "Expandir" };
    SelectObject(dc, f_small);
    text(dc, label, RECT { right: rc.right - pad - sc(4), top: y, bottom: y + qhead_h, left: rc.right - pad - sc(72) }, pal.dim, DT_RIGHT | DT_VCENTER);
    y += qhead_h + sc(8);

    // ---- 4×N tile grid ----
    let area = (rc.left + pad, y, rc.right - 2 * pad, rc.bottom - y - pad);
    let rects = quick_action_tile_rects(area, tile_count, expanded, 1.0);
    for (x, y0, w, h) in rects {
        let tile = RECT { left: x, top: y0, right: x + w, bottom: y0 + h };
        fill(dc, tile, mix(base, pal.text, 0.06), sc(10));
        let badge = RECT { left: x + sc(10), top: y0 + sc(6), right: x + sc(42), bottom: y0 + sc(38) };
        fill(dc, badge, pal.accent, sc(16));
        SelectObject(dc, f_glyph);
        crate::status::themes::control(dc, "\u{E713}", badge, pal.bg, DT_CENTER);
        SelectObject(dc, f_small);
        text(dc, "Acción", RECT { left: x + sc(54), top: y0 + sc(6), right: x + w - sc(6), bottom: y0 + sc(22) }, pal.text, DT_LEFT | DT_END_ELLIPSIS);
        text(dc, "Estado", RECT { left: x + sc(54), top: y0 + sc(24), right: x + w - sc(6), bottom: y0 + sc(38) }, pal.dim, DT_LEFT | DT_END_ELLIPSIS);
    }
}
