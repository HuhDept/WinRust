//! Shared painting helpers for fields, focus, switches and sliders.

use super::*;
use windows_sys::Win32::Graphics::GdiPlus::*;
use winrust_common::style;

mod back;
pub(super) use back::{backdrop, dib, fade};

pub(super) use style::argb;

/// Runs `f` on an anti-aliased GDI+ canvas for `dc`, always releasing it afterwards. When `dc` draws into a `dib`, GDI+
/// writes its pixels directly: through the DC every translucent shape is read back and copied, ten times slower.
pub(super) unsafe fn with_canvas(dc: HDC, f: impl FnOnce(*mut GpGraphics)) {
    const PARGB32: i32 = 0x000e_200b; // PixelFormat32bppPARGB
    const RGB32: i32 = 0x0002_2009; // PixelFormat32bppRGB
    unsafe {
        let (mut g, mut img) = (null_mut(), null_mut());
        let mut d: DIBSECTION = std::mem::zeroed();
        let n = GetObjectW(GetCurrentObject(dc, OBJ_BITMAP as u32), size_of::<DIBSECTION>() as i32, &mut d as *mut _ as _);
        let layer = draw::wheel::transparent(dc);
        if n == size_of::<DIBSECTION>() as i32 && !d.dsBm.bmBits.is_null() && d.dsBm.bmBitsPixel == 32 && d.dsBmih.biHeight < 0 {
            GdiFlush();
            let format = if layer { PARGB32 } else { RGB32 };
            if GdipCreateBitmapFromScan0(d.dsBm.bmWidth, d.dsBm.bmHeight, d.dsBm.bmWidthBytes, format, d.dsBm.bmBits as _, &mut img) == Ok && GdipGetImageGraphicsContext(img as _, &mut g) == Ok {
                let mut c: RECT = std::mem::zeroed();
                GetClipBox(dc, &mut c); // the window clips by rectangles only
                GdipSetClipRectI(g, c.left, c.top, c.right - c.left, c.bottom - c.top, CombineModeReplace);
            }
        } else if !layer {
            GdipCreateFromHDC(dc, &mut g);
        }
        if layer && g.is_null() { draw::wheel::failed(); }
        if !g.is_null() {
            GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
            GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
            f(g);
            GdipDeleteGraphics(g);
        }
        if !img.is_null() {
            GdipDisposeImage(img as _);
        }
    }
}

unsafe fn rounded(x: f32, y: f32, w: f32, h: f32, d: f32) -> *mut GpPath {
    unsafe {
        let mut path = null_mut();
        GdipCreatePath(FillModeAlternate, &mut path);
        if d <= 0.5 {
            GdipAddPathRectangle(path, x, y, w, h);
            return path;
        }
        let d = d.min(w).min(h);
        GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
        GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
        GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
        GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
        GdipClosePathFigure(path);
        path
    }
}

/// Fills a rounded (sharp when `d <= 0`) rect with opacity `a`; skips empty rects and zero alpha.
pub(super) unsafe fn fill_rounded_on(g: *mut GpGraphics, r: RECT, color: u32, a: f32, d: i32) {
    if a <= 0.0 || r.right <= r.left || r.bottom <= r.top {
        return;
    }
    unsafe {
        let mut br = null_mut();
        if GdipCreateSolidFill(argb(color, a), &mut br) != Ok || br.is_null() {
            return;
        }
        let (x, y, w, h) = (r.left as f32, r.top as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32);
        if d <= 0 {
            GdipFillRectangle(g, br as *mut GpBrush, x, y, w, h);
        } else {
            let path = rounded(x, y, w, h, d as f32);
            GdipFillPath(g, br as *mut GpBrush, path);
            GdipDeletePath(path);
        }
        GdipDeleteBrush(br as *mut GpBrush);
    }
}

pub(super) unsafe fn outline(g: *mut GpGraphics, r: RECT, color: u32, a: f32, width: f32, d: i32) {
    unsafe {
        let mut pen = null_mut();
        if GdipCreatePen1(argb(color, a), width, UnitPixel, &mut pen) != Ok || pen.is_null() {
            return;
        }
        let half = width / 2.0;
        let path = rounded(r.left as f32 + half, r.top as f32 + half, (r.right - r.left) as f32 - width, (r.bottom - r.top) as f32 - width, d as f32 - width);
        GdipDrawPath(g, pen, path);
        GdipDeletePath(path);
        GdipDeletePen(pen);
    }
}

/// A field, a button or a tile inside a card; `lit` 0..1 brightens it under the pointer.
pub(super) unsafe fn field(g: *mut GpGraphics, r: RECT, t: &Theme, d: i32, lit: f32) {
    unsafe { fill_rounded_on(g, r, mix(t.field(), t.fg, 0.04 * lit), 1.0, d); }
}

