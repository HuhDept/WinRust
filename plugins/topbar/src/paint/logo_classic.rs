//! Classic and theme-specific Start button renderers: Win7Orb (inscribed Aero orb),
//! WinXpPill (100% in-band Luna/Zune pill), Win98Flag, Mac (clean-room Oxid), Terminal (`>_`), and Minimal.

use super::*;
use windows_sys::Win32::Graphics::GdiPlus::{GdipFillPolygonI, Point};

/// Four classic Windows flag colours (red-orange, green, blue, yellow).
const FLAG_COLORS: [u32; 4] = [rgb(0xF2, 0x50, 0x22), rgb(0x7F, 0xBA, 0x00), rgb(0x00, 0xA4, 0xEF), rgb(0xFF, 0xB9, 0x00)];

/// Localized "Start" label for `StartLogoKind::WinXpPill`.
pub(crate) fn xp_start_label() -> &'static str {
    t!("Пуск", "Start", ar: "ابدأ", ja: "スタート", pt: "Iniciar", zh: "开始", cs: "Start", es: "Inicio", de: "Start", fr: "Démarrer", tr: "Başlat", tw: "開始", ko: "시작", uk: "Пуск", pl: "Start")
}

/// Logical width (DIP) reserved for `StartLogoKind::WinXpPill`.
/// Elastic `96..=140 DIP` when showing text, compact `40 DIP` when icon-only.
pub(crate) fn xp_pill_width_dip(show_text: bool, label_w_dip: i32) -> i32 {
    if show_text {
        (label_w_dip.max(0) + 44).clamp(96, 140)
    } else {
        40
    }
}

/// Computes the inscribed circular diameter (px) for `StartLogoKind::Win7Orb`.
/// Targets `38..=40 DIP` scaled while strictly never exceeding the bar height or slot bounds.
pub(crate) fn win7_orb_diameter(slot_w: i32, slot_h: i32, bar_h: i32, scale: f32) -> i32 {
    let scale = scale.max(0.5);
    let target = (39.0 * scale).round() as i32;
    let bound = slot_w.min(slot_h).min(bar_h).max(1);
    target.min(bound)
}

/// Draws a 4-color wavy/perspective Windows flag centered at `(cx, cy)` with overall size `side`.
unsafe fn draw_four_color_flag(dc: HDC, cx: f32, cy: f32, side: f32, wavy: bool) {
    let mut g: *mut GpGraphics = null_mut();
    if GdipCreateFromHDC(dc, &mut g) != 0 || g.is_null() {
        let q = (side * 0.42).round() as i32;
        let gap = (side * 0.08).round().max(1.0) as i32;
        let step = q + gap;
        let (x0, y0) = (cx.round() as i32 - step + gap / 2, cy.round() as i32 - step + gap / 2);
        for (idx, (dx, dy)) in [(0, 0), (1, 0), (0, 1), (1, 1)].into_iter().enumerate() {
            fill(dc, RECT { left: x0 + dx * step, top: y0 + dy * step, right: x0 + dx * step + q, bottom: y0 + dy * step + q }, FLAG_COLORS[idx], 0);
        }
        return;
    }
    GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
    GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
    let gap = (side * 0.09).max(1.0);
    let half = gap / 2.0;
    let (x0, x1) = (cx - side / 2.0, cx + side / 2.0);
    let xm = (x0 + x1) / 2.0;
    let wave = if wavy { side * 0.10 } else { 0.0 };
    let q = |x: f32, y: f32| Point { X: x.round() as i32, Y: y.round() as i32 };
    let panes: [([Point; 4], u32); 4] = [
        ([q(x0, cy - side * 0.44 - wave), q(xm - half, cy - side * 0.48 + wave), q(xm - half, cy - half + wave), q(x0, cy - half - wave)], FLAG_COLORS[0]),
        ([q(xm + half, cy - side * 0.48 + wave), q(x1, cy - side * 0.44 - wave), q(x1, cy - half - wave), q(xm + half, cy - half + wave)], FLAG_COLORS[1]),
        ([q(x0, cy + half - wave), q(xm - half, cy + half + wave), q(xm - half, cy + side * 0.48 + wave), q(x0, cy + side * 0.44 - wave)], FLAG_COLORS[2]),
        ([q(xm + half, cy + half + wave), q(x1, cy + half - wave), q(x1, cy + side * 0.44 - wave), q(xm + half, cy + side * 0.48 + wave)], FLAG_COLORS[3]),
    ];
    for (pts, col) in panes {
        let mut br: *mut GpSolidFill = null_mut();
        let argb = 0xFF00_0000 | (col & 255) << 16 | (col & 0xFF00) | (col >> 16 & 255);
        GdipCreateSolidFill(argb, &mut br);
        if !br.is_null() {
            GdipFillPolygonI(g, br as *mut GpBrush, pts.as_ptr(), 4, FillModeAlternate);
            GdipDeleteBrush(br as *mut GpBrush);
        }
    }
    GdipDeleteGraphics(g);
}

