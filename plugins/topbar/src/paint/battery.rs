//! Battery drawing primitives: semantic color selection, hollow casing outline, fill bar, and inside charging bolt.

use super::*;

pub(crate) static CHARGING: AtomicBool = AtomicBool::new(false); // BatteryFlag 8; plugged in alone is not charging
/// On while Windows' battery saver (or the "best power efficiency" power mode) is in force; read once a second with the
/// rest of the battery state (quick::energy_saver).
pub(crate) static SAVER: AtomicBool = AtomicBool::new(false);

/// The colour of the PC's battery: green while plugged in, red at 15 % or less, yellow with the power saver on, `normal`
/// otherwise. Charging and the low warning outrank the saver, as they do on Windows.
pub(crate) fn battery_color(pct: i32, ac: bool, saver: bool, normal: u32) -> u32 {
    if ac { GOOD } else if pct <= 15 { BAD } else if saver { WARN } else { normal }
}

/// Whether the battery's bars move now: only while it charges, and unless the animation is off (NoChargeAnim).
pub(crate) fn battery_moves(pct: i32, ac: bool) -> bool {
    charge_moves(pct, ac, CHARGING.load(Relaxed), opt(Opt::NoChargeAnim) != 0)
}

pub(super) fn charge_moves(pct: i32, ac: bool, charging: bool, still: bool) -> bool {
    ac && charging && !still && (0..100).contains(&pct)
}

/// Inner fill width in pixels; keeps non-zero low percentages (like 1%) visible while 0% stays empty.
pub(super) fn battery_fill_width(inner_w: i32, pct: i32) -> i32 {
    let pct = pct.clamp(0, 100);
    if inner_w <= 0 || pct <= 0 {
        return 0;
    }
    ((inner_w * pct + 50) / 100).max(1).min(inner_w)
}

/// Bolt bounds fitted inside the battery casing `b` with at least `inset` px margin.
pub(crate) fn inner_bolt_rect(b: RECT, inset: i32) -> RECT {
    let bh = (b.bottom - b.top).max(0);
    let bw = (b.right - b.left).max(0);
    let pad = inset.max(1).min((bh - 1).max(0) / 2).min((bw - 1).max(0) / 2);
    RECT { left: b.left + pad, top: b.top + pad, right: b.right - pad, bottom: b.bottom - pad }
}

/// Hollow rounded battery casing outline drawn with GDI+ so hover and glass backgrounds stay transparent.
unsafe fn battery_outline(dc: HDC, b: RECT, col: u32, stroke: i32, rad: i32) {
    let (w, h) = ((b.right - b.left) as f32, (b.bottom - b.top) as f32);
    if w <= 0.0 || h <= 0.0 {
        return;
    }
    let rad = if style().square() { 0 } else { rad };
    let mut g: *mut GpGraphics = null_mut();
    if GdipCreateFromHDC(dc, &mut g) != 0 || g.is_null() {
        fill(dc, b, col, rad);
        let d = stroke.max(1);
        fill(dc, RECT { left: b.left + d, top: b.top + d, right: b.right - d, bottom: b.bottom - d }, pal().bg, (rad - d).max(0));
        return;
    }
    GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
    GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
    let sw = stroke.max(1) as f32;
    let half = sw * 0.5;
    let path = icons::rounded_rect_path(b.left as f32 + half, b.top as f32 + half, (w - sw).max(1.0), (h - sw).max(1.0), rad);
    if !path.is_null() {
        let mut pen: *mut GpPen = null_mut();
        if GdipCreatePen1(icons::colorref_to_argb(col), sw, UnitPixel, &mut pen) == 0 && !pen.is_null() {
            windows_sys::Win32::Graphics::GdiPlus::GdipDrawPath(g, pen, path);
            GdipDeletePen(pen);
        }
        GdipDeletePath(path);
    }
    GdipDeleteGraphics(g);
}

/// Monochrome-outlined battery icon with a semantic inner fill and an inside charging bolt.
pub(crate) unsafe fn battery_icon(dc: HDC, cx: i32, cy: i32, side: i32, pct: i32, ac: bool, outline: u32, fill_col: u32) {
    let d = sc(1).max(1);
    let nub_w = (d * 2).min(sc(2).max(2));
    let nub_gap = d;
    let total_w = (side + sc(2)).max(sc(14));
    let bw = (total_w - nub_gap - nub_w).max(sc(10));
    let bh = (side * 11 / 16).max(sc(10));
    let left = cx - total_w / 2;
    let right = left + bw;
    let top = cy - bh / 2;
    let b = RECT { left, top, right, bottom: top + bh };
    battery_outline(dc, b, outline, d, sc(4));
    let nub_h = (bh / 3).max(d * 2);
    fill(dc, RECT { left: right + nub_gap, top: cy - nub_h / 2, right: right + nub_gap + nub_w, bottom: cy - nub_h / 2 + nub_h }, outline, d);
    battery_level(dc, b, pct, ac, fill_col);
}

unsafe fn battery_level(dc: HDC, b: RECT, pct: i32, ac: bool, col: u32) {
    let pad = sc(2).max(2);
    let (left, top, bottom, w) = (b.left + pad, b.top + pad, b.bottom - pad, (b.right - b.left - pad * 2).max(0));
    let width = battery_fill_width(w, pct);
    if width > 0 && bottom > top {
        fill(dc, RECT { left, top, right: left + width, bottom }, col, sc(1));
    }
    if ac {
        bolt(dc, inner_bolt_rect(b, sc(2).max(2)));
    }
}

/// A solid charging bolt filling the height of `r`, centred; its border in the bar colour keeps it readable on the fill.
pub(crate) unsafe fn bolt(dc: HDC, r: RECT) {
    use windows_sys::Win32::Graphics::Gdi as g;
    let (h, cx) = (r.bottom - r.top, (r.left + r.right) / 2);
    let w = h * 2 / 3;
    if h <= 0 || w <= 0 {
        return;
    }
    // corners in tenths of the bolt's box
    let pts = [(6, 0), (0, 6), (4, 6), (3, 10), (10, 4), (6, 4), (8, 0)].map(|(x, y)| POINT { x: cx - w / 2 + w * x / 10, y: r.top + h * y / 10 });
    let (pen, brush) = (g::CreatePen(g::PS_SOLID, sc(1).max(1), pal().bg), g::CreateSolidBrush(pal().text));
    let (op, ob) = (g::SelectObject(dc as _, pen), g::SelectObject(dc as _, brush));
    g::Polygon(dc as _, pts.as_ptr() as _, pts.len() as i32);
    g::SelectObject(dc as _, op);
    g::SelectObject(dc as _, ob);
    g::DeleteObject(pen);
    g::DeleteObject(brush);
}
