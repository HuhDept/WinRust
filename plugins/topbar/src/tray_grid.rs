//! Unified visual ink grid for tray status glyphs.
//!
//! System status glyphs come from several fonts (Segoe Fluent Icons, MDL2, Noto Serif SC).
//! Their font cells differ, so equal `RECT`s still produce different ink sizes and vertical
//! centres. This module measures the real ink box of each glyph and uniformly fits it into one
//! visual box, then centres that ink on the cell.
//!
//! Glyph sizes follow DPI and the tray icon-size setting (`icon_sc`), never the text scale.

use std::{cell::RefCell, collections::HashMap, mem::zeroed, ptr::null_mut};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
};

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub(crate) struct InkBox {
    pub x0: i32,
    pub y0: i32,
    pub w: i32,
    pub h: i32,
}

#[derive(Clone, Copy)]
struct Mask {
    dc: HDC,
    ink: InkBox,
}

thread_local! {
    static MASKS: RefCell<HashMap<(String, i32, u32), Mask>> = RefCell::new(HashMap::new());
}

/// The Oxid dock uses `mac::status` for its own layout.
pub(crate) fn active() -> bool {
    !crate::mac_dock()
}

/// One metric set for icon size, slot pitch, gap and percentage column (logical px).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Grid {
    pub icon: i32,
    pub slot: i32,
    pub gap: i32,
    pub pct: i32,
}

impl Grid {
    pub(crate) fn new(icon: i32, pct: i32) -> Self {
        let icon = icon.clamp(16, 22);
        Self { icon, slot: icon + 8, gap: 4, pct: pct.max(20) }
    }

    /// Common ink target for every system status glyph, in logical px.
    pub(crate) fn glyph_box(self) -> (i32, i32) {
        (self.icon + 4, 11)
    }
}

pub(crate) fn grid() -> Grid {
    Grid::new(crate::tray::tray_px(), crate::SYS_BAT_PCT)
}

/// Drop cached glyph masks when the icon size, font or theme changes.
pub(crate) fn clear_cache() {
    MASKS.with(|m| {
        for (_, mask) in m.borrow_mut().drain() {
            unsafe { DeleteDC(mask.dc); }
        }
    });
}

unsafe fn glyph_font() -> HFONT {
    let face: Vec<u16> = winrust_common::style::icon_face().encode_utf16().chain([0]).collect();
    CreateFontW(-crate::icon_sc(15).max(1), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, face.as_ptr())
}

/// Render a glyph into a top-down 32-bit DIB and return the DC that owns it plus its ink box.
unsafe fn render_mask(dc: HDC, s: &str, font: HFONT, px: i32, color: u32) -> (HDC, InkBox) {
    let (w, h) = (px * 3, px * 3);
    let mut bmi: BITMAPINFO = zeroed();
    bmi.bmiHeader.biSize = size_of::<BITMAPINFOHEADER>() as u32;
    bmi.bmiHeader.biWidth = w;
    bmi.bmiHeader.biHeight = -h;
    bmi.bmiHeader.biPlanes = 1;
    bmi.bmiHeader.biBitCount = 32;
    bmi.bmiHeader.biCompression = BI_RGB;
    let mut pv: *mut std::ffi::c_void = null_mut();
    let bmp = CreateDIBSection(dc, &bmi, DIB_RGB_COLORS, &mut pv, null_mut(), 0);
    if bmp.is_null() || pv.is_null() {
        if !bmp.is_null() { DeleteObject(bmp); }
        return (null_mut(), InkBox::default());
    }
    let scratch = CreateCompatibleDC(dc);
    let stock = SelectObject(scratch, bmp);
    let old = SelectObject(scratch, font);
    let buf = std::slice::from_raw_parts_mut(pv as *mut u32, (w * h) as usize);
    buf.fill(0);
    crate::text(scratch, s, RECT { left: 0, top: 0, right: w, bottom: h }, colorref_to_argb(color), DT_CENTER);
    GdiFlush();
    let (mut x0, mut y0, mut x1, mut y1) = (w, h, -1, -1);
    for y in 0..h as usize {
        for x in 0..w as usize {
            let p = buf[y * w as usize + x];
            if (p & 0xFF) > 16 || ((p >> 8) & 0xFF) > 16 || ((p >> 16) & 0xFF) > 16 {
                x0 = x0.min(x as i32);
                y0 = y0.min(y as i32);
                x1 = x1.max(x as i32);
                y1 = y1.max(y as i32);
            }
        }
    }
    SelectObject(scratch, old);
    SelectObject(scratch, stock);
    let ink = if x1 >= x0 && y1 >= y0 && x0 > 0 && y0 > 0 && x1 < w - 1 && y1 < h - 1 {
        InkBox { x0, y0, w: x1 - x0 + 1, h: y1 - y0 + 1 }
    } else {
        InkBox::default()
    };
    // `scratch` owns `bmp`; deleting the DC frees the bitmap.
    (scratch, ink)
}

