//! GDI+ anti-aliased painting and text measurement helpers for `crate::dialog`.
use super::{DialogButton, DialogLayout, DialogSpec, DialogTheme, RectPx, Tone, scale_px};
use super::glass::contrast_ink;
#[cfg(feature = "dwrite")]
use crate::dwrite;
use crate::{
    controls::{ButtonStyle, ControlState, PushButtonVisual, layout_push_button, resolve_push_button},
    materials::{ElevationBorderParams, PaintBackend, backdrop_os::BackdropRequest},
    style::{BAD, ChromeGlyph, ChromeKind, CornerMode, GlyphPrimitive, ResolvedTheme, TextRenderPolicy, TypeStyle, TypographyRole, argb_u8, build_chrome_glyph, era_variants::EraVariant, font_family_installed, icon_face, mix, pick_installed_family, resolved, rgb, sys_ctx::MaterialTier, ui_face},
    ui_metrics::{DpiSnap, PhysPoint, ScaledMetrics, WindowThemeState},
};
use std::ptr::null_mut;
use windows_sys::Win32::{Foundation::RECT, Graphics::{Gdi::*, GdiPlus::*}};

const WHITE: u32 = rgb(255, 255, 255);

#[derive(Clone, Copy)]
pub(super) struct Colors {
    pub bg: u32,
    pub card: u32,
    pub footer: u32,
    pub line: u32,
    pub text: u32,
    pub dim: u32,
    pub accent: u32,
    pub on_accent: u32,
    pub titlebar_bg: u32,
    pub titlebar_fg: u32,
    pub close_default_bg: u32,
    pub close_hover_bg: u32,
    pub control_radius_px: i32,
    pub window_chrome: ChromeKind,
    pub use_native_frame: bool,
    pub backdrop_request: BackdropRequest,
    pub light: bool,
    pub square: bool,
    pub glass: bool,
    pub glows: Option<[u32; 3]>,
    pub accent_primary_buttons: bool,
    pub use_style_backdrop: bool,
}

fn backdrop_request_for(r: &ResolvedTheme) -> BackdropRequest {
    match r.window_chrome {
        ChromeKind::Win7Gloss if !matches!(r.era_variant, Some(EraVariant::Win7AeroOpaque | EraVariant::Win7AeroBasic)) => BackdropRequest::AeroGlass,
        ChromeKind::Glass => BackdropRequest::Acrylic,
        ChromeKind::Modern if r.corners == CornerMode::Round && r.geometry.caption_btn_std_dip.0 == 46 => BackdropRequest::Mica,
        _ => BackdropRequest::None,
    }
}

/// Pure dialog colour and geometry resolution from `ResolvedTheme` (zero `Style::*` coupling).
pub(super) fn colors_from_resolved(r: &ResolvedTheme, dpi: u32) -> Colors {
    let (p, m) = (&r.extended_palette, ScaledMetrics::compute(&r.geometry, WindowThemeState::new(true, false, dpi.max(96))));
    let (bg, text, elev) = (p.dialog_surface.to_colorref().raw(), p.text_primary.to_colorref().raw(), p.elevated_pane.to_colorref().raw());
    Colors {
        bg, card: p.card_default.to_colorref().raw(),
        footer: if elev != bg { elev } else { mix(bg, text, if r.light { 0.04 } else { 0.03 }) },
        line: p.stroke_default.to_colorref().raw(), text, dim: p.text_secondary.to_colorref().raw(),
        accent: p.accent_ramp.base.to_colorref().raw(), on_accent: p.on_accent.to_colorref().raw(),
        titlebar_bg: p.titlebar_active_bg.to_colorref().raw(), titlebar_fg: p.titlebar_active_fg.to_colorref().raw(),
        close_default_bg: p.close_default_bg.to_colorref().raw(), close_hover_bg: p.close_hover_bg.to_colorref().raw(),
        control_radius_px: m.control_radius_px, window_chrome: r.window_chrome, use_native_frame: r.use_native_window_frame,
        backdrop_request: backdrop_request_for(r), light: r.light, square: r.corners == CornerMode::Square,
        glass: false, glows: None, accent_primary_buttons: false, use_style_backdrop: false,
    }
}

