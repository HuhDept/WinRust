//! Shared drawing and dialog helpers for the store window.
use crate::*;

pub(crate) type Rgb = (u8, u8, u8);

pub(crate) fn cr(c: u32) -> Rgb {
    (c as u8, (c >> 8) as u8, (c >> 16) as u8)
}
pub(crate) fn mixc(a: u32, b: u32, t: f32) -> u32 {
    let ch = |sh: u32| (((a >> sh) & 255) as f32 + ((((b >> sh) & 255) as f32) - ((a >> sh) & 255) as f32) * t) as u32;
    ch(0) | ch(8) << 8 | ch(16) << 16
}
pub(crate) fn c_bg() -> Rgb { cr(pal().bg) }
pub(crate) fn c_border() -> Rgb { cr(pal().line) }
pub(crate) fn c_sel() -> Rgb { cr(pal().active) }
pub(crate) fn c_accent() -> Rgb { cr(pal().accent) }
pub(crate) fn c_text() -> Rgb { cr(pal().text) }
pub(crate) fn c_dim() -> Rgb { cr(pal().dim) }
pub(crate) fn c_faint() -> Rgb { cr(mixc(pal().dim, pal().bg, 0.4)) }
pub(crate) fn c_menu_bg() -> Rgb { cr(mixc(pal().bg, pal().line, 0.5)) }

pub(crate) fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}
pub(crate) fn rgb(c: Rgb) -> u32 {
    c.0 as u32 | (c.1 as u32) << 8 | (c.2 as u32) << 16
}
pub(crate) fn argb(c: Rgb) -> u32 {
    0xff00_0000 | (c.0 as u32) << 16 | (c.1 as u32) << 8 | c.2 as u32
}

pub(crate) unsafe fn fill(dc: HDC, l: i32, t: i32, r: i32, b: i32, c: Rgb) {
    let br = CreateSolidBrush(rgb(c));
    FillRect(dc, &RECT { left: l, top: t, right: r, bottom: b }, br);
    DeleteObject(br);
}

pub(crate) unsafe fn round_rect(g: *mut GpGraphics, x: f32, y: f32, w: f32, h: f32, r: f32, c: Rgb) {
    let r = if style().square() { 0.5 } else { r };
    let mut path: *mut GpPath = null_mut();
    GdipCreatePath(FillModeAlternate, &mut path);
    let d = r * 2.0;
    GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
    GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
    GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
    GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
    GdipClosePathFigure(path);
    let mut b: *mut GpSolidFill = null_mut();
    GdipCreateSolidFill(argb(c), &mut b);
    GdipFillPath(g, b as *mut GpBrush, path);
    GdipDeleteBrush(b as *mut GpBrush);
    GdipDeletePath(path);
}

pub(crate) unsafe fn text(dc: HDC, font: isize, c: Rgb, mut r: RECT, s: &str, flags: u32) {
    let color = rgb(c);
    let old = SelectObject(dc, font as _);
    SetTextColor(dc, color);
    if flags & DT_PATH_ELLIPSIS == 0 {
        winrust_common::dwrite::draw_text(dc, s, r, color, flags | DT_NOPREFIX);
    } else {
        let w: Vec<u16> = s.encode_utf16().collect();
        DrawTextW(dc, w.as_ptr(), w.len() as i32, &mut r, flags | DT_NOPREFIX);
    }
    SelectObject(dc, old);
}

pub(crate) unsafe fn ask_box(h: HWND, text: &str, flags: u32) -> i32 {
    MessageBoxW(h, wide(text).as_ptr(), wide(winrust_common::tr!("rust_search.winrust_mod_store")).as_ptr(), flags | MB_TOPMOST | MB_SETFOREGROUND)
}

pub(crate) unsafe fn note(text: &str, flags: u32) {
    MessageBoxW(null_mut(), wide(text).as_ptr(), wide(winrust_common::tr!("rust_search.winrust_mod_store")).as_ptr(), flags | MB_TOPMOST | MB_SETFOREGROUND);
}