/// Draw one status glyph with its ink uniformly fitted into `grid().glyph_box()`.
/// Returns the physical ink size `(rw, rh)` that was painted.
pub(crate) unsafe fn ink_glyph(dc: HDC, s: &str, cell: RECT, color: u32) -> (i32, i32) {
    let font = glyph_font();
    let old = SelectObject(dc, font);
    let px = crate::icon_sc(15).max(1);
    let key = (s.to_string(), px, color);
    let cached = MASKS.with(|m| m.borrow().get(&key).copied());
    let (src, ink) = match cached {
        Some(v) => (v.dc, v.ink),
        None => {
            let v = render_mask(dc, s, font, px, color);
            if !v.0.is_null() {
                MASKS.with(|m| m.borrow_mut().insert(key, Mask { dc: v.0, ink: v.1 }));
            }
            v
        }
    };
    if src.is_null() || ink.w <= 0 || ink.h <= 0 {
        crate::text(dc, s, cell, color, DT_CENTER);
        SelectObject(dc, old);
        return (0, 0);
    }
    let (bw, bh) = grid().glyph_box();
    let (bw, bh) = (crate::icon_sc(bw).max(1), crate::icon_sc(bh).max(1));
    let k = (bw as f32 / ink.w as f32).min(bh as f32 / ink.h as f32);
    let (rw, rh) = ((ink.w as f32 * k).round().max(1.0) as i32,
                    (ink.h as f32 * k).round().max(1.0) as i32);
    let (x, y) = ((cell.left + cell.right - rw) / 2, (cell.top + cell.bottom - rh) / 2);
    SetStretchBltMode(dc, HALFTONE as i32);
    SetBrushOrgEx(dc, x, y, null_mut());
    StretchBlt(dc, x, y, rw, rh, src, ink.x0, ink.y0, ink.w, ink.h, SRCCOPY);
    SelectObject(dc, old);
    (rw, rh)
}

/// COLORREF is 0x00BBGGRR; a 32-bit DIB pixel is 0xAARRGGBB.
pub(crate) fn colorref_to_argb(c: u32) -> u32 {
    0xFF00_0000 | ((c & 0xFF) << 16) | (c & 0x00FF_00) | ((c >> 16) & 0xFF)
}

/// Draw tray text with its *ink* centred, not its font line box.
pub(crate) unsafe fn ink_text(dc: HDC, s: &str, r: RECT, color: u32, flags: u32) {
    let mut tm: TEXTMETRICW = zeroed();
    GetTextMetricsW(dc, &mut tm);
    let dy = (tm.tmDescent - tm.tmInternalLeading) / 2;
    crate::text(dc, s, RECT { top: r.top + dy, bottom: r.bottom + dy, ..r }, color, flags);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn grid_owns_one_icon_and_glyph_box() {
        let g = Grid::new(16, 40);
        assert_eq!(g, Grid { icon: 16, slot: 24, gap: 4, pct: 40 });
        assert_eq!(g.glyph_box(), (20, 11));
        assert_eq!(Grid::new(10, 0).icon, 16);
        assert_eq!(Grid::new(30, 0).icon, 22);
    }

    #[test]
    fn colorref_converts_to_argb() {
        assert_eq!(colorref_to_argb(0x00123456), 0xFF563412);
    }
}