/// Returns `true` only when OS backdrop composition is safe (Tier 2 GPU + no Win32 child HWNDs + custom frame).
pub(super) const fn should_apply_os_backdrop(c: Colors, tier: MaterialTier, has_child_hwnds: bool) -> bool {
    matches!(tier, MaterialTier::Tier2GpuHw) && !has_child_hwnds && !c.use_native_frame && !matches!(c.backdrop_request, BackdropRequest::None)
}

pub(super) fn current_colors(dpi: i32) -> Colors { colors_from_resolved(&resolved(), dpi.max(96) as u32) }

pub(super) fn colors_from_theme(t: DialogTheme, dpi: i32) -> Colors {
    Colors {
        bg: t.bg, card: t.card, footer: mix(t.bg, t.fg, if t.light { 0.04 } else { 0.03 }),
        line: t.sep, text: t.fg, dim: t.dim, accent: t.accent, on_accent: contrast_ink(t.accent),
        light: t.light, square: t.square, glass: t.glass, glows: t.glows,
        accent_primary_buttons: t.accent_primary_buttons, use_style_backdrop: t.use_style_backdrop,
        ..current_colors(dpi)
    }
}

pub(super) fn tone_colors(c: Colors, tone: Tone, hovered: bool) -> (u32, u32) {
    if c.accent_primary_buttons && matches!(tone, Tone::Accent | Tone::Warn) { return (c.accent, c.on_accent); }
    match tone {
        Tone::Accent => (c.accent, c.on_accent),
        Tone::Warn => if c.light { (rgb(176, 102, 0), WHITE) } else { (rgb(235, 168, 42), rgb(22, 18, 12)) },
        Tone::Danger => (if hovered { c.close_hover_bg } else { c.close_default_bg }, WHITE),
    }
}

pub(super) fn icon_tint(c: Colors, tone: Tone) -> u32 {
    match tone {
        Tone::Accent => if c.light { c.accent } else { mix(c.accent, c.text, 0.16) },
        Tone::Warn => if c.light { rgb(176, 102, 0) } else { rgb(255, 198, 66) },
        Tone::Danger => BAD,
    }
}

pub(super) fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }
pub(super) fn to_rect(r: RectPx) -> RECT { RECT { left: r.l, top: r.t, right: r.r, bottom: r.b } }

unsafe fn round_path(x: f32, y: f32, w: f32, h: f32, rad: f32) -> *mut GpPath {
    unsafe {
        let mut path = null_mut::<GpPath>();
        GdipCreatePath(FillModeAlternate, &mut path);
        let d = (rad * 2.0).min(w).min(h).max(0.1);
        GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
        GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
        GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
        GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
        GdipClosePathFigure(path);
        path
    }
}

pub(super) unsafe fn round_fill(g: *mut GpGraphics, r: RECT, rad: f32, color: u32, alpha: u8) {
    let (x, y, w, h) = (r.left as f32, r.top as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32);
    if w <= 0.0 || h <= 0.0 { return; }
    unsafe {
        let mut br = null_mut::<GpSolidFill>();
        GdipCreateSolidFill(argb_u8(color, alpha), &mut br);
        if rad <= 0.5 { GdipFillRectangle(g, br as *mut GpBrush, x, y, w, h); }
        else { let path = round_path(x, y, w, h, rad); GdipFillPath(g, br as *mut GpBrush, path); GdipDeletePath(path); }
        GdipDeleteBrush(br as *mut GpBrush);
    }
}

unsafe fn round_grad_v(g: *mut GpGraphics, r: RECT, rad: f32, top: u32, a_top: u8, bot: u32, a_bot: u8) {
    let (x, y, w, h) = (r.left as f32, r.top as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32);
    if w <= 0.0 || h <= 0.0 { return; }
    unsafe {
        let mut br = null_mut::<GpLineGradient>();
        let (p0, p1) = (PointF { X: x, Y: y }, PointF { X: x, Y: y + h });
        if GdipCreateLineBrush(&p0, &p1, argb_u8(top, a_top), argb_u8(bot, a_bot), WrapModeTileFlipXY, &mut br) != 0 || br.is_null() { return; }
        if rad <= 0.5 { GdipFillRectangle(g, br as *mut GpBrush, x, y, w, h); }
        else { let path = round_path(x, y, w, h, rad); GdipFillPath(g, br as *mut GpBrush, path); GdipDeletePath(path); }
        GdipDeleteBrush(br as *mut GpBrush);
    }
}

