//! topbar: macOS dock rounded primitives and vector glyphs.

use super::*;

/// A rounded rectangle path (`rad` = corner radius) in `g`.
pub(super) unsafe fn round_path(x: f32, y: f32, w: f32, h: f32, rad: f32) -> *mut GpPath {
    let d = (2.0 * rad).min(w).min(h).max(0.5);
    let mut path: *mut GpPath = null_mut();
    GdipCreatePath(FillModeAlternate, &mut path);
    GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
    GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
    GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
    GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
    GdipClosePathFigure(path);
    path
}

pub(super) fn argb(c: u32, a: f32) -> u32 {
    ((a.clamp(0.0, 1.0) * 255.0).round() as u32) << 24 | (c & 255) << 16 | (c & 0xFF00) | (c >> 16 & 255)
}

/// A hairline on glass (dividers, separators in panels): solid, a step off the glass.
pub(crate) fn hair() -> u32 {
    if style().light() { rgb(198, 201, 208) } else { rgb(72, 72, 78) }
}

pub(crate) unsafe fn fill_round(dc: HDC, x: f32, y: f32, w: f32, h: f32, rad: f32, c: u32, a: f32) {
    if a <= 0.004 || w <= 0.0 || h <= 0.0 || liquid::fill(dc, x, y, w, h, rad, c, a) {
        return;
    }
    let g = canvas(dc);
    if g.is_null() {
        return;
    }
    fill_on(g, [x, y, w, h], rad, c, a);
    GdipDeleteGraphics(g);
}

/// `fill_round` on a canvas the caller has.
pub(super) unsafe fn fill_on(g: *mut GpGraphics, [x, y, w, h]: [f32; 4], rad: f32, c: u32, a: f32) {
    let path = round_path(x, y, w, h, rad);
    let mut br: *mut GpSolidFill = null_mut();
    GdipCreateSolidFill(argb(c, a), &mut br);
    GdipFillPath(g, br as *mut GpBrush, path);
    GdipDeleteBrush(br as *mut GpBrush);
    GdipDeletePath(path);
}

/// The colour and opacity of a wash of strength `a`.
pub(super) fn wash_of(a: f32) -> (u32, f32) {
    if style().light() { (rgb(20, 24, 34), a * 0.62) } else { (rgb(255, 255, 255), a) }
}

/// A soft rounded wash over the glass (hover, the app in front, the open panel's item) of strength `a`: a veil of
/// white on dark glass, of black on light glass.
pub(crate) unsafe fn wash(dc: HDC, r: RECT, a: f32, rad: i32) {
    let (c, a) = wash_of(a);
    fill_round(dc, r.left as f32, r.top as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32, rad as f32, c, a);
}

/// A card on a glass panel: a soft veil, the light caught by its upper edge. `lit`: 0 at rest, 1 under the pointer.
pub(crate) unsafe fn glass_card(dc: HDC, r: RECT, lit: f32, rad: i32) {
    let (x, y, w, h, rad) = (r.left as f32, r.top as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32, rad as f32);
    let (e, white) = (sc(1).max(1) as f32, rgb(255, 255, 255));
    let (c, a) = if style().light() { (white, 0.5) } else { (rgb(16, 16, 20), 0.34) };
    if liquid::lens(dc, [x, y, w, h], rad, c, a, lit.min(1.5)) {
        return;
    }
    if style().light() {
        fill_round(dc, x, y + e, w, h, rad, rgb(20, 24, 34), 0.05);
        return fill_round(dc, x, y, w, h, rad, white, 0.55 + 0.25 * lit);
    }
    fill_round(dc, x, y, w, h, rad, white, 0.055 + 0.05 * lit);
    let side = (rad * 0.75).min(w / 2.0); // the light ends where the corners turn
    fill_round(dc, x + side, y, w - 2.0 * side, e, 0.0, white, 0.16);
}

