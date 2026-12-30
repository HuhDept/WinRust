//! Classic and theme-specific Start button renderers: Win7Orb (inscribed Aero orb),
//! WinXpPill (100% in-band Luna/Zune pill), Win98Flag, Mac (clean-room Oxid), Terminal (`>_`), and Minimal.

use super::*;
use windows_sys::Win32::Graphics::GdiPlus::{
    GdipAddPathBezier, GdipAddPathEllipse, GdipCreatePathGradientFromPath, GdipDrawEllipse,
    GdipSetPathGradientCenterColor, GdipSetPathGradientCenterPoint,
    GdipSetPathGradientSurroundColorsWithCount, GpPathGradient, PointF,
};

fn argb(c: u32, a: u8) -> u32 { ((a as u32) << 24) | ((c & 255) << 16) | (c & 0xFF00) | ((c >> 16) & 255) }

unsafe fn xp_start_font(h: i32) -> HFONT {
    thread_local! { static XP_FONT: Cell<(u64, HFONT)> = const { Cell::new((0, null_mut())) }; }
    let px = ((h as f32 * 0.46).round() as i32).clamp(sc(12), sc(18));
    let face = ui_face();
    let key = key_of((px, face));
    let (old_k, old_f) = XP_FONT.get();
    if old_k == key && !old_f.is_null() { return old_f; }
    let font = CreateFontW(-px, 0, 0, 0, 700, 1, 0, 0, 1, 0, 0, 5, 0, wide(face).as_ptr());
    if font.is_null() { return bar_fonts()[3]; }
    if !old_f.is_null() { DeleteObject(old_f); }
    XP_FONT.set((key, font));
    font
}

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
/// Targets `38..=40 DIP` scaled against `bar_h` (never shrunk by `slot_h`).
pub(crate) fn win7_orb_diameter(slot_w: i32, _slot_h: i32, bar_h: i32, scale: f32) -> i32 {
    let scale = scale.max(0.5);
    let target = (39.0 * scale).round() as i32;
    let bound = slot_w.min(bar_h).max(1);
    target.min(bound)
}

/// Draws a 4-color wavy/curved Windows flag centered at `(cx, cy)` with overall size `side`
/// using smooth `f32` cubic Bezier curves (`GpPath` + `GdipAddPathBezier`).
unsafe fn draw_four_color_flag(dc: HDC, cx: f32, cy: f32, side: f32, wavy: bool) {
    let mut g: *mut GpGraphics = null_mut();
    if GdipCreateFromHDC(dc, &mut g) != 0 || g.is_null() {
        let q = (side * 0.42).round() as i32;
        let gap = (side * 0.08).round().max(1.0) as i32;
        let step = q + gap;
        let (x0, y0) = (cx.round() as i32 - step + gap / 2, cy.round() as i32 - step + gap / 2);
        for (idx, (dx, dy)) in [(0, 0), (1, 0), (0, 1), (1, 1)].into_iter().enumerate() {
            fill_flat(dc, RECT { left: x0 + dx * step, top: y0 + dy * step, right: x0 + dx * step + q, bottom: y0 + dy * step + q }, FLAG_COLORS[idx], 0);
        }
        return;
    }
    GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
    GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
    let gap = (side * 0.085).max(1.0);
    let half = gap / 2.0;
    let (x0, x1) = (cx - side / 2.0, cx + side / 2.0);
    let xm = (x0 + x1) / 2.0;
    let amp = if wavy { side * 0.14 } else { 0.0 };
    let wave_y = |x: f32| {
        let u = ((x - x0) / side.max(1.0)).clamp(0.0, 1.0);
        -(u * std::f32::consts::TAU).sin() * amp
    };
    let draw_pane = |xa: f32, xb: f32, top_pane: bool, col: u32| {
        let (tilt_a, tilt_b) = if wavy { (-side * 0.05, side * 0.05) } else { (0.0, 0.0) };
        let (ya0, yb0) = if top_pane { (cy - side * 0.44, cy - half) } else { (cy + half, cy + side * 0.44) };
        let (xc1, xc2) = (xa + (xb - xa) / 3.0, xa + (xb - xa) * 2.0 / 3.0);
        let mut path: *mut GpPath = null_mut();
        GdipCreatePath(FillModeAlternate, &mut path);
        if path.is_null() { return; }
        GdipAddPathBezier(path, xa + tilt_a, ya0 + wave_y(xa), xc1 + tilt_a, ya0 + wave_y(xc1), xc2 + tilt_a, ya0 + wave_y(xc2), xb + tilt_a, ya0 + wave_y(xb));
        GdipAddPathBezier(path, xb + tilt_b, yb0 + wave_y(xb), xc2 + tilt_b, yb0 + wave_y(xc2), xc1 + tilt_b, yb0 + wave_y(xc1), xa + tilt_b, yb0 + wave_y(xa));
        GdipClosePathFigure(path);
        let mut br: *mut GpSolidFill = null_mut();
        GdipCreateSolidFill(argb(col, 0xFF), &mut br);
        if !br.is_null() { GdipFillPath(g, br as *mut GpBrush, path); GdipDeleteBrush(br as *mut GpBrush); }
        GdipDeletePath(path);
    };
    draw_pane(x0, xm - half, true, FLAG_COLORS[0]);
    draw_pane(xm + half, x1, true, FLAG_COLORS[1]);
    draw_pane(x0, xm - half, false, FLAG_COLORS[2]);
    draw_pane(xm + half, x1, false, FLAG_COLORS[3]);
    GdipDeleteGraphics(g);
}

