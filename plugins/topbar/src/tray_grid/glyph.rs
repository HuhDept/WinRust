//! Win32 ink-bound glyph rasterization, caching, and ink-centered text rendering.

use super::*;
use windows_sys::Win32::Graphics::Gdi::{
    FIXED, GGO_GRAY8_BITMAP, GLYPHMETRICS, GetGlyphOutlineW, GetTextMetricsW, MAT2, TEXTMETRICW,
};
use windows_sys::Win32::Graphics::GdiPlus::{
    GdipCreateBitmapFromScan0, GdipDisposeImage, GdipDrawImageRectI, GdipSetInterpolationMode,
    GdipSetPixelOffsetMode, InterpolationModeHighQualityBicubic, PixelOffsetModeHighQuality,
};

const RASTER_PX: i32 = 64;
const INK_THRESHOLD: u8 = 32; // ~12.5% of full coverage: ignores antialiasing fringes

#[derive(Clone)]
pub(super) struct GlyphMask {
    pub(super) w: i32,
    pub(super) h: i32,
    alpha: Vec<u8>,
    /// Inclusive vertical band (in raster rows) of the main body outline.
    /// A small laterally offset accessory that protrudes beyond it (e.g. a charging bolt)
    /// is excluded so it cannot pull the body's optical axis off the slot center.
    pub(super) body_y0: i32,
    pub(super) body_y1: i32,
}