/// A drop of glass with round ends (the name of a group): bright above, clear in the middle, light along its rim.
pub(crate) unsafe fn glass_pill(dc: HDC, r: RECT, lit: f32) {
    let size = [r.left as f32, r.top as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32];
    if liquid::lens(dc, size, size[3] / 2.0, rgb(255, 255, 255), if style().light() { 0.6 } else { 0.13 }, 0.4 + 0.5 * lit) {
        return;
    }
    use windows_sys::Win32::Graphics::GdiPlus::{GdipCreateLineBrush, GdipCreatePen2, GdipDrawPath, GdipSetLinePresetBlend, PointF, WrapModeTileFlipXY};
    let g = canvas(dc);
    if g.is_null() {
        return;
    }
    let (x, y, w, h) = (r.left as f32 + 0.5, r.top as f32 + 0.5, (r.right - r.left) as f32 - 1.0, (r.bottom - r.top) as f32 - 1.0);
    let (white, light) = (rgb(255, 255, 255), style().light());
    let k = if light { 2.6 } else { 1.0 + 0.5 * lit };
    let path = round_path(x, y, w, h, h / 2.0);
    let mut pen: *mut GpPen = null_mut();
    for (stops, rim) in [([0.24, 0.07, 0.13], false), ([0.62, 0.12, 0.34], true)] {
        let mut br = null_mut();
        let (a, b) = (PointF { X: 0.0, Y: y - 1.0 }, PointF { X: 0.0, Y: y + h + 1.0 });
        if GdipCreateLineBrush(&a, &b, 0, 0, WrapModeTileFlipXY, &mut br) != 0 || br.is_null() {
            continue;
        }
        GdipSetLinePresetBlend(br, stops.map(|s: f32| argb(white, (s * k).min(0.95))).as_ptr(), [0.0f32, 0.5, 1.0].as_ptr(), 3);
        if !rim {
            GdipFillPath(g, br as *mut GpBrush, path);
        } else if GdipCreatePen2(br as *mut GpBrush, sc(1).max(1) as f32, UnitPixel, &mut pen) == 0 {
            GdipDrawPath(g, pen, path);
            GdipDeletePen(pen);
        }
        GdipDeleteBrush(br as *mut GpBrush);
    }
    GdipDeletePath(path);
    GdipDeleteGraphics(g);
}

/// A round button of glass on the glass.
pub(crate) unsafe fn glass_button(dc: HDC, r: RECT, lit: f32) {
    let [x, y, w, h] = [r.left as f32, r.top as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32];
    let (c, a) = (rgb(255, 255, 255), if style().light() { 0.55 } else { 0.10 });
    if !liquid::lens(dc, [x, y, w, h], w.min(h) / 2.0, c, a, lit) {
        wash(dc, r, 0.12 + 0.08 * lit, (r.right - r.left).min(r.bottom - r.top) / 2);
    }
}

/// Glass in the accent colour: what is on, chosen or to be pressed. Solid enough for the text on it.
pub(crate) unsafe fn glass_accent(dc: HDC, r: RECT, c: u32, lit: f32, rad: i32) {
    let at = [r.left as f32, r.top as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32];
    if !liquid::lens(dc, at, rad as f32, c, 0.94, lit) {
        fill_round(dc, at[0], at[1], at[2], at[3], rad as f32, c, 1.0);
    }
}

/// A field on the glass (the search pill): a lens of its own.
pub(crate) unsafe fn field(dc: HDC, r: RECT, lit: f32, rad: i32) {
    let at = [r.left as f32, r.top as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32];
    let (light, white) = (style().light(), rgb(255, 255, 255));
    let (c, a) = if light { (white, 0.5 + 0.3 * lit) } else { (rgb(16, 16, 20), 0.14) };
    if !liquid::lens(dc, at, rad as f32, c, a, lit.min(1.0) * 0.6) {
        fill_round(dc, at[0], at[1], at[2], at[3], rad as f32, white, if light { a } else { 0.09 + 0.08 * lit });
    }
}