unsafe fn fill_radial_ellipse(g: *mut GpGraphics, x: f32, y: f32, w: f32, h: f32, center_pt: PointF, center_col: u32, surround_col: u32) {
    let mut path: *mut GpPath = null_mut();
    GdipCreatePath(FillModeAlternate, &mut path);
    if path.is_null() { return; }
    GdipAddPathEllipse(path, x, y, w, h);
    let mut grad: *mut GpPathGradient = null_mut();
    GdipCreatePathGradientFromPath(path, &mut grad);
    if !grad.is_null() {
        GdipSetPathGradientCenterPoint(grad, &center_pt);
        GdipSetPathGradientCenterColor(grad, center_col);
        let mut count = 1i32;
        GdipSetPathGradientSurroundColorsWithCount(grad, &surround_col, &mut count);
        GdipFillPath(g, grad as *mut GpBrush, path);
        GdipDeleteBrush(grad as *mut GpBrush);
    }
    GdipDeletePath(path);
}

/// Inscribed Aero Start orb (`38..=40 DIP`, never exceeding `bar_h`) with thin metallic border,
/// `GdipCreatePathGradient` deep navy dome + lower radial cyan glow, curved upper specular dome,
/// and centered waving 4-color Bezier flag.
pub(crate) unsafe fn win7_orb_logo(dc: HDC, r: RECT, hover: f32, press: f32) {
    let slot_w = (r.right - r.left).max(1);
    let slot_h = (r.bottom - r.top).max(1);
    let d = win7_orb_diameter(slot_w, slot_h, bar_h(), display_scale()) as f32;
    let (cx, cy) = ((r.left + r.right) as f32 / 2.0, (r.top + r.bottom) as f32 / 2.0);
    let mut g: *mut GpGraphics = null_mut();
    if GdipCreateFromHDC(dc, &mut g) == 0 && !g.is_null() {
        GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
        GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
        let glow_a = ((0.45 * hover + 0.28 * press).clamp(0.0, 0.65) * 255.0) as u8;
        if glow_a > 2 {
            fill_radial_ellipse(g, cx - d / 2.0, cy - d / 2.0, d, d, PointF { X: cx, Y: cy }, argb(rgb(92, 224, 255), glow_a), 0x005C_E0FF);
        }
        let od = (d - 2.0).max(4.0);
        let (ox, oy) = (cx - od / 2.0, cy - od / 2.0);
        let center_c = mix(mix(rgb(18, 86, 152), i18n::style::bar_pal().accent, 0.28 + 0.34 * hover), 0, 0.22 * press);
        let edge_c = mix(rgb(6, 26, 54), 0, 0.25 * press);
        fill_radial_ellipse(g, ox, oy, od, od, PointF { X: cx, Y: cy + od * 0.14 }, argb(center_c, 0xF8), argb(edge_c, 0xFA));
        // Lower radial cyan depth pool.
        let cyan_a = ((0.62 + 0.24 * hover) * 255.0).min(240.0) as u8;
        fill_radial_ellipse(g, ox + od * 0.08, oy + od * 0.38, od * 0.84, od * 0.56, PointF { X: cx, Y: oy + od * 0.78 }, argb(rgb(112, 234, 255), cyan_a), 0x0000_94D6);
        // Curved upper specular glass dome.
        let (sx, sy, sw, sh) = (ox + od * 0.10, oy + od * 0.04, od * 0.80, od * 0.44);
        let mut spec: *mut GpPath = null_mut();
        GdipCreatePath(FillModeAlternate, &mut spec);
        if !spec.is_null() {
            GdipAddPathArc(spec, sx, sy, sw, sh * 1.4, 185.0, 170.0);
            GdipAddPathBezier(spec, sx + sw, sy + sh * 0.72, cx + sw * 0.22, sy + sh * 0.96, cx - sw * 0.22, sy + sh * 0.96, sx, sy + sh * 0.72);
            GdipClosePathFigure(spec);
            let mut sbr: *mut GpSolidFill = null_mut();
            GdipCreateSolidFill(argb(rgb(255, 255, 255), ((0.44 + 0.16 * hover) * 255.0).min(220.0) as u8), &mut sbr);
            if !sbr.is_null() { GdipFillPath(g, sbr as *mut GpBrush, spec); GdipDeleteBrush(sbr as *mut GpBrush); }
            GdipDeletePath(spec);
        }
        // Thin metallic outer border + dark inner glass rim.
        let mut pen: *mut GpPen = null_mut();
        GdipCreatePen1(argb(rgb(164, 194, 222), 0xE8), 1.25, UnitPixel, &mut pen);
        if !pen.is_null() { GdipDrawEllipse(g, pen, ox, oy, od, od); GdipDeletePen(pen); }
        GdipCreatePen1(argb(rgb(10, 36, 68), 0xD8), 1.0, UnitPixel, &mut pen);
        if !pen.is_null() { GdipDrawEllipse(g, pen, ox + 1.0, oy + 1.0, (od - 2.0).max(2.0), (od - 2.0).max(2.0)); GdipDeletePen(pen); }
        GdipDeleteGraphics(g);
    }
    let flag_side = ((d - 4.0).max(4.0) * 0.52 * (1.0 + 0.06 * hover) * (1.0 - 0.08 * press)).max(8.0);
    draw_four_color_flag(dc, cx, cy, flag_side, true);
}