thread_local! {
    static MASKS: RefCell<HashMap<(&'static str, char), Option<GlyphMask>>> = RefCell::new(HashMap::new());
    static PCT_CACHE: Cell<(u64, i32)> = const { Cell::new((0, 0)) };
    static FALLBACK_FONTS: RefCell<HashMap<(&'static str, i32), HFONT>> = RefCell::new(HashMap::new());
}

/// Drops cached glyph ink masks, DPI-only fallback fonts, and percentage measurements (call on style/font reload).
pub(crate) fn invalidate() {
    MASKS.with_borrow_mut(HashMap::clear);
    PCT_CACHE.set((0, 0));
    FALLBACK_FONTS.with_borrow_mut(|fonts| {
        for (_, f) in fonts.drain() {
            if !f.is_null() {
                unsafe { DeleteObject(f) };
            }
        }
    });
}

fn pct_logical_width() -> i32 {
    let scale = display_scale().max(0.5);
    let fonts = unsafe { bar_fonts() };
    let key = crate::FONTS.get()[0].1 ^ key_of(scale.to_bits());
    let (cached_key, cached_w) = PCT_CACHE.get();
    if cached_key == key && cached_w > 0 {
        return cached_w;
    }
    let w = unsafe {
        let dc = CreateCompatibleDC(null_mut());
        if dc.is_null() {
            return 34;
        }
        let px = text_size(dc, fonts[0], "100%").0;
        DeleteDC(dc);
        ((px as f32 / scale).ceil() as i32 + 2).max(20)
    };
    PCT_CACHE.set((key, w));
    w
}

/// Active tray grid metrics for the current bar orientation, icon size, text scale, and language label.
pub(crate) fn metrics() -> Grid {
    let icon = crate::tray::tray_px();
    let pct = pct_logical_width();
    LANG_LABEL.with_borrow(|label| Grid::new(icon, pct, label, vert(), opt(Opt::NoBatteryPct) == 0))
}

pub(super) fn measure_mask(face: &'static str, ch: char) -> Option<GlyphMask> {
    if ch == '\0' {
        return None;
    }
    MASKS.with_borrow_mut(|cache| {
        if let Some(hit) = cache.get(&(face, ch)) {
            return hit.clone();
        }
        if cache.len() >= 128 {
            cache.clear();
        }
        let built = unsafe { rasterize_glyph_mask(face, ch) };
        cache.insert((face, ch), built.clone());
        built
    })
}

/// Detects the vertical band of a glyph's main body outline from its alpha mask.
///
/// The 8-connected component with the largest bounding-box area is the primary outline
/// (battery shell, speaker cone, widest Wi-Fi arc). Components belonging to the same
/// silhouette — enclosed in the primary, sharing its horizontal center, or symmetric about
/// its vertical center — extend the body band. A small component that is laterally offset
/// and protrudes past the primary's vertical span is an accessory (such as a charging
/// lightning bolt) and does not take part in the optical axis.
fn body_band(w: i32, h: i32, alpha: &[u8]) -> (i32, i32) {
    struct Comp { x0: i32, y0: i32, x1: i32, y1: i32, mass: u32 }
    let (ww, hh) = (w.max(0) as usize, h.max(0) as usize);
    if ww == 0 || hh == 0 || alpha.len() < ww * hh {
        return (0, h - 1);
    }
    let solid = |x: usize, y: usize| alpha[y * ww + x] >= INK_THRESHOLD;
    let mut seen = vec![false; ww * hh];
    let mut comps = Vec::new();
    for y in 0..hh {
        for x in 0..ww {
            if seen[y * ww + x] || !solid(x, y) { continue }
            let mut stack = vec![(x, y)];
            seen[y * ww + x] = true;
            let (mut x0, mut y0, mut x1, mut y1, mut mass) = (x as i32, y as i32, x as i32, y as i32, 0u32);
            while let Some((cx, cy)) = stack.pop() {
                x0 = x0.min(cx as i32);
                y0 = y0.min(cy as i32);
                x1 = x1.max(cx as i32);
                y1 = y1.max(cy as i32);
                mass += alpha[cy * ww + cx] as u32;
                for dy in -1i32..=1 {
                    for dx in -1i32..=1 {
                        let (nx, ny) = (cx as i32 + dx, cy as i32 + dy);
                        if nx < 0 || ny < 0 || nx >= ww as i32 || ny >= hh as i32 { continue }
                        let (nx, ny) = (nx as usize, ny as usize);
                        if !seen[ny * ww + nx] && solid(nx, ny) {
                            seen[ny * ww + nx] = true;
                            stack.push((nx, ny));
                        }
                    }
                }
            }
            comps.push(Comp { x0, y0, x1, y1, mass });
        }
    }
    let Some(primary) = comps.iter().max_by_key(|c| ((c.x1 - c.x0 + 1) * (c.y1 - c.y0 + 1), c.mass)) else {
        return (0, h - 1);
    };
    let pcx = (primary.x0 + primary.x1) as f32 / 2.0;
    let pcy = (primary.y0 + primary.y1) as f32 / 2.0;
    let cx_tol = (primary.x1 - primary.x0 + 1) as f32 * 0.25;
    let (mut by0, mut by1) = (primary.y0, primary.y1);
    for c in &comps {
        let cx = (c.x0 + c.x1) as f32 / 2.0;
        let cy = (c.y0 + c.y1) as f32 / 2.0;
        let enclosed = c.x0 >= primary.x0 && c.x1 <= primary.x1 && c.y0 >= primary.y0 && c.y1 <= primary.y1;
        let centered = (cx - pcx).abs() <= cx_tol;
        let symmetric = (cy - pcy).abs() <= 1.0;
        if enclosed || centered || symmetric {
            by0 = by0.min(c.y0);
            by1 = by1.max(c.y1);
        }
    }
    (by0, by1)
}

unsafe fn rasterize_glyph_mask(face: &str, ch: char) -> Option<GlyphMask> {
    let dc = CreateCompatibleDC(null_mut());
    if dc.is_null() {
        return None;
    }
    let wf = wide(face);
    let font = CreateFontW(-RASTER_PX, 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, wf.as_ptr());
    if font.is_null() {
        DeleteDC(dc);
        return None;
    }
    let old = SelectObject(dc, font);
    let one = FIXED { fract: 0, value: 1 };
    let zero = FIXED { fract: 0, value: 0 };
    let mat = MAT2 { eM11: one, eM12: zero, eM21: zero, eM22: one };
    let mut gm: GLYPHMETRICS = zeroed();
    let bytes = GetGlyphOutlineW(dc, ch as u32, GGO_GRAY8_BITMAP, &mut gm, 0, null_mut(), &mat);
    let mask = if bytes != u32::MAX && bytes > 0 && gm.gmBlackBoxX > 0 && gm.gmBlackBoxY > 0 {
        let mut raw = vec![0u8; bytes as usize];
        let got = GetGlyphOutlineW(dc, ch as u32, GGO_GRAY8_BITMAP, &mut gm, bytes, raw.as_mut_ptr().cast(), &mat);
        if got != u32::MAX {
            let (w, h) = (gm.gmBlackBoxX as usize, gm.gmBlackBoxY as usize);
            let stride = (w + 3) & !3;
            if stride * h <= raw.len() {
                let mut alpha = Vec::with_capacity(w * h);
                for y in 0..h {
                    for &g in &raw[y * stride..y * stride + w] {
                        alpha.push(((g.min(64) as u32 * 255 + 32) / 64) as u8);
                    }
                }
                let (body_y0, body_y1) = body_band(w as i32, h as i32, &alpha);
                Some(GlyphMask { w: w as i32, h: h as i32, alpha, body_y0, body_y1 })
            } else {
                None
            }
        } else {
            None
        }
    } else {
        None
    };
    SelectObject(dc, old);
    DeleteObject(font);
    DeleteDC(dc);
    mask
}

unsafe fn fallback_glyph_font(face: &'static str, px: i32) -> HFONT {
    FALLBACK_FONTS.with_borrow_mut(|fonts| {
        if let Some(&f) = fonts.get(&(face, px)) {
            return f;
        }
        if fonts.len() >= 16 {
            for (_, f) in fonts.drain() {
                if !f.is_null() {
                    DeleteObject(f);
                }
            }
        }
        let wf = wide(face);
        let f = CreateFontW(-px.max(1), 0, 0, 0, 400, 0, 0, 0, 1, 0, 0, 5, 0, wf.as_ptr());
        fonts.insert((face, px), f);
        f
    })
}

unsafe fn draw_tinted_mask(dc: HDC, mask: &GlyphMask, dst: RECT, color: u32) -> bool {
    let (dw, dh) = (dst.right - dst.left, dst.bottom - dst.top);
    if dw <= 0 || dh <= 0 || mask.w <= 0 || mask.h <= 0 {
        return false;
    }
    let [r, g, b, _] = color.to_le_bytes();
    let mut pixels = vec![0u32; (mask.w * mask.h) as usize];
    for (p, &a) in pixels.iter_mut().zip(&mask.alpha) {
        *p = u32::from_le_bytes([b, g, r, a]);
    }
    let mut bitmap = null_mut();
    // PixelFormat32bppARGB; `pixels` stays alive until `GdipDisposeImage`.
    if GdipCreateBitmapFromScan0(mask.w, mask.h, mask.w * 4, 0x0026_200A, pixels.as_mut_ptr().cast(), &mut bitmap) != 0 {
        return false;
    }
    let mut graphics = null_mut();
    let mut ok = false;
    if GdipCreateFromHDC(dc, &mut graphics) == 0 && !graphics.is_null() {
        GdipSetInterpolationMode(graphics, InterpolationModeHighQualityBicubic);
        GdipSetPixelOffsetMode(graphics, PixelOffsetModeHighQuality);
        ok = GdipDrawImageRectI(graphics, bitmap.cast(), dst.left, dst.top, dw, dh) == 0;
        GdipDeleteGraphics(graphics);
    }
    GdipDisposeImage(bitmap.cast());
    ok
}

/// Draws a system status glyph fitted by its measured ink bounds into the shared DPI-only grid box.
pub(crate) unsafe fn ink_glyph(dc: HDC, s: &str, cell: RECT, color: u32) -> (i32, i32) {
    let (bw, bh) = metrics().glyph_box();
    let scale = display_scale();
    let cell_w = (cell.right - cell.left).max(1);
    let cell_h = (cell.bottom - cell.top).max(1);
    let target_w = glyph_px_for_dpi(scale, bw).min(cell_w);
    let target_h = glyph_px_for_dpi(scale, bh).min(cell_h);
    let ch = s.chars().next().unwrap_or('\0');
    let face = winrust_common::style::icon_face_for(ch);
    if let Some(mask) = measure_mask(face, ch)
        && let Some((rw, rh)) = fit_scale((mask.w, mask.h), target_w, target_h)
        && draw_tinted_mask(dc, &mask, optical_rect(cell, &mask, rw, rh), color)
    {
        return (rw, rh);
    }
    let fallback = fallback_glyph_font(face, glyph_px_for_dpi(scale, metrics().icon));
    let old = SelectObject(dc, fallback);
    text(dc, s, cell, color, DT_CENTER);
    SelectObject(dc, old);
    (target_w, target_h)
}

/// Places a full-ink fitted glyph horizontally centered in `cell` and aligns its body axis
/// vertically with the cell center. `(w, h)` comes from `fit_scale` on the full ink bounds,
/// so scaling never overflows the slot; only the vertical placement compensates for an
/// accessory that protrudes beyond the main body (e.g. a charging lightning bolt).
pub(super) fn optical_rect(cell: RECT, mask: &GlyphMask, w: i32, h: i32) -> RECT {
    let mut r = center_rect(cell, w, h);
    let body_center = (mask.body_y0 + mask.body_y1 + 1) as f32 / 2.0;
    let ink_center = mask.h as f32 / 2.0;
    let dy = ((body_center - ink_center) * h as f32 / mask.h as f32).round() as i32;
    r.top -= dy;
    r.bottom -= dy;
    r
}

/// Draws tray text with its visible ink centered vertically on `r` (compensating for font ascent/descent).
pub(crate) unsafe fn ink_text(dc: HDC, s: &str, r: RECT, color: u32, flags: u32) {
    let mut tm: TEXTMETRICW = zeroed();
    let dy = if GetTextMetricsW(dc, &mut tm) != 0 {
        ink_text_dy(tm.tmDescent, tm.tmInternalLeading)
    } else {
        0
    };
    text(dc, s, RECT { top: r.top + dy, bottom: r.bottom + dy, ..r }, color, flags);
}

#[cfg(test)]
mod tests {
    use super::*;

    fn synthetic(rows: &[&str]) -> GlyphMask {
        assert!(rows.iter().all(|r| r.len() == rows[0].len()));
        let w = rows[0].len() as i32;
        let h = rows.len() as i32;
        let alpha: Vec<u8> = rows.iter().flat_map(|r| r.bytes().map(|c| match c {
            b'#' => 255,
            b'+' => 96,
            _ => 0,
        })).collect();
        let (body_y0, body_y1) = body_band(w, h, &alpha);
        GlyphMask { w, h, alpha, body_y0, body_y1 }
    }

    #[test]
    fn lateral_protruding_accessory_does_not_move_body_axis() {
        // 24x16: wide shell outline at rows 4..15 (x 7..23), small bolt at rows 0..8 (x 0..4).
        let art = [
            "#.......................",
            "##......................",
            ".##.....................",
            ".###....................",
            ".......#################",
            ".......#...............#",
            ".......#...............#",
            ".......#...............#",
            ".......#...............#",
            ".......#...............#",
            ".......#...............#",
            ".......#...............#",
            ".......#...............#",
            ".......#...............#",
            ".......#...............#",
            ".......#################",
        ];
        let m = synthetic(&art);
        assert_eq!((m.body_y0, m.body_y1), (4, 15));
        let cell = RECT { left: 100, top: 40, right: 160, bottom: 100 };
        let (rw, rh) = (48, 8); // full ink 24x16 scaled uniformly by 0.5
        let dst = optical_rect(cell, &m, rw, rh);
        // Body center (row band 4..15 -> 10.0) sits above full ink center (8.0),
        // so the whole mask shifts UP by 1px to bring the body center onto y=70.
        let old = center_rect(cell, rw, rh);
        assert_eq!(dst.top, old.top - 1);
        let body_center = dst.top as f32 + 10.0 * rh as f32 / m.h as f32;
        assert!((body_center - 70.0).abs() <= 1.0);
        assert_eq!(dst.right - dst.left, rw); // horizontal centering and size unchanged
    }

    #[test]
    fn nested_and_symmetric_parts_belong_to_the_body() {
        // Centered cap above a symmetric lower outline: same horizontal center -> full band.
        let art = [
            ".....###.....",
            ".....###.....",
            ".............",
            "#############",
            "#...........#",
            "#############",
        ];
        let m = synthetic(&art);
        assert_eq!((m.body_y0, m.body_y1), (0, 5));
        let cell = RECT { left: 0, top: 10, right: 40, bottom: 50 };
        let a = optical_rect(cell, &m, 26, 12);
        let b = center_rect(cell, 26, 12);
        assert_eq!((a.left, a.top, a.right, a.bottom), (b.left, b.top, b.right, b.bottom));

        // A laterally offset component with the same vertical center is symmetric, not an axis shifter.
        let art2 = [
            "############.##",
            "#..........#.##",
            "############.##",
        ];
        let m2 = synthetic(&art2);
        assert_eq!((m2.body_y0, m2.body_y1), (0, 2));
    }
}