/// Inscribed Aero Start orb (`38..=40 DIP`, never exceeding the bar HWND height) with upper
/// specular glass highlight, cyan hover/press glow, and centered 4-color Windows flag.
pub(crate) unsafe fn win7_orb_logo(dc: HDC, r: RECT, hover: f32, press: f32) {
    let slot_w = (r.right - r.left).max(1);
    let slot_h = (r.bottom - r.top).max(1);
    let d = win7_orb_diameter(slot_w, slot_h, bar_h(), display_scale()) as f32;
    let cx = (r.left + r.right) as f32 / 2.0;
    let cy = (r.top + r.bottom) as f32 / 2.0;
    let (x, y) = (cx - d / 2.0, cy - d / 2.0);
    // Outer cyan glow on hover/press (stays strictly inscribed inside `d`).
    let glow_a = (0.38 * hover + 0.25 * press).clamp(0.0, 0.55);
    if glow_a > 0.01 {
        crate::mac::fill_round(dc, x, y, d, d, d / 2.0, rgb(92, 214, 255), glow_a);
    }
    let inset = if glow_a > 0.01 { (d * 0.04).max(1.0) } else { 0.0 };
    let od = (d - 2.0 * inset).max(4.0);
    let (ox, oy) = (cx - od / 2.0, cy - od / 2.0);
    let base = mix(rgb(18, 78, 148), pal().accent, 0.35 + 0.35 * hover);
    let body = mix(base, 0, 0.25 * press);
    crate::mac::fill_round(dc, ox, oy, od, od, od / 2.0, body, 0.94);
    // Lower turquoise Aero depth glow.
    crate::mac::fill_round(dc, ox + od * 0.14, oy + od * 0.56, od * 0.72, od * 0.36, od * 0.18, rgb(70, 205, 255), 0.26 + 0.18 * hover);
    // Upper specular glass reflection.
    crate::mac::fill_round(dc, ox + od * 0.14, oy + od * 0.05, od * 0.72, od * 0.42, od * 0.21, rgb(255, 255, 255), 0.34 + 0.16 * hover);
    let flag_side = (od * 0.50 * (1.0 + 0.06 * hover) * (1.0 - 0.08 * press)).max(8.0);
    draw_four_color_flag(dc, cx, cy, flag_side, true);
}