/// 100% in-band Windows XP Start pill: Luna green (`#5EDB5E` / `#31A431` / `#008D00`) or Zune orange
/// (`#E06A00`) vertical gradient with 1 px dark outer border, luminous inner top bevel, inner bottom
/// shadow, 4-color Bezier flag, and bold-italic localized "Start" label.
pub(crate) unsafe fn winxp_pill_logo(dc: HDC, r: RECT, hover: f32, press: f32) {
    let theme = i18n::style::resolved_bar();
    let base_raw = theme.extended_palette.taskbar_start_btn_bg.to_colorref().raw();
    let is_green = base_raw == rgb(0x31, 0xA4, 0x31);
    let (top_raw, mid_raw, bot_raw) = if is_green {
        (rgb(0x5E, 0xDB, 0x5E), rgb(0x31, 0xA4, 0x31), rgb(0x00, 0x8D, 0x00))
    } else {
        (mix(base_raw, rgb(255, 255, 255), 0.38), base_raw, mix(base_raw, 0, 0.30))
    };
    let top_col = mix(mix(top_raw, rgb(255, 255, 255), 0.18 * hover), 0, 0.22 * press);
    let base = mix(mix(mid_raw, rgb(255, 255, 255), 0.14 * hover), 0, 0.24 * press);
    let bot_col = mix(mix(bot_raw, rgb(255, 255, 255), 0.10 * hover), 0, 0.28 * press);
    let border_top = if is_green { rgb(0x18, 0x5A, 0x18) } else { mix(bot_col, 0, 0.55) };
    let border_bot = if is_green { rgb(0x0F, 0x4A, 0x0F) } else { mix(bot_col, 0, 0.55) };
    let inner_hi = if is_green { rgb(0x8E, 0xE8, 0x8E) } else { mix(top_col, rgb(255, 255, 255), 0.45) };
    let inner_lo = if is_green { rgb(0x0D, 0x63, 0x0D) } else { mix(bot_col, 0, 0.38) };
    let (w, h) = ((r.right - r.left).max(1), (r.bottom - r.top).max(1));
    let flush_left = !dock() && i18n::style::start_left() && r.left <= sc(2);
    let rad = (h / 2).min(sc(14)).max(sc(4));
    for row in 0..h {
        let t = row as f32 / (h - 1).max(1) as f32;
        let c = if row == 0 { border_top } else if row == h - 1 { border_bot }
            else if row == 1 { inner_hi } else if row == h - 2 { inner_lo }
            else if t < 0.22 { mix(top_col, base, (t - 0.04).max(0.0) / 0.18) }
            else if t < 0.78 { base } else { mix(base, bot_col, (t - 0.78) / 0.22) };
        let dy = ((row as f32 + 0.5) - h as f32 / 2.0).abs();
        let rr_f = rad as f32;
        let inset_r = if dy > (h as f32 / 2.0 - rr_f) { let k = dy - (h as f32 / 2.0 - rr_f); (rr_f - (rr_f * rr_f - k * k).max(0.0).sqrt()).round() as i32 } else { 0 };
        let (left, right) = (r.left + if flush_left { 0 } else { inset_r }, (r.right - inset_r).max(r.left + if flush_left { 0 } else { inset_r } + 1));
        fill_flat(dc, RECT { left, top: r.top + row, right, bottom: r.top + row + 1 }, c, 0);
        if row > 0 && row < h - 1 && right - left >= 2 {
            fill_flat(dc, RECT { left: right - 1, top: r.top + row, right, bottom: r.top + row + 1 }, border_top, 0);
            if !flush_left { fill_flat(dc, RECT { left, top: r.top + row, right: left + 1, bottom: r.top + row + 1 }, border_top, 0); }
        }
    }
    let show_text = theme.start_pill_show_text && w >= sc(72);
    let flag_side = (h as f32 * 0.52).clamp(12.0, sc(20) as f32);
    let cy = (r.top + r.bottom) as f32 / 2.0;
    if show_text {
        let flag_cx = r.left as f32 + sc(10) as f32 + flag_side / 2.0;
        draw_four_color_flag(dc, flag_cx, cy, flag_side, true);
        let prev = SelectObject(dc, xp_start_font(h));
        let tx = (flag_cx + flag_side / 2.0).round() as i32 + sc(7);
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
    let bp = i18n::style::bar_pal();
    let slot = (r.right - r.left).min(r.bottom - r.top).max(1);
    let hi = if press > 0.3 { mix(bp.bg, 0, 0.35) } else { rgb(255, 255, 255) };
    let lo = if press > 0.3 { rgb(255, 255, 255) } else { mix(bp.bg, 0, 0.42) };
    fill(dc, RECT { left: r.left, top: r.top, right: r.right, bottom: r.top + 1 }, hi, 0);
    fill(dc, RECT { left: r.left, top: r.top, right: r.left + 1, bottom: r.bottom }, hi, 0);
    fill(dc, RECT { left: r.left, top: r.bottom - 1, right: r.right, bottom: r.bottom }, lo, 0);
    fill(dc, RECT { left: r.right - 1, top: r.top, right: r.right, bottom: r.bottom }, lo, 0);
    let side = (slot as f32 * (0.50 + 0.04 * hover) * (1.0 - 0.08 * press)).max(10.0);
    draw_four_color_flag(dc, (r.left + r.right) as f32 / 2.0, (r.top + r.bottom) as f32 / 2.0, side, false);
}

/// Clean-room minimalist geometric Oxid/macOS Start emblem (concentric rounded aperture).
pub(crate) unsafe fn mac_logo(dc: HDC, r: RECT, hover: f32, press: f32) {
    let bp = i18n::style::bar_pal();
    let slot = (r.right - r.left).min(r.bottom - r.top).max(1) as f32;
    let d = (slot * 0.54 * (1.0 + 0.08 * hover) * (1.0 - 0.12 * press)).max(10.0);
    let (cx, cy) = ((r.left + r.right) as f32 / 2.0, (r.top + r.bottom) as f32 / 2.0);
    let col = mix(i18n::style::bar_icon_ink(), bp.accent, (0.55 * hover).min(1.0));
    crate::mac::fill_round(dc, cx - d / 2.0, cy - d / 2.0, d, d, d * 0.34, col, 0.92);
    let inner = d * 0.44;
    crate::mac::fill_round(dc, cx - inner / 2.0, cy - inner / 2.0, inner, inner, inner * 0.5, bp.bg, 0.95);
    let dot = d * 0.18;
    crate::mac::fill_round(dc, cx - dot / 2.0, cy - dot / 2.0, dot, dot, dot * 0.5, col, 0.95);
}

/// Crisp `>_` terminal Start glyph drawn with anti-aliased GDI+ strokes.
pub(crate) unsafe fn terminal_logo(dc: HDC, r: RECT, hover: f32, press: f32) {
    let slot = (r.right - r.left).min(r.bottom - r.top).max(1) as f32;
    let side = (slot * 0.52 * (1.0 + 0.08 * hover) * (1.0 - 0.12 * press)).max(10.0);
    let (cx, cy) = ((r.left + r.right) as f32 / 2.0, (r.top + r.bottom) as f32 / 2.0);
    let col = mix(i18n::style::bar_icon_ink(), i18n::style::bar_pal().accent, (0.65 * hover).min(1.0));
    let mut g: *mut GpGraphics = null_mut();
    if GdipCreateFromHDC(dc, &mut g) != 0 || g.is_null() { return; }
    GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
    let mut pen: *mut GpPen = null_mut();
    GdipCreatePen1(argb(col, 0xFF), (side * 0.14).clamp(1.6, 3.0), UnitPixel, &mut pen);
    if !pen.is_null() {
        GdipSetPenStartCap(pen, LineCapRound);
        GdipSetPenEndCap(pen, LineCapRound);
        let (x0, xm, yt, yb) = (cx - side * 0.42, cx - side * 0.04, cy - side * 0.30, cy + side * 0.30);
        GdipDrawLine(g, pen, x0, yt, xm, cy);
        GdipDrawLine(g, pen, xm, cy, x0, yb);
        GdipDrawLine(g, pen, cx + side * 0.06, yb, cx + side * 0.46, yb);
        GdipDeletePen(pen);
    }
    GdipDeleteGraphics(g);
}

/// Clean minimalist geometric Start glyph (crisp ring with center dot).
pub(crate) unsafe fn minimal_logo(dc: HDC, r: RECT, hover: f32, press: f32) {
    let slot = (r.right - r.left).min(r.bottom - r.top).max(1) as f32;
    let d = (slot * 0.46 * (1.0 + 0.08 * hover) * (1.0 - 0.12 * press)).max(8.0);
    let (cx, cy) = ((r.left + r.right) as f32 / 2.0, (r.top + r.bottom) as f32 / 2.0);
    let c = argb(mix(i18n::style::bar_icon_ink(), i18n::style::bar_pal().accent, (0.60 * hover).min(1.0)), 0xFF);
    let mut g: *mut GpGraphics = null_mut();
    if GdipCreateFromHDC(dc, &mut g) != 0 || g.is_null() { return; }
    GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
    let mut pen: *mut GpPen = null_mut();
    GdipCreatePen1(c, (d * 0.14).clamp(1.5, 2.6), UnitPixel, &mut pen);
    if !pen.is_null() { GdipDrawArc(g, pen, cx - d / 2.0, cy - d / 2.0, d, d, 0.0, 360.0); GdipDeletePen(pen); }
    let dot = (d * 0.28).max(3.0);
    let mut br: *mut GpSolidFill = null_mut();
    GdipCreateSolidFill(c, &mut br);
    if !br.is_null() { GdipFillEllipse(g, br as *mut GpBrush, cx - dot / 2.0, cy - dot / 2.0, dot, dot); GdipDeleteBrush(br as *mut GpBrush); }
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
        // Normal 48 px bar at 100%: targets 39 DIP, inscribed within slot_w & bar_h
        assert_eq!(win7_orb_diameter(44, 40, 48, 1.0), 39);
        // 40 DIP Win7 bar with 30 px inset slot_h: stays 38..=40 DIP (not shrunk by slot_h)
        assert_eq!(win7_orb_diameter(44, 30, 40, 1.0), 39);
        // Compact 30 DIP bar: strictly <= 30 px (never inflates HWND)
        assert_eq!(win7_orb_diameter(36, 22, 30, 1.0), 30);
        // 150% DPI on 60 px bar: targets 59 px, inscribed <= 60 px
        let d150 = win7_orb_diameter(66, 46, 60, 1.5);
        assert!((57..=60).contains(&d150), "d150={d150}");
    }
}
