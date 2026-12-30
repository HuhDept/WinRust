//! topbar: Dynamic Island GDI+ shapes, equalizer, battery badge, and font cache.

use super::*;

/// The battery glyph and its percent, right-aligned in `r`.
pub(super) unsafe fn battery(dc: HDC, r: RECT, pct: i32, ac: bool, glyph_c: u32, text_c: u32, fonts: &Fonts, zoom: f32) {
    SelectObject(dc, fonts.small);
    let pr = RECT { left: r.right - isc(40, zoom), ..r };
    text(dc, &format!("{pct}%"), pr, text_c, DT_RIGHT);
    SelectObject(dc, fonts.glyph);
    text(dc, if ac { "\u{E83E}" } else { "\u{E83F}" }, RECT { left: pr.left - isc(28, zoom), right: pr.left - isc(4, zoom), ..r }, glyph_c, DT_CENTER);
}

/// "Sun, 13 Dec" in the user's language.
pub(super) unsafe fn long_date() -> String {
    let t = display_now();
    let mut b = [0u16; 64];
    let n = GetDateFormatW(0x0400, 0, &t, wide("ddd, d MMM").as_ptr(), b.as_mut_ptr(), 64).max(1) as usize - 1;
    String::from_utf16_lossy(&b[..n])
}

/// Four bars that bounce out of step, centred on `mid`, starting at `x`.
pub(super) unsafe fn equalizer(dc: HDC, x: i32, mid: i32, phase: f32, c: u32, zoom: f32) {
    let (bw, gap, maxh) = (isc(3, zoom).max(2), isc(2, zoom).max(1), isc(14, zoom) as f32);
    for i in 0..4 {
        let k = (phase * (5.0 + i as f32 * 1.7) + i as f32 * 1.3).sin() * 0.5 + 0.5;
        let bh = (maxh * (0.3 + 0.7 * k)).round() as i32;
        let bx = x + i * (bw + gap);
        round_fill(dc, RECT { left: bx, top: mid - bh / 2, right: bx + bw, bottom: mid - bh / 2 + bh }, c, bw as f32);
    }
}

/// A rectangle in `c` (GDI+), rounded unless the style is square.
pub(super) unsafe fn round_fill(dc: HDC, r: RECT, c: u32, d: f32) {
    let argb = 0xFF00_0000 | (c & 255) << 16 | (c & 0xFF00) | (c >> 16 & 255);
    gp_rounded(dc, r.left as f32, r.top as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32, d, false, argb);
}

/// The pill's shape in white on black: `d` is the corner diameter; a notch keeps square top corners.
pub(super) unsafe fn pill_mask(dc: HDC, w: i32, h: i32, d: f32, square_top: bool) {
    gp_rounded(dc, 0.0, 0.0, w as f32, h as f32, d, square_top, 0xFFFF_FFFF);
}

pub(crate) unsafe fn gp_rounded(dc: HDC, x: f32, y: f32, w: f32, h: f32, d: f32, square_top: bool, argb: u32) {
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let mut g: *mut GpGraphics = null_mut();
    if GdipCreateFromHDC(dc, &mut g) != 0 || g.is_null() {
        // no GDI+: a plain GDI round rect (jagged, but there)
        let b = CreateSolidBrush((argb >> 16 & 255) | (argb & 0xFF00) | (argb & 255) << 16);
        let (ob, op) = (SelectObject(dc, b), SelectObject(dc, GetStockObject(NULL_PEN)));
        RoundRect(dc, x as i32, y as i32, (x + w) as i32 + 1, (y + h) as i32 + 1, d as i32, d as i32);
        SelectObject(dc, ob);
        SelectObject(dc, op);
        DeleteObject(b);
        return;
    }
    GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
    GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
    let d = if crate::style().square() { 0.5 } else { d.min(w).min(h).max(0.5) }; // half a pixel: a square
    let mut path: *mut GpPath = null_mut();
    GdipCreatePath(FillModeAlternate, &mut path);
    if square_top {
        // straight across the top edge, round at the bottom
        windows_sys::Win32::Graphics::GdiPlus::GdipAddPathLine(path, x, y, x + w, y);
        GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
        GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
    } else {
        GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
        GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
        GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
        GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
    }
    GdipClosePathFigure(path);
    let mut br: *mut GpSolidFill = null_mut();
    GdipCreateSolidFill(argb, &mut br);
    GdipFillPath(g, br as *mut GpBrush, path);
    GdipDeleteBrush(br as *mut GpBrush);
    GdipDeletePath(path);
    GdipDeleteGraphics(g);
}

pub(super) struct Fonts {
    pub(super) big: HFONT,
    pub(super) semi: HFONT,
    pub(super) title: HFONT,
    pub(super) small: HFONT,
    pub(super) glyph: HFONT,
    pub(super) art: HFONT,
}

thread_local! {
    pub(super) static FONTS: RefCell<Option<(Fonts, u64)>> = const { RefCell::new(None) };
}

pub(crate) fn island_font_pct() -> u32 {
    match crate::opt(Opt::IslandFontPct) {
        0 => 100,
        p => p.clamp(60, 200),
    }
}

/// Small text font used by Dynamic Island mod pills (scaled by `Opt::IslandFontPct` and the active global font).
pub(crate) unsafe fn mod_font(zoom: f32) -> HFONT {
    island_fonts(zoom).small
}

/// The island's fonts, rebuilt whenever scale, zoom, global font face, or `Opt::IslandFontPct` changes.
pub(super) unsafe fn island_fonts(zoom: f32) -> Fonts {
    let face_name = winrust_common::style::sans_face();
    let gface_name = winrust_common::style::icon_face();
    let pct = island_font_pct();
    let key = key_of((SCALE.get().to_bits(), zoom.to_bits(), face_name, gface_name, pct));
    FONTS.with_borrow_mut(|f| {
        if f.as_ref().is_none_or(|(_, k)| *k != key) {
            if let Some((old, _)) = f.take() {
                for h in [old.big, old.semi, old.title, old.small, old.glyph, old.art] {
                    DeleteObject(h);
                }
            }
            let (face, gface) = (wide(face_name), wide(gface_name));
            let fk = pct as f32 / 100.0;
            let text_font = |px: f32, wt: i32| CreateFontW(-((px * fk * SCALE.get() * zoom).round() as i32).max(1), 0, 0, 0, wt, 0, 0, 0, 1, 0, 0, 5, 0, face.as_ptr());
            let glyph_font = |px: f32, wt: i32| CreateFontW(-((px * SCALE.get() * zoom).round() as i32).max(1), 0, 0, 0, wt, 0, 0, 0, 1, 0, 0, 5, 0, gface.as_ptr());
            *f = Some((
                Fonts {
                    big: text_font(24.0, 600),
                    semi: text_font(12.0, 600),
                    title: text_font(13.0, 600),
                    small: text_font(11.0, 400),
                    glyph: glyph_font(13.0, 400),
                    art: glyph_font(17.0, 400),
                },
                key,
            ));
        }
        let (x, _) = f.as_ref().unwrap();
        Fonts { big: x.big, semi: x.semi, title: x.title, small: x.small, glyph: x.glyph, art: x.art }
    })
}