unsafe fn round_stroke(g: *mut GpGraphics, r: RECT, rad: f32, color: u32, alpha: u8, width: f32) {
    let (w, h) = ((r.right - r.left) as f32 - width, (r.bottom - r.top) as f32 - width);
    if w <= 0.0 || h <= 0.0 { return; }
    unsafe {
        let mut pen = null_mut::<GpPen>();
        if GdipCreatePen1(argb_u8(color, alpha), width, UnitPixel, &mut pen) != 0 || pen.is_null() { return; }
        let half = width * 0.5;
        let path = round_path(r.left as f32 + half, r.top as f32 + half, w, h, (rad - half).max(0.0));
        GdipDrawPath(g, pen, path); GdipDeletePath(path); GdipDeletePen(pen);
    }
}

pub(super) unsafe fn round_box(g: *mut GpGraphics, r: RECT, rad: f32, fill: u32, border: u32) {
    unsafe {
        round_fill(g, r, rad, border, 255);
        round_fill(g, RECT { left: r.left + 1, top: r.top + 1, right: r.right - 1, bottom: r.bottom - 1 }, (rad - 1.0).max(0.0), fill, 255);
    }
}

unsafe fn draw_chrome_glyph(g: *mut GpGraphics, r: RectPx, glyph: ChromeGlyph, dpi: i32, color: u32) {
    let scale = DpiSnap::scale_from_dpi(dpi.max(96) as u32);
    let prims = build_chrome_glyph(glyph, (r.w().max(2) as f32) / scale, (r.h().max(2) as f32) / scale, scale);
    let (col, ox, oy) = (argb_u8(color, 255), r.l as f32, r.t as f32);
    unsafe {
        for p in prims {
            if let GlyphPrimitive::Line { x0, y0, x1, y1, stroke_px } = p {
                let mut pen = null_mut::<GpPen>();
                if GdipCreatePen1(col, stroke_px, UnitPixel, &mut pen) == 0 && !pen.is_null() {
                    GdipDrawLine(g, pen, ox + x0, oy + y0, ox + x1, oy + y1); GdipDeletePen(pen);
                }
            }
        }
    }
}

/// Resolves a dialog typography role from `ResolvedTheme::type_scale` with family fallback.
pub(super) fn resolve_dialog_type(r: &ResolvedTheme, role: TypographyRole, has_alpha: bool, is_installed: impl Fn(&str) -> bool) -> (String, TypeStyle) {
    let st = r.type_scale.style_for(role, has_alpha);
    (pick_installed_family(&st, is_installed).to_string(), st)
}

/// Resolves push-button visual tokens (`ControlVisual`, bevel/gloss/elevation, `CornerRadiusClass::Control`).
pub(super) fn resolve_dialog_button(r: &ResolvedTheme, rect: RectPx, dpi: u32, state: ControlState, accent: bool) -> PushButtonVisual {
    let m = ScaledMetrics::compute(&r.geometry, WindowThemeState::new(true, false, dpi.max(96)));
    let lo = layout_push_button(PhysPoint { x: rect.l, y: rect.t }, (rect.w().max(1), rect.h().max(1)), &r.geometry, &m);
    resolve_push_button(&lo, state, &r.extended_palette, &m, &r.motion, r.window_chrome, PaintBackend::Tier1GdiOpaque, false, accent)
}

unsafe fn draw_elevation_border(g: *mut GpGraphics, r: RECT, rad: f32, elev: ElevationBorderParams) {
    let (top, bot, bh) = (elev.top_stroke.to_colorref().raw(), elev.bottom_stroke.to_colorref().raw(), elev.transition_px.max(1) as i32);
    unsafe {
        round_stroke(g, r, rad, top, 255, 1.0);
        round_grad_v(g, RECT { top: (r.bottom - bh).max(r.top), ..r }, rad.min(bh as f32), top, 120, bot, 220);
    }
}