/// The open field and popup share one opaque fill over different backgrounds.
pub(super) unsafe fn combo(g: *mut GpGraphics, r: RECT, t: &Theme, dpi: i32) {
    let d = if t.square { 0 } else { diameter::CONTROL * dpi / 96 };
    unsafe { fill_rounded_on(g, r, t.field(), 1.0, d); }
}

/// A native edit sits on the same field surface as a dropdown.
pub(super) unsafe fn edit_surface(g: *mut GpGraphics, r: RECT, t: &Theme, dpi: i32, focused: bool) {
    unsafe { edit_on(g, r, t, dpi, focused, t.field()); }
}

pub(super) unsafe fn edit_on(g: *mut GpGraphics, r: RECT, t: &Theme, dpi: i32, focused: bool, bg: u32) {
    unsafe {
        fill_rounded_on(g, r, bg, 1.0, if t.square { 0 } else { diameter::CONTROL*dpi/96 });
        if focused {
            let inset = space::TIGHT * dpi / 96;
            let line = (text_entry::UNDERLINE * dpi / 96).max(1);
            let mark = RECT { left: r.left + inset, right: r.right - inset, top: r.bottom - line, ..r };
            fill_rounded_on(g, mark, t.accent, 1.0, if t.square { 0 } else { line });
        }
    }
}

/// A slider from `l` to `r` (device px) at height `cy`, filled to `v` in the accent colour; without a value only its track.
pub(super) unsafe fn slider(g: *mut GpGraphics, l: i32, r: i32, cy: i32, v: Option<f32>, t: &Theme, dpi: i32, hot: bool, held: bool) {
    let p = |v: i32| v * dpi / 96;
    let (h, rd) = (p(control::TRACK_H), |v: i32| if t.square { 0 } else { v });
    let bar = RECT { left: l, top: cy - h / 2, right: r, bottom: cy - h / 2 + h };
    unsafe {
        fill_rounded_on(g, bar, t.track(), 1.0, rd(h));
        let Some(v) = v else { return };
        let x = l + ((r - l) as f32 * v.clamp(0.0, 1.0)).round() as i32;
        let disc = |rad: i32, color: u32, a: f32| fill_rounded_on(g, RECT { left: x - rad, top: cy - rad, right: x + rad, bottom: cy + rad }, color, a, rd(rad * 2));
        fill_rounded_on(g, RECT { right: x, ..bar }, t.accent, 1.0, rd(h));
        disc(p(control::THUMB_RADIUS), t.group(), 1.0);
        disc(p(if held { control::THUMB_HELD } else if hot { control::THUMB_HOT } else { control::THUMB_NORMAL }), t.accent, 1.0);
    }
}

/// A switch that ends at `right`; `at` 0 (off) .. 1 (on), None: disabled. `warm`: the night light's amber knob.
pub(super) unsafe fn switch(g: *mut GpGraphics, right: i32, cy: i32, at: Option<f32>, t: &Theme, dpi: i32, warm: bool) {
    let p = |v: i32| v * dpi / 96;
    let (w, h, rd) = (p(control::SWITCH_W), p(control::SWITCH_H), |v: i32| if t.square { 0 } else { v });
    let r = RECT { left: right - w, top: cy - h / 2, right, bottom: cy - h / 2 + h };
    unsafe {
        let Some(at) = at else {
            fill_rounded_on(g, r, t.fg, 0.08, rd(h));
            let k = RECT { left: r.left + p(2), top: r.top + p(2), right: r.left + h - p(2), bottom: r.bottom - p(2) };
            return fill_rounded_on(g, k, t.fg, 0.25, rd(h - p(4)));
        };
        let active = if warm && !t.contrast { if t.light { rgb(158, 88, 16) } else { rgb(235, 162, 80) } } else { t.accent };
        let x = r.left + p(control::SWITCH_INSET) + ((w - h) as f32 * at) as i32;
        let track = mix(t.track(), active, at);
        fill_rounded_on(g, r, track, 1.0, rd(h));
        let knob = winrust_common::ui::legible(t.bg, track, surface::CONTROL_TARGET);
        fill_rounded_on(g, RECT { left: x, top: r.top + p(control::SWITCH_INSET), right: x + h - p(2 * control::SWITCH_INSET), bottom: r.bottom - p(control::SWITCH_INSET) }, knob, 1.0, rd(h - p(2 * control::SWITCH_INSET)));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn colours_keep_their_channels() {
        assert_eq!(argb(rgb(1, 2, 3), 1.0), 0xFF01_0203);
        assert_eq!(argb(rgb(1, 2, 3), 0.0), 0x0001_0203);
    }
}