/// 100% in-band Windows XP Start pill: Luna green / Zune orange vertical gradient from
/// `extended_palette.taskbar_start_btn_bg`, flat left edge when docked flush on `FullWidth`,
/// rounded right cap, 4-color wavy flag, and optional localized "Start" label.
pub(crate) unsafe fn winxp_pill_logo(dc: HDC, r: RECT, hover: f32, press: f32) {
    let theme = i18n::style::resolved_bar();
    let base_raw = theme.extended_palette.taskbar_start_btn_bg.to_colorref().raw();
    let base = mix(mix(base_raw, rgb(255, 255, 255), 0.16 * hover), 0, 0.24 * press);
    let top_col = mix(base, rgb(255, 255, 255), 0.38);
    let bot_col = mix(base, 0, 0.28);
    let w = (r.right - r.left).max(1);
    let h = (r.bottom - r.top).max(1);
    let flush_left = !dock() && i18n::style::start_left() && r.left <= sc(2);
    let rad = (h / 2).min(sc(14)).max(sc(4));
    // Paint vertical Luna pill gradient clipped to right-rounded (or symmetric) capsule.
    for row in 0..h {
        let t = row as f32 / (h - 1).max(1) as f32;
        let c = if t < 0.18 {
            mix(top_col, base, t / 0.18)
        } else if t < 0.78 {
            base
        } else {
            mix(base, bot_col, (t - 0.78) / 0.22)
        };
        let dy = ((row as f32 + 0.5) - h as f32 / 2.0).abs();
        let rr_f = rad as f32;
        let inset_r = if dy > (h as f32 / 2.0 - rr_f) {
            let k = dy - (h as f32 / 2.0 - rr_f);
            (rr_f - (rr_f * rr_f - k * k).max(0.0).sqrt()).round() as i32
        } else {
            0
        };
        let inset_l = if flush_left { 0 } else { inset_r };
        let left = r.left + inset_l;
        let right = (r.right - inset_r).max(left + 1);
        fill(dc, RECT { left, top: r.top + row, right, bottom: r.top + row + 1 }, c, 0);
    }
    let show_text = theme.start_pill_show_text && w >= sc(72);
    let flag_side = (h as f32 * 0.52).clamp(12.0, sc(20) as f32);
    let cy = (r.top + r.bottom) as f32 / 2.0;
    if show_text {
        let flag_cx = r.left as f32 + sc(10) as f32 + flag_side / 2.0;
        draw_four_color_flag(dc, flag_cx, cy, flag_side, true);
        let [_, _, _, f_bold] = bar_fonts();
        let prev = SelectObject(dc, f_bold);
        let tx = (flag_cx + flag_side / 2.0) as i32 + sc(6);
        let tr = RECT { left: tx, top: r.top, right: r.right - sc(8), bottom: r.bottom };
        let shadow_r = RECT { left: tr.left + 1, top: tr.top + 1, right: tr.right + 1, bottom: tr.bottom + 1 };
        text(dc, xp_start_label(), shadow_r, mix(bot_col, 0, 0.55), DT_LEFT);
        text(dc, xp_start_label(), tr, rgb(255, 255, 255), DT_LEFT);
        SelectObject(dc, prev);
    } else {
        draw_four_color_flag(dc, (r.left + r.right) as f32 / 2.0, cy, flag_side, true);
    }
}

/// Classic Windows 98 4-color segmented flag with subtle 3D bevel frame.
pub(crate) unsafe fn win98_flag_logo(dc: HDC, r: RECT, hover: f32, press: f32) {
    let slot = (r.right - r.left).min(r.bottom - r.top).max(1);
    let hi = if press > 0.3 { mix(pal().bg, 0, 0.35) } else { rgb(255, 255, 255) };
    let lo = if press > 0.3 { rgb(255, 255, 255) } else { mix(pal().bg, 0, 0.42) };
    fill(dc, RECT { left: r.left, top: r.top, right: r.right, bottom: r.top + 1 }, hi, 0);
    fill(dc, RECT { left: r.left, top: r.top, right: r.left + 1, bottom: r.bottom }, hi, 0);
    fill(dc, RECT { left: r.left, top: r.bottom - 1, right: r.right, bottom: r.bottom }, lo, 0);
    fill(dc, RECT { left: r.right - 1, top: r.top, right: r.right, bottom: r.bottom }, lo, 0);
    let side = (slot as f32 * (0.50 + 0.04 * hover) * (1.0 - 0.08 * press)).max(10.0);
    draw_four_color_flag(dc, (r.left + r.right) as f32 / 2.0, (r.top + r.bottom) as f32 / 2.0, side, false);
}

/// Clean-room minimalist geometric Oxid/macOS Start emblem (concentric rounded aperture).
pub(crate) unsafe fn mac_logo(dc: HDC, r: RECT, hover: f32, press: f32) {
    let slot = (r.right - r.left).min(r.bottom - r.top).max(1) as f32;
    let d = (slot * 0.54 * (1.0 + 0.08 * hover) * (1.0 - 0.12 * press)).max(10.0);
    let (cx, cy) = ((r.left + r.right) as f32 / 2.0, (r.top + r.bottom) as f32 / 2.0);
    let col = mix(icon_ink(), pal().accent, (0.55 * hover).min(1.0));
    crate::mac::fill_round(dc, cx - d / 2.0, cy - d / 2.0, d, d, d * 0.34, col, 0.92);
    let inner = d * 0.44;
    crate::mac::fill_round(dc, cx - inner / 2.0, cy - inner / 2.0, inner, inner, inner * 0.5, pal().bg, 0.95);
    let dot = d * 0.18;
    crate::mac::fill_round(dc, cx - dot / 2.0, cy - dot / 2.0, dot, dot, dot * 0.5, col, 0.95);
}

