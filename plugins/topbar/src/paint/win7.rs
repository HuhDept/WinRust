//! Windows 7 look bar backgrounds: Aero glass for Win7 and the flat dark surface for Win7 Dark.

use super::*;
use windows_sys::Win32::Graphics::GdiPlus::{
    CompositingModeSourceCopy, GdipFillRectangleI, GdipSetCompositingMode, GdipSetSolidFillColor,
};

/// The Windows 7 look's bar background: Aero glass for the Win7 style, the flat dark surface for Win7 Dark.
pub(crate) unsafe fn win7_layer(dc: HDC, cr: RECT) {
    if win7_aero() {
        aero_layer(dc, cr);
    } else {
        win7_dark_layer(dc, cr);
    }
}

/// A vertical Windows 7 bar: the gradient running left to right, the hairline and the light catch on the screen side.
/// Returns false on a horizontal bar, where the caller draws its own background.
unsafe fn win7_vertical(dc: HDC, cr: RECT) -> bool {
    if !vert() {
        return false;
    }
    let p = i18n::style::bar_pal();
    let (w, h) = (cr.right, cr.bottom);
    let left = mix(p.bg, 0, 0.12);
    let right = mix(p.bg, p.text, 0.04);
    for x in 0..w {
        let c = if w > 1 { mix(left, right, x as f32 / (w - 1) as f32) } else { right };
        fill(dc, RECT { left: x, top: 0, right: x + 1, bottom: h }, c, 0);
    }
    let left_side = i18n::style::side() == i18n::style::Side::Left;
    let edge = if left_side { w - 1 } else { 0 };
    fill(dc, RECT { left: edge, top: 0, right: edge + 1, bottom: h }, mix(p.line, p.text, 0.12), 0);
    let catch = if left_side { 0 } else { 1 };
    fill(dc, RECT { left: catch, top: 0, right: catch + 1, bottom: h }, mix(p.bg, p.text, 0.07), 0);
    true
}

/// The Windows 7 style's bar background: Aero glass (a bright upper half with a sharp break to a deeper lower half,
/// and the hairline facing the windows). The bar is opaque over the desktop; this is the painted look.
unsafe fn aero_layer(dc: HDC, cr: RECT) {
    if win7_vertical(dc, cr) {
        return;
    }
    let p = i18n::style::bar_pal();
    let h = cr.bottom;
    let mut g: *mut GpGraphics = null_mut();
    let use_gp = GdipCreateFromHDC(dc, &mut g) == 0 && !g.is_null();
    let mut br: *mut GpSolidFill = null_mut();
    if use_gp {
        GdipSetCompositingMode(g, CompositingModeSourceCopy);
        GdipCreateSolidFill(0xFF00_0000, &mut br);
    }
    let paint_row = |x: i32, y: i32, w: i32, rh: i32, c: u32| {
        if use_gp && !br.is_null() {
            let argb = 0xFF00_0000 | (c & 255) << 16 | (c & 0xFF00) | (c >> 16 & 255);
            GdipSetSolidFillColor(br, argb);
            GdipFillRectangleI(g, br as *mut GpBrush, x, y, w, rh);
        } else {
            fill_flat(dc, RECT { left: x, top: y, right: x + w, bottom: y + rh }, c, 0);
        }
    };
    // Sakura and Lagoon: the colour runs along the bar from the first glow to the second, with a bright edge to the windows
    if let i18n::style::BackdropKind::TintedGlows([a, b, _]) = i18n::style::resolved_bar().backdrop {
        let step = sc(3).max(1);
        for x in (0..cr.right).step_by(step as usize) {
            let t = x as f32 / cr.right.max(1) as f32;
            paint_row(x, 0, step, h, mix(p.bg, mix(a, b, t), 0.22));
        }
        let edge = if at_top() { h - 2 } else { 0 };
        paint_row(0, edge, cr.right, 2, mix(p.bg, p.accent, 0.75));
        if !br.is_null() { GdipDeleteBrush(br as *mut GpBrush); }
        if use_gp { GdipDeleteGraphics(g); }
        return;
    }
    let half = (h / 2).max(1);
    let white = rgb(255, 255, 255);
    for y in 0..h {
        let c = if y < half {
            mix(p.bg, white, 0.30 - 0.18 * y as f32 / half as f32)
        } else {
            let t = (y - half) as f32 / (h - half).max(1) as f32;
            mix(mix(p.bg, 0, 0.22), mix(p.bg, white, 0.08), t * t)
        };
        paint_row(0, y, cr.right, 1, c);
    }
    // the hairline faces the windows
    let edge = if at_top() { h - 1 } else { 0 };
    paint_row(0, edge, cr.right, 1, mix(p.line, white, 0.12));
    if !at_top() {
        paint_row(0, 1, cr.right, 1, mix(p.bg, white, 0.14));
    }
    if !br.is_null() { GdipDeleteBrush(br as *mut GpBrush); }
    if use_gp { GdipDeleteGraphics(g); }
}

/// The Win7 dark style's bar background, as #1422 drew it: a sleek dark surface (near-black, a faint vertical
/// gradient from a darker top to a slightly lighter bottom, a thin light catch along the top edge and the hairline
/// facing the windows). The bar is opaque over the desktop; this is the painted look.
unsafe fn win7_dark_layer(dc: HDC, cr: RECT) {
    if win7_vertical(dc, cr) {
        return;
    }
    let p = i18n::style::bar_pal();
    let h = cr.bottom;
    // top a touch darker than the bottom
    let top = mix(p.bg, 0, 0.12);
    let bottom = mix(p.bg, p.text, 0.04);
    for y in 0..h {
        let c = if h > 1 { mix(top, bottom, y as f32 / (h - 1) as f32) } else { bottom };
        fill(dc, RECT { left: 0, top: y, right: cr.right, bottom: y + 1 }, c, 0);
    }
    // the light catch under the top edge
    fill(dc, RECT { left: 0, top: 0, right: cr.right, bottom: (h / 6).max(1) }, mix(p.bg, p.text, 0.025), 0);
    // the hairline faces the windows
    let edge = if at_top() { h - 1 } else { 0 };
    fill(dc, RECT { left: 0, top: edge, right: cr.right, bottom: edge + 1 }, mix(p.line, p.text, 0.10), 0);
    if !at_top() {
        fill(dc, RECT { left: 0, top: 1, right: cr.right, bottom: 2 }, mix(p.bg, p.text, 0.07), 0);
    }
}
