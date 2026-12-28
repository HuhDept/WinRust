//! rust-settings: the window's glass. The picture behind everything (computed once per size and style, then only copied),
//! the translucent cards on it, sliders, and fading things back into that picture.

use super::*;
use windows_sys::Win32::Graphics::GdiPlus::*;
use winrust_common::style::{self, Style};

mod back;
pub(super) use back::{aurora_enabled, backdrop, dib, fade, reload_aurora, set_aurora_enabled, solid_base_color, use_aurora, write_backdrop_pixels};

const WHITE: u32 = 0xFF_FFFF;

pub(super) fn argb(color: u32, a: f32) -> u32 {
    ((a.clamp(0.0, 1.0) * 255.0) as u32) << 24 | (color & 255) << 16 | (color & 0xFF00) | (color >> 16 & 255)
}

/// Runs `f` on an anti-aliased GDI+ canvas for `dc`, always releasing it afterwards. When `dc` draws into a `dib`, GDI+
/// writes its pixels directly: through the DC every translucent shape is read back and copied, ten times slower.
pub(super) unsafe fn with_canvas(dc: HDC, f: impl FnOnce(*mut GpGraphics)) {
    const RGB32: i32 = 0x0002_2009; // PixelFormat32bppRGB
    unsafe {
        let (mut g, mut img) = (null_mut(), null_mut());
        let mut d: DIBSECTION = std::mem::zeroed();
        let n = GetObjectW(GetCurrentObject(dc, OBJ_BITMAP as u32), size_of::<DIBSECTION>() as i32, &mut d as *mut _ as _);
        if n == size_of::<DIBSECTION>() as i32 && !d.dsBm.bmBits.is_null() && d.dsBm.bmBitsPixel == 32 && d.dsBmih.biHeight < 0 {
            GdiFlush();
            if GdipCreateBitmapFromScan0(d.dsBm.bmWidth, d.dsBm.bmHeight, d.dsBm.bmWidthBytes, RGB32, d.dsBm.bmBits as _, &mut img) == Ok && GdipGetImageGraphicsContext(img as _, &mut g) == Ok {
                let mut c: RECT = std::mem::zeroed();
                GetClipBox(dc, &mut c); // the window clips by rectangles only
                GdipSetClipRectI(g, c.left, c.top, c.right - c.left, c.bottom - c.top, CombineModeReplace);
            }
        } else {
            GdipCreateFromHDC(dc, &mut g);
        }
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

/// A card on the picture: a clean flat elevated surface with a subtle 1px hairline border.
pub(super) unsafe fn card(g: *mut GpGraphics, r: RECT, t: &Theme, d: i32) {
    unsafe {
        if t.themed {
            // Leave the cached grain visible across the entire card, even when scrolling.
            fill_rounded_on(g, r, t.card, 0.18, d);
            outline(g, r, t.fg, 0.10, 1.0, d);
        } else if !t.glass {
            fill_rounded_on(g, r, t.card, 1.0, d);
            outline(g, r, if t.light { 0 } else { WHITE }, if t.light { 0.06 } else { 0.07 }, 1.0, d);
        } else if t.light {
            fill_rounded_on(g, r, WHITE, 0.72, d);
            outline(g, r, 0, 0.06, 1.0, d);
        } else {
            fill_rounded_on(g, r, t.card, 0.78, d);
            outline(g, r, WHITE, 0.07, 1.0, d);
        }
    }
}

/// A field, a button or a tile inside a card; `lit` 0..1 brightens it under the pointer.
pub(super) unsafe fn field(g: *mut GpGraphics, r: RECT, t: &Theme, d: i32, lit: f32) {
    unsafe {
        if t.themed {
            fill_rounded_on(g, r, t.bg, 0.22, d);
            fill_rounded_on(g, r, t.accent, 0.13 * lit, d);
            return outline(g, r, t.fg, 0.14 + 0.13 * lit, 1.0, d);
        }
        fill_rounded_on(g, r, t.fg, if t.light { 0.045 } else { 0.085 } + 0.06 * lit, d);
        outline(g, r, t.fg, 0.12 + 0.14 * lit, 1.0, d);
    }
}

/// The chosen thing (a page in the sidebar, a segment, a status that is fine): a crisp Fluent neutral pill with a 3px left accent indicator.
pub(super) unsafe fn chosen(g: *mut GpGraphics, r: RECT, t: &Theme, d: i32) {
    unsafe {
        if t.themed {
            fill_rounded_on(g, r, t.accent, 0.15, d);
            return outline(g, r, t.accent, 0.55, 1.0, d);
        }
        fill_rounded_on(g, r, t.fg, if t.light { 0.05 } else { 0.07 }, d);
        let h = r.bottom - r.top;
        if h > 0 && r.right > r.left {
            let bar_h = ((h as f32 * 0.55).round() as i32).max(4).min(h);
            let bar_y = r.top + (h - bar_h) / 2;
            let bar = RECT { left: r.left, top: bar_y, right: (r.left + 3).min(r.right), bottom: bar_y + bar_h };
            fill_rounded_on(g, bar, t.accent, 1.0, if t.square { 0 } else { 3 });
        }
    }
}

/// Only the edge of a selection. The glass behind the list stays transparent.
pub(super) unsafe fn menu_edge(g:*mut GpGraphics, r:RECT, t:&Theme, d:i32, dpi:i32) {
    if !t.glass || t.square { return; }
    let glow = if t.light { t.accent } else { mix(t.accent, WHITE, 0.35) };
    let scale = dpi as f32 / 96.;
    unsafe {
        for (k,a) in [(3,0.055),(2,0.09),(1,0.17)] {
            let k = (k as f32 * scale).round() as i32;
            let ring = RECT { left:r.left-k,top:r.top-k,right:r.right+k,bottom:r.bottom+k };
            outline(g,ring,glow,a,1.5*scale,d+2*k);
        }
        outline(g,r,glow,if t.light {0.50} else {0.70},scale.max(1.25),d);
    }
}

/// A slider from `l` to `r` (device px) at height `cy`, filled solidly to `v` in `t.accent` with a crisp flat two-ring thumb.
pub(super) unsafe fn slider(g: *mut GpGraphics, l: i32, r: i32, cy: i32, v: Option<f32>, _colors: (u32, u32), t: &Theme, dpi: i32) {
    let p = |v: i32| v * dpi / 96;
    let (h, rd) = (p(4), |v: i32| if t.square { 0 } else { v });
    let bar = RECT { left: l, top: cy - h / 2, right: r, bottom: cy - h / 2 + h };
    unsafe {
        fill_rounded_on(g, bar, t.fg, if t.light { 0.22 } else { 0.18 }, rd(h));
        let Some(v) = v else { return };
        let x = l + ((r - l) as f32 * v.clamp(0.0, 1.0)) as i32;
        let disc = |rad: i32, color: u32, a: f32| fill_rounded_on(g, RECT { left: x - rad, top: cy - rad, right: x + rad, bottom: cy + rad }, color, a, rd(rad * 2));
        if t.themed {
            fill_rounded_on(g, RECT { right: x, ..bar }, t.accent, 1.0, rd(h));
            disc(p(9), t.card, 1.0);
            return disc(p(7), t.fg, 1.0);
        }
        fill_rounded_on(g, RECT { right: x, ..bar }, t.accent, 1.0, rd(h));
        let outer = p(9);
        let thumb = RECT { left: x - outer, top: cy - outer, right: x + outer, bottom: cy + outer };
        fill_rounded_on(g, thumb, if t.light { WHITE } else { t.card }, 1.0, rd(outer * 2));
        outline(g, thumb, t.fg, if t.light { 0.18 } else { 0.24 }, 1.0, rd(outer * 2));
        disc(p(5), t.accent, 1.0);
    }
}

/// A switch that ends at `right`; `at` 0 (off) .. 1 (on), None: disabled. `warm`: the night light's warm knob when on.
pub(super) unsafe fn switch(g: *mut GpGraphics, right: i32, cy: i32, at: Option<f32>, t: &Theme, dpi: i32, warm: bool) {
    let p = |v: i32| v * dpi / 96;
    let (w, h, rd) = (p(42), p(24), |v: i32| if t.square { 0 } else { v });
    let r = RECT { left: right - w, top: cy - h / 2, right, bottom: cy - h / 2 + h };
    unsafe {
        let Some(at) = at else {
            fill_rounded_on(g, r, t.fg, 0.08, rd(h));
            let k = RECT { left: r.left + p(4), top: r.top + p(4), right: r.left + h - p(4), bottom: r.bottom - p(4) };
            return fill_rounded_on(g, k, t.fg, 0.25, rd(h - p(8)));
        };
        if t.themed {
            let x = r.left + p(4) + ((w - h) as f32 * at) as i32;
            let knob = RECT { left: x, top: r.top + p(4), right: x + h - p(8), bottom: r.bottom - p(4) };
            fill_rounded_on(g, r, t.accent, at, rd(h));
            outline(g, r, mix(t.dim, t.accent, at), 1.0, 1.0, rd(h));
            return fill_rounded_on(g, knob, mix(t.dim, t.bg, at), 1.0, rd(h - p(8)));
        }
        fill_rounded_on(g, r, t.accent, at, rd(h));
        outline(g, r, t.fg, 0.42 * (1.0 - at), 1.0, rd(h));
        let x = r.left + p(4) + ((w - h) as f32 * at) as i32;
        let knob_r = RECT { left: x, top: r.top + p(4), right: x + h - p(8), bottom: r.bottom - p(4) };
        let knob_c = if warm {
            mix(mix(t.fg, t.card, if t.light { 0.25 } else { 0.15 }), rgb(255, 232, 196), at)
        } else {
            mix(t.fg, t.on_accent, at)
        };
        let knob_a = if at > 0.5 { 1.0 } else { 0.72 + 0.28 * at };
        fill_rounded_on(g, knob_r, knob_c, knob_a, rd(h - p(8)));
    }
}

/// The colours of the sound's sliders: unified with the active theme accent.
pub(super) fn sound(t: &Theme) -> (u32, u32) {
    (t.accent, t.accent)
}

/// The colours of the screen's slider and of a switch that is on.
pub(super) fn blue(t: &Theme) -> (u32, u32) {
    (t.accent, t.accent)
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