/// Crisp `>_` terminal Start glyph drawn with anti-aliased GDI+ strokes.
pub(crate) unsafe fn terminal_logo(dc: HDC, r: RECT, hover: f32, press: f32) {
    let slot = (r.right - r.left).min(r.bottom - r.top).max(1) as f32;
    let side = (slot * 0.52 * (1.0 + 0.08 * hover) * (1.0 - 0.12 * press)).max(10.0);
    let (cx, cy) = ((r.left + r.right) as f32 / 2.0, (r.top + r.bottom) as f32 / 2.0);
    let col = mix(icon_ink(), pal().accent, (0.65 * hover).min(1.0));
    let mut g: *mut GpGraphics = null_mut();
    if GdipCreateFromHDC(dc, &mut g) != 0 || g.is_null() {
        return;
    }
    GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
    let argb = 0xFF00_0000 | (col & 255) << 16 | (col & 0xFF00) | (col >> 16 & 255);
    let stroke = (side * 0.14).clamp(1.6, 3.0);
    let mut pen: *mut GpPen = null_mut();
    GdipCreatePen1(argb, stroke, UnitPixel, &mut pen);
    if !pen.is_null() {
        GdipSetPenStartCap(pen, LineCapRound);
        GdipSetPenEndCap(pen, LineCapRound);
        let x0 = cx - side * 0.42;
        let xm = cx - side * 0.04;
        let y_top = cy - side * 0.30;
        let y_bot = cy + side * 0.30;
        GdipDrawLine(g, pen, x0, y_top, xm, cy);
        GdipDrawLine(g, pen, xm, cy, x0, y_bot);
        GdipDrawLine(g, pen, cx + side * 0.06, y_bot, cx + side * 0.46, y_bot);
        GdipDeletePen(pen);
    }
    GdipDeleteGraphics(g);
}

/// Clean minimalist geometric Start glyph (crisp ring with center dot).
pub(crate) unsafe fn minimal_logo(dc: HDC, r: RECT, hover: f32, press: f32) {
    let slot = (r.right - r.left).min(r.bottom - r.top).max(1) as f32;
    let d = (slot * 0.46 * (1.0 + 0.08 * hover) * (1.0 - 0.12 * press)).max(8.0);
    let (cx, cy) = ((r.left + r.right) as f32 / 2.0, (r.top + r.bottom) as f32 / 2.0);
    let col = mix(icon_ink(), pal().accent, (0.60 * hover).min(1.0));
    let mut g: *mut GpGraphics = null_mut();
    if GdipCreateFromHDC(dc, &mut g) != 0 || g.is_null() {
        return;
    }
    GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
    let argb = 0xFF00_0000 | (col & 255) << 16 | (col & 0xFF00) | (col >> 16 & 255);
    let stroke = (d * 0.14).clamp(1.5, 2.6);
    let mut pen: *mut GpPen = null_mut();
    GdipCreatePen1(argb, stroke, UnitPixel, &mut pen);
    if !pen.is_null() {
        GdipDrawArc(g, pen, cx - d / 2.0, cy - d / 2.0, d, d, 0.0, 360.0);
        GdipDeletePen(pen);
    }
    let dot = (d * 0.28).max(3.0);
    let mut br: *mut GpSolidFill = null_mut();
    GdipCreateSolidFill(argb, &mut br);
    if !br.is_null() {
        GdipFillEllipse(g, br as *mut GpBrush, cx - dot / 2.0, cy - dot / 2.0, dot, dot);
        GdipDeleteBrush(br as *mut GpBrush);
    }
    GdipDeleteGraphics(g);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn xp_pill_width_is_elastic_with_text_and_compact_without() {
        assert_eq!(xp_pill_width_dip(false, 48), 40);
        assert_eq!(xp_pill_width_dip(true, 10), 96);
        assert_eq!(xp_pill_width_dip(true, 60), 104);
        assert_eq!(xp_pill_width_dip(true, 200), 140);
    }

    #[test]
    fn win7_orb_diameter_stays_strictly_inscribed_in_bar() {
        // Normal 48 px bar at 100%: targets 39 DIP, inscribed within slot & bar
        assert_eq!(win7_orb_diameter(44, 40, 48, 1.0), 39);
        // 40 DIP Win7 bar: never exceeds 40 px
        assert_eq!(win7_orb_diameter(44, 38, 40, 1.0), 38);
        // Compact 30 DIP bar: strictly <= 30 px (never inflates HWND)
        assert_eq!(win7_orb_diameter(36, 30, 30, 1.0), 30);
        // 150% DPI on 60 px bar: targets 59 px, inscribed <= 60 px
        let d150 = win7_orb_diameter(66, 60, 60, 1.5);
        assert!((57..=60).contains(&d150), "d150={d150}");
    }
}