unsafe fn draw_txt(dc: HDC, text: &str, r: RectPx, dpi: i32, size: i32, weight: i32, face: &str, color: u32, flags: u32, policy: TextRenderPolicy) {
    unsafe {
        let f = CreateFontW(-scale_px(size, dpi), 0, 0, 0, weight, 0, 0, 0, 1, 0, 0, 5, 0, wide(face).as_ptr());
        let old = SelectObject(dc, f);
        SetBkMode(dc, TRANSPARENT as i32);
        #[cfg(feature = "dwrite")]
        { let _guard = dwrite::render_policy_scope(Some(policy)); dwrite::draw_text(dc, text, to_rect(r), color, flags | DT_NOPREFIX); }
        #[cfg(not(feature = "dwrite"))]
        { let _ = policy; SetTextColor(dc, color); let mut rc = to_rect(r); DrawTextW(dc, wide(text).as_ptr(), -1, &mut rc, flags | DT_NOPREFIX); }
        SelectObject(dc, old); DeleteObject(f);
    }
}

pub(super) unsafe fn measure_txt(dc: HDC, text: &str, max_w: i32, dpi: i32, size: i32, weight: i32, multi: bool) -> (i32, i32) {
    unsafe {
        let f = CreateFontW(-scale_px(size, dpi), 0, 0, 0, weight, 0, 0, 0, 1, 0, 0, 5, 0, wide(ui_face()).as_ptr());
        let old = SelectObject(dc, f);
        let mut rc = RECT { left: 0, top: 0, right: max_w.max(1), bottom: 0 };
        let h = DrawTextW(dc, wide(text).as_ptr(), -1, &mut rc, DT_CALCRECT | DT_NOPREFIX | if multi { DT_WORDBREAK } else { DT_SINGLELINE });
        SelectObject(dc, old); DeleteObject(f);
        (rc.right - rc.left, h)
    }
}