/// Start: four rounded squares in the text colour.
pub(crate) unsafe fn start_mark(dc: HDC, cx: f32, cy: f32, s: f32, c: u32, a: f32) {
    for [x, y, q] in start_tiles(cx, cy, s, true) {
        fill_round(dc, x, y, q, q, q * 0.22, c, a);
    }
}

/// The four squares of `start_mark` (left, top, size); `whole`: on whole pixels.
pub(super) fn start_tiles(cx: f32, cy: f32, s: f32, whole: bool) -> [[f32; 3]; 4] {
    let on = |v: f32| if whole { v.round() } else { v };
    let gap = on(s * 0.1).max(1.0);
    let q = on((s - gap) / 2.0);
    let (x, y) = (on(cx - q - gap / 2.0), on(cy - q - gap / 2.0));
    [(0.0, 0.0), (1.0, 0.0), (0.0, 1.0), (1.0, 1.0)].map(|(i, j)| [x + i * (q + gap), y + j * (q + gap), q])
}

/// Task View: a window with another behind it, in outline.
pub(super) unsafe fn windows_mark(dc: HDC, cx: f32, cy: f32, s: f32, c: u32, a: f32) {
    let g = canvas(dc);
    if g.is_null() {
        return;
    }
    let mut pen: *mut GpPen = null_mut();
    let t = (s * 0.1).max(1.0);
    GdipCreatePen1(argb(c, a), t, UnitPixel, &mut pen);
    let (w, h, off) = (s * 0.72, s * 0.6, s * 0.26);
    let (x, y) = (cx - s / 2.0, cy - (h + off) / 2.0);
    // the one behind: only what shows past the front one (its top and right edges)
    let back = round_path(x + off, y, w, h, s * 0.14);
    windows_sys::Win32::Graphics::GdiPlus::GdipSetClipRectI(g, (x + w + t).floor() as i32, (y - t) as i32, s as i32, (h + off) as i32, windows_sys::Win32::Graphics::GdiPlus::CombineModeReplace);
    windows_sys::Win32::Graphics::GdiPlus::GdipDrawPath(g, pen, back);
    windows_sys::Win32::Graphics::GdiPlus::GdipSetClipRectI(g, x as i32, (y - t) as i32, (s + t) as i32, (off - t * 0.5).ceil() as i32, windows_sys::Win32::Graphics::GdiPlus::CombineModeReplace);
    windows_sys::Win32::Graphics::GdiPlus::GdipDrawPath(g, pen, back);
    windows_sys::Win32::Graphics::GdiPlus::GdipResetClip(g);
    GdipDeletePath(back);
    let front = round_path(x, y + off, w, h, s * 0.14);
    windows_sys::Win32::Graphics::GdiPlus::GdipDrawPath(g, pen, front);
    GdipDeletePath(front);
    GdipDeletePen(pen);
    GdipDeleteGraphics(g);
}

/// A magnifier, drawn (the icon font is sized by the icon setting, a drawn one stays crisp at any size).
pub(super) unsafe fn magnifier(dc: HDC, cx: f32, cy: f32, s: f32, c: u32, a: f32) {
    let g = canvas(dc);
    if g.is_null() {
        return;
    }
    let mut pen: *mut GpPen = null_mut();
    GdipCreatePen1(argb(c, a), (s * 0.13).max(1.0), UnitPixel, &mut pen);
    let d = s * 0.68;
    let (x, y) = (cx - s / 2.0, cy - s / 2.0);
    windows_sys::Win32::Graphics::GdiPlus::GdipDrawEllipse(g, pen, x, y, d, d);
    GdipDrawLine(g, pen, x + d * 0.86, y + d * 0.86, x + s, y + s);
    GdipDeletePen(pen);
    GdipDeleteGraphics(g);
}

/// An upright hairline (a divider).
pub(super) unsafe fn divider(dc: HDC, x: i32, h: i32) {
    let air = (h as f32 * 0.28).min(sc(13) as f32); // a small dock keeps a line worth the name
    fill_round(dc, x as f32, air, sc(1).max(1) as f32, h as f32 - 2.0 * air, 0.0, pal().text, 0.2);
}