pub(super) unsafe fn paint_button(dc: HDC, g: *mut GpGraphics, btn: &DialogButton, r: RectPx, c: Colors, dpi: i32, focused: bool, hovered: bool, pressed: bool, backdrop: Option<(HDC, i32, i32)>) {
    let p = |n: i32| scale_px(n, dpi);
    let res = resolved();
    let has_alpha = c.glass || matches!(c.backdrop_request, BackdropRequest::AeroGlass | BackdropRequest::Acrylic);
    let state = if pressed { ControlState::Pressed } else if hovered { ControlState::Hover } else if focused { ControlState::Focused } else { ControlState::Rest };
    let vis = resolve_dialog_button(&res, r, dpi.max(96) as u32, state, btn.tone.is_some());
    let rad = if c.square { 0.0 } else { vis.visual.radius_px as f32 };
    let (base, ink) = btn.tone.map_or((vis.visual.bg.to_colorref().raw(), vis.visual.fg.to_colorref().raw()), |t| tone_colors(c, t, hovered || pressed));
    let (body_fam, body_st) = resolve_dialog_type(&res, TypographyRole::BodyStrong, has_alpha, font_family_installed);
    let (cap_fam, cap_st) = resolve_dialog_type(&res, TypographyRole::Caption, has_alpha, font_family_installed);
    unsafe {
        match backdrop {
            Some((bdc, bx, by)) => { BitBlt(dc, r.l, r.t, r.w(), r.h(), bdc, bx, by, SRCCOPY); }
            None => { let ft_br = CreateSolidBrush(c.footer); FillRect(dc, &to_rect(r), ft_br); DeleteObject(ft_br); }
        }
        if c.glass && btn.tone.is_none() {
            let a = (if c.light { 12u16 } else { 22u16 } + if pressed { 30 } else if hovered { 18 } else { 0 }).min(255) as u8;
            round_fill(g, to_rect(r), rad, c.text, a);
            round_stroke(g, to_rect(r), rad, if focused { c.accent } else { c.text }, if focused { 255 } else if hovered { 66 } else { 32 }, if focused { p(2) as f32 } else { 1.0 });
        } else {
            let fill = if btn.tone.is_some() { if pressed { mix(base, ink, 0.16) } else if hovered { mix(base, ink, 0.08) } else { base } } else { base };
            let border = if focused { if btn.tone.is_some() { c.text } else { c.accent } } else if btn.tone.is_some() { fill } else { vis.visual.border.to_colorref().raw() };
            if focused {
                round_fill(g, to_rect(r), rad, border, 255);
                round_fill(g, RECT { left: r.l + p(2), top: r.t + p(2), right: r.r - p(2), bottom: r.b - p(2) }, (rad - p(2) as f32).max(0.0), fill, 255);
            } else { round_box(g, to_rect(r), rad, fill, border); }
            if let (Some(lt), Some(dk)) = (vis.bevel_light, vis.bevel_dark) {
                let (lc, dc_c) = (lt.to_colorref().raw(), dk.to_colorref().raw());
                for (rc, col) in [(RECT { left: r.l, top: r.t, right: r.r, bottom: r.t + 1 }, lc), (RECT { left: r.l, top: r.t, right: r.l + 1, bottom: r.b }, lc), (RECT { left: r.l, top: r.b - 1, right: r.r, bottom: r.b }, dc_c), (RECT { left: r.r - 1, top: r.t, right: r.r, bottom: r.b }, dc_c)] { round_fill(g, rc, 0.0, col, 255); }
            } else if vis.style == ButtonStyle::Gloss7 {
                if let Some(gb) = vis.gloss_top_band { round_grad_v(g, RECT { left: gb.left, top: gb.top, right: gb.right, bottom: gb.bottom }, rad, WHITE, 110, WHITE, 16); }
            } else if let Some(elev) = vis.visual.elevation_border { draw_elevation_border(g, to_rect(r), rad, elev); }
        }
        if btn.subtitle.is_empty() {
            draw_txt(dc, &btn.label, r, dpi, body_st.size_dip.round() as i32, body_st.weight as i32, &body_fam, ink, DT_CENTER | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS, body_st.render_policy);
        } else {
            let inn = RectPx { l: r.l + p(14), t: r.t + p(9), r: r.r - p(14), b: r.b - p(9) };
            let (_, lh) = measure_txt(dc, &btn.label, inn.w(), dpi, body_st.size_dip.round() as i32, body_st.weight as i32, true);
            draw_txt(dc, &btn.label, RectPx { b: inn.t + lh, ..inn }, dpi, body_st.size_dip.round() as i32, body_st.weight as i32, &body_fam, ink, DT_LEFT | DT_WORDBREAK, body_st.render_policy);
            draw_txt(dc, &btn.subtitle, RectPx { t: inn.t + lh + p(2), ..inn }, dpi, cap_st.size_dip.round() as i32, cap_st.weight as i32, &cap_fam, if btn.tone.is_some() { mix(ink, base, 0.22) } else { c.dim }, DT_LEFT | DT_WORDBREAK, cap_st.render_policy);
        }
    }
}

pub(super) unsafe fn paint_dialog_surface(dc: HDC, spec: &DialogSpec, lo: &DialogLayout, c: Colors, dpi: i32, draw_btns: bool, focused: i32, hovered: i32, backdrop: Option<HDC>) {
    let p = |n: i32| scale_px(n, dpi);
    let res = resolved();
    let has_alpha = c.glass || matches!(c.backdrop_request, BackdropRequest::AeroGlass | BackdropRequest::Acrylic);
    let (title_fam, title_st) = resolve_dialog_type(&res, TypographyRole::Title, has_alpha, font_family_installed);
    let (body_fam, body_st) = resolve_dialog_type(&res, TypographyRole::Body, has_alpha, font_family_installed);
    let (cap_fam, cap_st) = resolve_dialog_type(&res, TypographyRole::Caption, has_alpha, font_family_installed);
    unsafe {
        if let Some(bdc) = backdrop { BitBlt(dc, 0, 0, lo.width, lo.height, bdc, 0, 0, SRCCOPY); }
        else {
            for (rect, col) in [(RECT { left: 0, top: 0, right: lo.width, bottom: lo.footer_top }, c.bg), (RECT { left: 0, top: lo.footer_top, right: lo.width, bottom: lo.height }, c.footer), (RECT { left: 0, top: lo.footer_top, right: lo.width, bottom: lo.footer_top + 1 }, c.line)] {
                let br = CreateSolidBrush(col); FillRect(dc, &rect, br); DeleteObject(br);
            }
        }
        let mut g = null_mut::<GpGraphics>();
        GdipCreateFromHDC(dc, &mut g); GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
        let (tint, br) = (icon_tint(c, spec.icon_tone), if c.square { 0.0 } else { (c.control_radius_px * 2).max(p(6)) as f32 });
        if c.glass { round_fill(g, to_rect(lo.badge), br, tint, if c.light { 36 } else { 44 }); round_stroke(g, to_rect(lo.badge), br, tint, 92, 1.0); }
        else { round_box(g, to_rect(lo.badge), br, mix(c.bg, tint, 0.14), mix(c.bg, tint, 0.30)); }
        draw_txt(dc, spec.icon, lo.badge, dpi, 20, 400, icon_face(), tint, DT_CENTER | DT_SINGLELINE | DT_VCENTER, body_st.render_policy);
        draw_txt(dc, &spec.brand, lo.brand, dpi, cap_st.size_dip.round() as i32, 600, &cap_fam, c.dim, DT_LEFT | DT_SINGLELINE | DT_VCENTER, cap_st.render_policy);
        draw_txt(dc, &spec.heading, lo.heading, dpi, 18, title_st.weight as i32, &title_fam, c.text, DT_LEFT | DT_WORDBREAK, title_st.render_policy);
        draw_txt(dc, &spec.body, lo.body, dpi, body_st.size_dip.round() as i32, body_st.weight as i32, &body_fam, c.text, DT_LEFT | DT_WORDBREAK, body_st.render_policy);
        if let Some(card_r) = lo.card {
            let rad = if c.square { 0.0 } else { (c.control_radius_px * 2).max(p(6)) as f32 };
            if c.glass {
                let (top_c, top_a, bot_a, st_c, st_a) = if c.light { (WHITE, 199, 158, 0, 23) } else { (WHITE, 32, 18, WHITE, 44) };
                round_grad_v(g, to_rect(card_r), rad, top_c, top_a, top_c, bot_a); round_stroke(g, to_rect(card_r), rad, st_c, st_a, 1.0);
            } else { round_box(g, to_rect(card_r), rad, c.card, c.line); }
            let dot_col = if spec.icon_tone == Tone::Accent { c.dim } else { tint };
            for (line, lr) in spec.bullets.iter().zip(&lo.bullets) {
                draw_chrome_glyph(g, RectPx { l: lr.l - p(14), r: lr.l - p(2), t: lr.t + p(2), b: lr.t + p(14) }, ChromeGlyph::ChevronRight, dpi, dot_col);
                draw_txt(dc, line, *lr, dpi, cap_st.size_dip.round() as i32, cap_st.weight as i32, &cap_fam, c.text, DT_LEFT | DT_WORDBREAK, cap_st.render_policy);
            }
        }
        if draw_btns {
            for (id, r) in &lo.buttons {
                if let Some(b) = spec.buttons.iter().find(|x| x.id == *id) {
                    paint_button(dc, g, b, *r, c, dpi, focused == *id, hovered == *id, false, backdrop.map(|bdc| (bdc, r.l, r.t)));
                }
            }
        }
        GdipDeleteGraphics(g);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::style::{Style, UserOverrides, resolve};

    fn dlg_colors(style: Style, native_frame: bool, dpi: u32) -> Colors {
        let empty = UserOverrides::default();
        let r = resolve(style, &empty, &UserOverrides { use_native_window_frame: native_frame.then_some(true), ..Default::default() }, true);
        colors_from_resolved(&r, dpi)
    }

    #[test]
    fn dialog_colors_and_backdrop_reflect_each_classic_era_and_native_frame() {
        let xp = dlg_colors(Style::WinXpClassic, false, 96);
        assert_eq!(xp.bg, rgb(0xEC, 0xE9, 0xD8));
        assert_eq!(xp.window_chrome, ChromeKind::Win98Bevel);
        assert_eq!(xp.backdrop_request, BackdropRequest::None);

        let w7 = dlg_colors(Style::Win7Classic, false, 96);
        assert_eq!(w7.window_chrome, ChromeKind::Win7Gloss);
        assert_eq!(w7.backdrop_request, BackdropRequest::AeroGlass);
        assert!(should_apply_os_backdrop(w7, MaterialTier::Tier2GpuHw, false));
        assert!(!should_apply_os_backdrop(w7, MaterialTier::Tier2GpuHw, true));
        assert!(!should_apply_os_backdrop(w7, MaterialTier::Tier1OpaqueGdi, false));

        let w81 = dlg_colors(Style::Win81Classic, false, 96);
        assert_eq!(w81.titlebar_bg, rgb(0x70, 0xAE, 0xE8));
        assert_eq!(w81.titlebar_fg, rgb(0x10, 0x18, 0x22));
        assert!(w81.square);
        assert_eq!(w81.close_default_bg, rgb(0xC7, 0x50, 0x50));
        assert_eq!(w81.close_hover_bg, rgb(0xE0, 0x43, 0x43));

        let w10 = dlg_colors(Style::Win10Classic, false, 96);
        let (w11_96, w11_192) = (dlg_colors(Style::Win11Classic, false, 96), dlg_colors(Style::Win11Classic, false, 192));
        assert!(w10.square && !w11_96.square);
        assert_eq!(w11_96.backdrop_request, BackdropRequest::Mica);
        assert!(w11_192.control_radius_px > w11_96.control_radius_px);

        let native = dlg_colors(Style::Win7Classic, true, 96);
        assert!(native.use_native_frame);
        assert!(!should_apply_os_backdrop(native, MaterialTier::Tier2GpuHw, false));
    }

    #[test]
    fn dialog_type_scale_and_button_visual_resolve_per_era() {
        let empty = UserOverrides::default();
        let rect = RectPx { l: 0, t: 0, r: 100, b: 32 };

        let xp = resolve(Style::WinXpClassic, &empty, &empty, true);
        let (xp_title_fam, xp_title) = resolve_dialog_type(&xp, TypographyRole::Title, false, |_| true);
        let (xp_body_fam, xp_body) = resolve_dialog_type(&xp, TypographyRole::Body, false, |_| true);
        assert_eq!(xp_title_fam, "Trebuchet MS");
        assert_eq!(xp_body_fam, "Tahoma");
        assert_eq!(xp_title.render_policy, TextRenderPolicy::GdiClassic);
        assert_eq!(xp_body.render_policy, TextRenderPolicy::GdiClassic);
        let xp_btn = resolve_dialog_button(&xp, rect, 96, ControlState::Rest, false);
        assert_eq!(xp_btn.style, ButtonStyle::Bevel98);
        assert!(xp_btn.bevel_light.is_some() && xp_btn.bevel_dark.is_some());

        let w7 = resolve(Style::Win7Classic, &empty, &empty, true);
        let (w7_fam, w7_alpha) = resolve_dialog_type(&w7, TypographyRole::Body, true, |_| true);
        assert_eq!(w7_fam, "Segoe UI");
        assert_eq!(w7_alpha.render_policy, TextRenderPolicy::DirectWriteGrayscale);
        let w7_btn = resolve_dialog_button(&w7, rect, 96, ControlState::Rest, false);
        assert_eq!(w7_btn.style, ButtonStyle::Gloss7);
        assert!(w7_btn.gloss_top_band.is_some());
        assert_eq!(w7_btn.visual.radius_px, 3);

        let w10 = resolve(Style::Win10Classic, &empty, &empty, true);
        let w10_btn = resolve_dialog_button(&w10, rect, 96, ControlState::Rest, false);
        assert_eq!(w10_btn.visual.radius_px, 0);

        let w11 = resolve(Style::Win11Classic, &empty, &empty, true);
        let (w11_fam, w11_body) = resolve_dialog_type(&w11, TypographyRole::Body, true, |_| true);
        assert_eq!(w11_fam, "Segoe UI Variable");
        assert!(w11_body.opsz_pt.is_some());
        assert_eq!(w11_body.render_policy, TextRenderPolicy::DirectWriteGrayscale);
        let w11_btn = resolve_dialog_button(&w11, rect, 96, ControlState::Rest, false);
        assert_eq!(w11_btn.style, ButtonStyle::FlatFluent);
        assert_eq!(w11_btn.visual.radius_px, 4);
        assert_eq!(w11_btn.visual.elevation_border.map(|e| e.transition_px), Some(3));
        assert_eq!(w11_btn.visual.bg, w11.extended_palette.control_rest);
    }
}
