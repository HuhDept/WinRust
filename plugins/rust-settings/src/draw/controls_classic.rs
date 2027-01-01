//! Era-authentic typography (`TypeScale` + `dwrite::policy`), hierarchical corner radii
//! (`CornerRadiusClass`), and `common::controls::*` visual resolution and GDI+ painting
//! for `rust-settings`. Zero `Style::*` coupling.

use super::*;
use windows_sys::Win32::Graphics::GdiPlus::*;
use winrust_common::{
    controls::{
        ButtonStyle, CheckState, CheckboxVisual, ConsciousScrollbar, ControlState, ControlVisual,
        PushButtonVisual, SliderVisual, TabItemVisual, layout_push_button, layout_slider,
        resolve_checkbox, resolve_push_button, resolve_slider_visual, resolve_tab_item,
    },
    materials::{ElevationBorderParams, PaintBackend},
    style::{
        BackdropKind, ChromeKind, GlyphPrimitive, ResolvedTheme, TextRenderPolicy, TypographyRole,
        color::{ColorRef, Rgba8, SrgbPremul8},
        font_family_installed, pick_installed_family,
    },
    ui_metrics::{CornerRadiusClass, DpiSnap, PhysPoint, PhysRect, ScaledMetrics, WindowThemeState},
};

/// Resolved font family, metrics, `opsz`, and DirectWrite render policy for a `TypographyRole`.
#[derive(Clone, PartialEq, Debug)]
pub(crate) struct ResolvedRoleFont {
    pub family: String,
    pub size_dip: f32,
    pub weight: u16,
    pub opsz_pt: Option<f32>,
    pub render_policy: TextRenderPolicy,
}

/// Pure typography resolution from `ResolvedTheme::type_scale` with pluggable family availability.
pub(crate) fn resolve_role_font_with(r: &ResolvedTheme, role: TypographyRole, has_alpha: bool, is_installed: impl Fn(&str) -> bool) -> ResolvedRoleFont {
    let st = r.type_scale.style_for(role, has_alpha);
    ResolvedRoleFont { family: pick_installed_family(&st, is_installed).to_string(), size_dip: st.size_dip, weight: st.weight, opsz_pt: st.opsz_pt, render_policy: st.render_policy }
}

/// Resolves a `TypographyRole` against the installed Windows font families.
pub(crate) fn resolve_role_font(r: &ResolvedTheme, role: TypographyRole, has_alpha: bool) -> ResolvedRoleFont {
    resolve_role_font_with(r, role, has_alpha, font_family_installed)
}

/// Returns `true` when text is drawn over a translucent/glass/aurora surface (forcing Grayscale AA).
pub(crate) fn surface_has_alpha(r: &ResolvedTheme, glass_aurora: bool) -> bool {
    glass_aurora || matches!(r.window_chrome, ChromeKind::Glass | ChromeKind::Win7Gloss) || !matches!(r.backdrop, BackdropKind::None)
}

/// Computes `ScaledMetrics` for `(r, dpi, maximized)`.
pub(crate) fn scaled_metrics(r: &ResolvedTheme, dpi: i32, maximized: bool) -> ScaledMetrics {
    ScaledMetrics::compute(&r.geometry, WindowThemeState::new(true, maximized, dpi.max(96) as u32))
}

/// Hierarchical physical corner radius in pixels for `class`.
pub(crate) fn corner_radius_px(r: &ResolvedTheme, class: CornerRadiusClass, dpi: i32, maximized: bool) -> i32 {
    let m = scaled_metrics(r, dpi, maximized);
    match class {
        CornerRadiusClass::WindowTop => m.window_radius_top_px,
        CornerRadiusClass::WindowBottom => m.window_radius_bottom_px,
        CornerRadiusClass::WindowMaximized => 0,
        CornerRadiusClass::Flyout => m.flyout_radius_px,
        CornerRadiusClass::Control => m.control_radius_px,
        CornerRadiusClass::Tooltip => m.tooltip_radius_px,
        CornerRadiusClass::CaptionCluster => DpiSnap::dip_to_px(r.geometry.caption_cluster_radius_dip as f32, m.dpi),
    }
}

/// Corner diameter (`radius * 2`) for GDI+ rounded-rect helpers.
pub(crate) fn corner_diameter(r: &ResolvedTheme, class: CornerRadiusClass, dpi: i32) -> i32 {
    corner_radius_px(r, class, dpi, false) * 2
}

#[cfg(test)]
const XP_LUNA_BORDER: Rgba8 = Rgba8::opaque(0x7F, 0x9D, 0xB9);

/// Returns `true` when `r` targets a Windows XP visual style (Luna/Royale/Zune),
/// which renders 3 DIP rounded glossy controls (`#7F9DB9` border) instead of Win98 `Bevel98`.
pub(crate) fn is_xp_luna(r: &ResolvedTheme) -> bool {
    use winrust_common::style::era_variants::EraVariant::*;
    matches!(r.era_variant, Some(XpLunaBlue | XpLunaOlive | XpLunaSilver | XpRoyale | XpZune))
}

/// Resolves push-button visual tokens from `common::controls::button`.
pub(crate) fn resolve_button_visual(r: &ResolvedTheme, rc: RECT, dpi: i32, state: ControlState, accent: bool) -> PushButtonVisual {
    let m = scaled_metrics(r, dpi, false);
    let lo = layout_push_button(PhysPoint { x: rc.left, y: rc.top }, ((rc.right - rc.left).max(1), (rc.bottom - rc.top).max(1)), &r.geometry, &m);
    let mut vis = resolve_push_button(&lo, state, &r.extended_palette, &m, &r.motion, r.window_chrome, PaintBackend::Tier1GdiOpaque, false, accent);
    if is_xp_luna(r) {
        (vis.style, vis.bevel_light, vis.bevel_dark) = (ButtonStyle::Gloss7, None, None);
        vis.visual.radius_px = DpiSnap::dip_to_px(3.0, m.dpi);
        vis.visual.border = if matches!(state, ControlState::Hover | ControlState::Focused) {
            Rgba8::opaque(0xE6, 0x8B, 0x2C)
        } else {
            r.extended_palette.stroke_default
        };
        if !accent {
            vis.visual.bg = match state {
                ControlState::Pressed => Rgba8::opaque(0xE3, 0xE1, 0xD4),
                ControlState::Hover | ControlState::Focused => Rgba8::opaque(0xFF, 0xFD, 0xF5),
                ControlState::Disabled => Rgba8::opaque(0xF4, 0xF2, 0xE8),
                ControlState::Rest => Rgba8::opaque(0xFA, 0xFA, 0xF7),
            };
        }
        vis.gloss_top_band = Some(PhysRect { left: rc.left + 1, top: rc.top + 1, right: (rc.right - 1).max(rc.left + 1), bottom: rc.top + ((rc.bottom - rc.top) / 2).max(1) });
    } else if r.window_chrome == ChromeKind::Win7Gloss && !accent {
        vis.visual.bg = match state {
            ControlState::Pressed => Rgba8::opaque(0xC4, 0xE5, 0xF6),
            ControlState::Hover | ControlState::Focused => Rgba8::opaque(0xEA, 0xF6, 0xFD),
            ControlState::Disabled => Rgba8::opaque(0xF4, 0xF4, 0xF4),
            ControlState::Rest => Rgba8::opaque(0xF2, 0xF2, 0xF2),
        };
        vis.visual.border = match state {
            ControlState::Pressed => Rgba8::opaque(0x2C, 0x62, 0x8B),
            ControlState::Hover | ControlState::Focused => Rgba8::opaque(0x3C, 0x7F, 0xB1),
            ControlState::Disabled => Rgba8::opaque(0xAD, 0xB2, 0xB5),
            ControlState::Rest => Rgba8::opaque(0x70, 0x70, 0x70),
        };
    }
    vis
}

/// Resolves checkbox visual tokens and vector `ChromeGlyph::Check` primitives.
pub(crate) fn resolve_checkbox_visual(r: &ResolvedTheme, dpi: i32, state: ControlState, checked: CheckState) -> CheckboxVisual {
    let m = scaled_metrics(r, dpi, false);
    resolve_checkbox(state, checked, &r.extended_palette, &r.geometry, &m, &r.motion, r.window_chrome, PaintBackend::Tier1GdiOpaque, false)
}

/// Resolves slider track/active/thumb visual tokens from `common::controls::slider`.
pub(crate) fn resolve_slider_tokens(r: &ResolvedTheme, dpi: i32, state: ControlState) -> SliderVisual {
    let m = scaled_metrics(r, dpi, false);
    resolve_slider_visual(state, &r.extended_palette, &m, &r.motion, r.window_chrome, PaintBackend::Tier1GdiOpaque, false)
}

/// Resolves tab item visual tokens from `common::controls::tabs`.
#[allow(dead_code)]
pub(crate) fn resolve_tab_tokens(r: &ResolvedTheme, dpi: i32, active: bool, state: ControlState) -> TabItemVisual {
    let m = scaled_metrics(r, dpi, false);
    resolve_tab_item(active, state, &r.extended_palette, &m, &r.motion, r.window_chrome, PaintBackend::Tier1GdiOpaque, false)
}

/// Resolves `ConsciousScrollbar` geometry and `ControlVisual` tokens.
pub(crate) fn resolve_scrollbar_visual(r: &ResolvedTheme, dpi: i32, state: ControlState) -> (ConsciousScrollbar, ControlVisual) {
    let m = scaled_metrics(r, dpi, false);
    let sb = ConsciousScrollbar::for_chrome(r.window_chrome);
    let vis = sb.visual(state, &r.extended_palette, &m, &r.motion, r.window_chrome, PaintBackend::Tier1GdiOpaque, false);
    (sb, vis)
}

unsafe fn paint_bevel(g: *mut GpGraphics, r: RECT, light: Rgba8, dark: Rgba8) {
    let (lc, dc) = (light.to_colorref().raw(), dark.to_colorref().raw());
    for (rect, col) in [(RECT { bottom: r.top + 1, ..r }, lc), (RECT { right: r.left + 1, ..r }, lc), (RECT { top: r.bottom - 1, ..r }, dc), (RECT { left: r.right - 1, ..r }, dc)] {
        unsafe { glass::fill_rounded_on(g, rect, col, 1.0, 0) };
    }
}

/// Flattens a possibly translucent `Rgba8` token over an opaque GDI `COLORREF` in `SrgbPremul8` space.
pub(crate) fn flatten_rgba(c: Rgba8, bg: u32) -> u32 {
    if c.a == 255 {
        c.to_colorref().raw()
    } else {
        SrgbPremul8::from_rgba(c).flatten_on(ColorRef::from_raw(bg)).raw()
    }
}

/// Computes the `rust-settings` canvas background from `ResolvedTheme`: uses `dialog_surface`
/// (e.g. `#ECE9D8` in XP Luna, `#F0F0F0` in Win7/8) when an era variant defines a distinct dialog surface.
pub(crate) fn settings_surface_bg(r: &ResolvedTheme, custom_bg: Option<u32>) -> u32 {
    let ext = &r.extended_palette;
    let base = if r.era_variant.is_some() && ext.dialog_surface != ext.window_client {
        ext.dialog_surface.to_colorref().raw()
    } else {
        ext.window_client.to_colorref().raw()
    };
    glass::solid_base_color(base, custom_bg)
}

/// Paints a 3 px vertical `ControlElevationBorder` (`top_stroke` -> `bottom_stroke`).
pub(crate) unsafe fn paint_elevation_border(g: *mut GpGraphics, r: RECT, d: i32, elev: ElevationBorderParams, bg: u32) {
    let (top, bot) = (flatten_rgba(elev.top_stroke, bg), flatten_rgba(elev.bottom_stroke, bg));
    let band = elev.transition_px.max(1) as i32;
    unsafe {
        glass::outline(g, r, top, 1.0, 1.0, d);
        let strip = RECT { left: r.left + 1, top: (r.bottom - band).max(r.top), right: r.right - 1, bottom: r.bottom };
        glass::fill_rounded_on(g, strip, bot, 0.35, d.min(band * 2));
    }
}

/// Paints a settings card using hierarchical `CornerRadiusClass::Flyout` and era chrome finish.
pub(crate) unsafe fn paint_card(g: *mut GpGraphics, r: RECT, t: &Theme, res: &ResolvedTheme, dpi: i32) {
    let xp = is_xp_luna(res);
    let d = if xp { DpiSnap::dip_to_px(3.0, dpi.max(96) as u32) * 2 } else { corner_diameter(res, CornerRadiusClass::Flyout, dpi) };
    unsafe {
        if t.glass || t.themed {
            return glass::card(g, r, t, d);
        }
        let vis = ControlVisual::resolve(ControlState::Rest, &res.extended_palette, &scaled_metrics(res, dpi, false), &res.motion, res.window_chrome, PaintBackend::Tier1GdiOpaque, false, false);
        let card_col = flatten_rgba(res.extended_palette.card_default, t.bg);
        glass::fill_rounded_on(g, r, card_col, 1.0, d);
        if xp {
            glass::outline(g, r, flatten_rgba(res.extended_palette.stroke_default, t.bg), 1.0, 1.0, d);
        } else if res.window_chrome == ChromeKind::Win98Bevel {
            paint_bevel(g, r, Rgba8::opaque(255, 255, 255), res.extended_palette.stroke_default);
        } else if let Some(elev) = vis.elevation_border {
            paint_elevation_border(g, r, d, elev, card_col);
        } else {
            glass::outline(g, r, flatten_rgba(vis.border, card_col), 1.0, 1.0, d);
        }
    }
}

/// Paints a button/field surface via `PushButtonVisual`, `CornerRadiusClass::Control`, and era finish.
pub(crate) unsafe fn paint_button_surface(g: *mut GpGraphics, r: RECT, t: &Theme, res: &ResolvedTheme, dpi: i32, state: ControlState, accent: bool) {
    let xp = is_xp_luna(res);
    let vis = resolve_button_visual(res, r, dpi, state, accent);
    let d = if xp { vis.visual.radius_px * 2 } else { corner_diameter(res, CornerRadiusClass::Control, dpi) };
    unsafe {
        if t.glass || t.themed {
            return glass::field(g, r, t, d, if state == ControlState::Hover || state == ControlState::Focused { 1.0 } else { 0.0 });
        }
        let fill_col = flatten_rgba(vis.visual.bg, t.card);
        glass::fill_rounded_on(g, r, fill_col, 1.0, d);
        if let (Some(lt), Some(dk)) = (vis.bevel_light, vis.bevel_dark) {
            paint_bevel(g, r, lt, dk);
        } else if vis.style == ButtonStyle::Gloss7 {
            if let Some(gb) = vis.gloss_top_band {
                glass::fill_rounded_on(g, RECT { left: gb.left, top: gb.top, right: gb.right, bottom: gb.bottom }, rgb(255, 255, 255), if xp { 0.55 } else { 0.36 }, d);
            }
            if !accent {
                let bot = RECT { left: r.left + 1, top: (r.top + r.bottom) / 2, right: (r.right - 1).max(r.left + 1), bottom: (r.bottom - 1).max(r.top + 1) };
                if xp {
                    glass::fill_rounded_on(g, bot, rgb(0xEC, 0xE9, 0xD8), 0.45, d);
                } else if res.window_chrome == ChromeKind::Win7Gloss {
                    let bot_col = if matches!(state, ControlState::Hover | ControlState::Focused) { rgb(0xBE, 0xE6, 0xFD) } else { rgb(0xDD, 0xDD, 0xDD) };
                    glass::fill_rounded_on(g, bot, bot_col, 0.72, d);
                }
            }
            glass::outline(g, r, flatten_rgba(vis.visual.border, fill_col), 1.0, 1.0, d);
        } else if let Some(elev) = vis.visual.elevation_border {
            paint_elevation_border(g, r, d, elev, fill_col);
        } else {
            glass::outline(g, r, flatten_rgba(vis.visual.border, fill_col), 1.0, 1.0, d);
        }
    }
}

/// Whether a boolean setting row uses a classic era checkbox (Win98/XP/Win7) instead of a Fluent switch.
pub(crate) fn uses_classic_checkbox(res: &ResolvedTheme, t: &Theme) -> bool {
    !t.glass && !t.themed && matches!(res.window_chrome, ChromeKind::Win98Bevel | ChromeKind::WinXpLuna | ChromeKind::Win7Gloss)
}

/// Paints an era-authentic checkbox (XP/Win7) or Fluent switch (Win8/10/11/Glass).
pub(crate) unsafe fn paint_switch_or_check(g: *mut GpGraphics, right: i32, cy: i32, at: Option<f32>, t: &Theme, res: &ResolvedTheme, dpi: i32, warm: bool) {
    if uses_classic_checkbox(res, t) {
        let xp = is_xp_luna(res);
        let state = if at.is_none() { ControlState::Disabled } else { ControlState::Rest };
        let checked = if at.is_some_and(|v| v >= 0.5) { CheckState::Checked } else { CheckState::Unchecked };
        let vis = resolve_checkbox_visual(res, dpi, state, checked);
        let sz = DpiSnap::dip_to_px(res.geometry.checkbox_dip.max(13) as f32, dpi.max(96) as u32);
        let bx = RECT { left: right - sz, top: cy - sz / 2, right, bottom: cy - sz / 2 + sz };
        let d = if xp { DpiSnap::dip_to_px(2.0, dpi.max(96) as u32) * 2 } else { corner_diameter(res, CornerRadiusClass::Control, dpi) };
        let (box_fill, box_border, check_col) = if xp {
            (
                if state == ControlState::Disabled { rgb(0xF4, 0xF2, 0xE8) } else { rgb(255, 255, 255) },
                flatten_rgba(res.extended_palette.stroke_default, t.card),
                if state == ControlState::Disabled { rgb(0x80, 0x80, 0x80) } else { rgb(0x1A, 0x8A, 0x1A) },
            )
        } else if res.window_chrome == ChromeKind::Win7Gloss {
            (
                if state == ControlState::Disabled { rgb(0xF0, 0xF0, 0xF0) } else { rgb(255, 255, 255) },
                if checked == CheckState::Checked { rgb(0x3C, 0x7F, 0xB1) } else { rgb(0x8E, 0x8F, 0x8F) },
                if state == ControlState::Disabled { rgb(0x6D, 0x6D, 0x6D) } else { rgb(0x1E, 0x39, 0x5B) },
            )
        } else {
            (vis.box_fill.to_colorref().raw(), vis.box_border.to_colorref().raw(), vis.glyph_color.to_colorref().raw())
        };
        unsafe {
            glass::fill_rounded_on(g, bx, box_fill, 1.0, d);
            if res.window_chrome == ChromeKind::Win98Bevel {
                paint_bevel(g, bx, vis.box_border, Rgba8::opaque(255, 255, 255));
            } else {
                glass::outline(g, bx, box_border, 1.0, 1.0, d);
            }
            let col = glass::argb(check_col, 1.0);
            for prim in vis.glyph_primitives {
                if let GlyphPrimitive::Line { x0, y0, x1, y1, stroke_px } = prim {
                    let mut pen = null_mut();
                    if GdipCreatePen1(col, stroke_px.max(1.5), UnitPixel, &mut pen) == Ok && !pen.is_null() {
                        GdipDrawLine(g, pen, bx.left as f32 + x0, bx.top as f32 + y0, bx.left as f32 + x1, bx.top as f32 + y1);
                        GdipDeletePen(pen);
                    }
                }
            }
        }
        return;
    }
    unsafe { glass::switch(g, right, cy, at, t, dpi, warm) };
}

/// Paints a slider using `common::controls::slider` layout/visual tokens or glass fallback.
pub(crate) unsafe fn paint_slider(g: *mut GpGraphics, l: i32, r: i32, cy: i32, v: Option<f32>, colors: (u32, u32), t: &Theme, res: &ResolvedTheme, dpi: i32) {
    if t.glass || t.themed {
        return unsafe { glass::slider(g, l, r, cy, v, colors, t, dpi) };
    }
    let xp = is_xp_luna(res);
    let m = scaled_metrics(res, dpi, false);
    let bounds = PhysRect { left: l, top: cy - 12, right: r, bottom: cy + 12 };
    let lo = layout_slider(bounds, v.unwrap_or(0.0), &res.geometry, &m, false);
    let vis = resolve_slider_tokens(res, dpi, if v.is_none() { ControlState::Disabled } else { ControlState::Rest });
    let d = if xp { DpiSnap::dip_to_px(3.0, m.dpi) * 2 } else { corner_diameter(res, CornerRadiusClass::Control, dpi) };
    let to_r = |pr: PhysRect| RECT { left: pr.left, top: pr.top, right: pr.right, bottom: pr.bottom };
    let track_col = if xp { rgb(0xD4, 0xD0, 0xC8) } else if res.window_chrome == ChromeKind::Win7Gloss { rgb(0xD8, 0xD8, 0xD8) } else { flatten_rgba(vis.track_bg, t.card) };
    unsafe {
        glass::fill_rounded_on(g, to_r(lo.track_rect), track_col, 1.0, d);
        if v.is_some() {
            glass::fill_rounded_on(g, to_r(lo.active_track_rect), vis.active_fill.to_colorref().raw(), 1.0, d);
            let tr = to_r(lo.thumb_rect);
            let td = if !xp && (res.window_chrome == ChromeKind::Win98Bevel || res.corners == winrust_common::style::CornerMode::Square) { 0 } else { (tr.right - tr.left).max(d) };
            glass::fill_rounded_on(g, tr, vis.thumb_fill.to_colorref().raw(), 1.0, td);
            if xp {
                glass::outline(g, tr, flatten_rgba(res.extended_palette.stroke_default, t.card), 1.0, 1.0, td);
            } else if res.window_chrome == ChromeKind::Win98Bevel {
                paint_bevel(g, tr, Rgba8::opaque(255, 255, 255), vis.thumb_border);
            } else {
                glass::outline(g, tr, flatten_rgba(vis.thumb_border, t.card), 1.0, 1.0, td);
            }
        }
    }
}

/// Paints the scrollbar thumb via `ConsciousScrollbar` + `ControlVisual`.
pub(crate) unsafe fn paint_scrollbar_thumb(g: *mut GpGraphics, r: RECT, t: &Theme, res: &ResolvedTheme, dpi: i32, dragging: bool) {
    let xp = is_xp_luna(res);
    let (_, vis) = resolve_scrollbar_visual(res, dpi, if dragging { ControlState::Pressed } else { ControlState::Rest });
    let d = if !xp && (res.corners == winrust_common::style::CornerMode::Square || res.window_chrome == ChromeKind::Win98Bevel) {
        0
    } else if xp {
        DpiSnap::dip_to_px(3.0, dpi.max(96) as u32) * 2
    } else {
        (r.right - r.left).max(vis.radius_px * 2)
    };
    let alpha = if t.glass || t.themed { if dragging { 0.5 } else { 0.25 } } else { 1.0 };
    let col = if t.glass || t.themed { t.fg } else { flatten_rgba(vis.border, t.bg) };
    unsafe {
        glass::fill_rounded_on(g, r, col, alpha, d);
        if !t.glass && !t.themed && !xp && res.window_chrome == ChromeKind::Win98Bevel {
            paint_bevel(g, r, Rgba8::opaque(255, 255, 255), vis.border);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use winrust_common::style::{Style, UserOverrides, resolve};

    fn resolved_style(style: Style) -> ResolvedTheme {
        let empty = UserOverrides::default();
        resolve(style, &empty, &empty, true)
    }

    #[test]
    fn era_typography_resolves_families_opsz_and_render_policy() {
        let xp = resolved_style(Style::WinXpClassic);
        let xp_body = resolve_role_font_with(&xp, TypographyRole::Body, false, |_| true);
        let xp_title = resolve_role_font_with(&xp, TypographyRole::Title, false, |_| true);
        assert_eq!(xp_body.family, "Tahoma");
        assert_eq!(xp_body.render_policy, TextRenderPolicy::GdiClassic);
        assert_eq!(xp_title.family, "Trebuchet MS");
        assert_eq!(xp_title.render_policy, TextRenderPolicy::GdiClassic);

        let w7 = resolved_style(Style::Win7Classic);
        let w7_body = resolve_role_font_with(&w7, TypographyRole::Body, false, |_| true);
        assert_eq!(w7_body.family, "Segoe UI");
        assert_eq!(w7_body.render_policy, TextRenderPolicy::DirectWriteClearType);
        assert_eq!(w7_body.opsz_pt, None);

        let w11 = resolved_style(Style::Win11Classic);
        let w11_alpha = resolve_role_font_with(&w11, TypographyRole::Body, true, |_| true);
        assert_eq!(w11_alpha.family, "Segoe UI Variable");
        assert!(w11_alpha.opsz_pt.is_some());
        assert_eq!(w11_alpha.render_policy, TextRenderPolicy::DirectWriteGrayscale);
        let w11_mono = resolve_role_font_with(&w11, TypographyRole::Mono, false, |_| true);
        assert_eq!(w11_mono.family, "Consolas");
    }

    #[test]
    fn hierarchical_corner_radii_match_each_era() {
        let xp = resolved_style(Style::WinXpClassic);
        assert_eq!(corner_radius_px(&xp, CornerRadiusClass::Control, 96, false), 1);
        assert_eq!(corner_radius_px(&xp, CornerRadiusClass::Flyout, 96, false), 0);
        assert_eq!(corner_radius_px(&xp, CornerRadiusClass::Tooltip, 96, false), 0);

        let w7 = resolved_style(Style::Win7Classic);
        assert_eq!(corner_radius_px(&w7, CornerRadiusClass::Control, 96, false), 3);
        assert_eq!(corner_radius_px(&w7, CornerRadiusClass::Flyout, 96, false), 6);
        assert_eq!(corner_radius_px(&w7, CornerRadiusClass::Tooltip, 96, false), 3);

        for flat in [Style::Win8Classic, Style::Win81Classic, Style::Win10Classic] {
            let r = resolved_style(flat);
            assert_eq!(corner_radius_px(&r, CornerRadiusClass::Control, 96, false), 0);
            assert_eq!(corner_radius_px(&r, CornerRadiusClass::Flyout, 96, false), 0);
            assert_eq!(corner_radius_px(&r, CornerRadiusClass::Tooltip, 96, false), 0);
        }

        let w11 = resolved_style(Style::Win11Classic);
        assert_eq!(corner_radius_px(&w11, CornerRadiusClass::Control, 96, false), 4);
        assert_eq!(corner_radius_px(&w11, CornerRadiusClass::Flyout, 96, false), 8);
        assert_eq!(corner_radius_px(&w11, CornerRadiusClass::Tooltip, 96, false), 4);
        assert_eq!(corner_radius_px(&w11, CornerRadiusClass::WindowTop, 96, true), 0);
    }

    #[test]
    fn controls_resolve_elevation_border_bevel_and_gloss_per_era() {
        let rc = RECT { left: 0, top: 0, right: 120, bottom: 32 };
        let w11 = resolved_style(Style::Win11Classic);
        let btn11 = resolve_button_visual(&w11, rc, 96, ControlState::Rest, false);
        assert_eq!(btn11.style, ButtonStyle::FlatFluent);
        assert_eq!(btn11.visual.elevation_border.map(|e| e.transition_px), Some(3));
        assert_eq!(btn11.visual.radius_px, 4);

        let w98 = resolved_style(Style::Win98);
        assert!(!is_xp_luna(&w98));
        let btn_w98 = resolve_button_visual(&w98, rc, 96, ControlState::Rest, false);
        assert_eq!(btn_w98.style, ButtonStyle::Bevel98);
        assert!(btn_w98.bevel_light.is_some() && btn_w98.bevel_dark.is_some());
        assert!(btn_w98.visual.elevation_border.is_none());

        let xp = resolved_style(Style::WinXpClassic);
        assert!(is_xp_luna(&xp));
        let btn_xp = resolve_button_visual(&xp, rc, 96, ControlState::Rest, false);
        assert_ne!(btn_xp.style, ButtonStyle::Bevel98, "XP Luna must not use Win98 Bevel98 boxes");
        assert!(btn_xp.bevel_light.is_none() && btn_xp.bevel_dark.is_none());
        assert_eq!(btn_xp.visual.radius_px, 3);
        assert_eq!(btn_xp.visual.border, XP_LUNA_BORDER);
        assert!(btn_xp.gloss_top_band.is_some());

        let w7 = resolved_style(Style::Win7Classic);
        let btn_w7 = resolve_button_visual(&w7, rc, 96, ControlState::Rest, false);
        assert_eq!(btn_w7.style, ButtonStyle::Gloss7);
        assert!(btn_w7.gloss_top_band.is_some());

        let chk = resolve_checkbox_visual(&xp, 96, ControlState::Rest, CheckState::Checked);
        assert!(!chk.glyph_primitives.is_empty());
        let sl = resolve_slider_tokens(&w11, 96, ControlState::Hover);
        assert_eq!(sl.active_fill, w11.extended_palette.accent_ramp.light1);
        let tab = resolve_tab_tokens(&w11, 96, true, ControlState::Rest);
        assert_eq!(tab.indicator_color, Some(w11.extended_palette.accent_ramp.base));
        let (sb, _) = resolve_scrollbar_visual(&xp, 96, ControlState::Rest);
        assert_eq!(sb.collapsed_dip, 16);
    }

    #[test]
    fn all_21_styles_and_era_variants_resolve_valid_fonts_and_wcag_row_contrast() {
        use winrust_common::style::{
            ALL, ColorRef, contrast_ratio,
            era_variants::{ALL_VARIANTS, EraVariant},
        };
        let empty = UserOverrides::default();
        for style in ALL {
            let r = resolve(style, &empty, &empty, true);
            let t = theme_from_resolved(&r, None, true);
            let has_alpha = surface_has_alpha(&r, t.glass);
            for role in [TypographyRole::Body, TypographyRole::BodyStrong, TypographyRole::Title, TypographyRole::Caption] {
                let rf = resolve_role_font_with(&r, role, has_alpha, |_| true);
                assert!(!rf.family.trim().is_empty(), "{style:?} {role:?} resolved empty family");
                assert!(rf.weight >= 100 && rf.weight <= 900, "{style:?} {role:?} invalid weight {}", rf.weight);
            }
            let fg = ColorRef::from_raw(t.fg).to_rgba8();
            let card = ColorRef::from_raw(t.card).to_rgba8();
            let bg = ColorRef::from_raw(t.bg).to_rgba8();
            assert!(contrast_ratio(fg, card) >= 4.5, "{style:?} row fg/card contrast < 4.5: {:.2}", contrast_ratio(fg, card));
            assert!(contrast_ratio(fg, bg) >= 4.5, "{style:?} row fg/bg contrast < 4.5: {:.2}", contrast_ratio(fg, bg));
        }

        // WinXpClassic uses classic Luna cream #ECE9D8 (dialog_surface) as Settings canvas background.
        let xp = resolve(Style::WinXpClassic, &empty, &empty, true);
        let xp_theme = theme_from_resolved(&xp, None, true);
        assert!(!xp_theme.glass, "WinXpClassic must use solid dialog surface instead of Aurora");
        assert!(!xp_theme.themed, "Classic eras must not set atmos themed=true (which bypasses classic controls)");
        assert!(uses_classic_checkbox(&xp, &xp_theme), "WinXpClassic must draw classic XP checkboxes, not Fluent switches");
        assert_eq!(xp_theme.bg, rgb(0xEC, 0xE9, 0xD8));
        assert_eq!(xp_theme.card, rgb(255, 255, 255));
        assert_eq!(xp_theme.fg, rgb(0, 0, 0));

        // Win7Classic must be light, solid, high-contrast, with classic Win7 checkboxes.
        let w7 = resolve(Style::Win7Classic, &empty, &empty, true);
        let w7_theme = theme_from_resolved(&w7, None, true);
        assert!(!w7_theme.glass && !w7_theme.themed && w7_theme.light);
        assert!(uses_classic_checkbox(&w7, &w7_theme));
        assert_eq!(w7_theme.fg, rgb(0, 0, 0));
        assert_eq!(w7_theme.card, rgb(255, 255, 255));

        // Win8 / Win8.1 / Win10 / Win11 Classic use Fluent switches, not classic checkboxes.
        for modern_classic in [Style::Win8Classic, Style::Win81Classic, Style::Win10Classic, Style::Win11Classic] {
            let r = resolve(modern_classic, &empty, &empty, true);
            let t = theme_from_resolved(&r, None, true);
            assert!(!t.glass && !t.themed, "{modern_classic:?} must disable Aurora and atmos themed flag");
            assert!(!uses_classic_checkbox(&r, &t), "{modern_classic:?} should use Fluent switches");
        }
        // Custom background override still takes precedence over dialog_surface.
        let custom = rgb(0xD8, 0xE2, 0xDC);
        assert_eq!(settings_surface_bg(&xp, Some(custom)), custom);

        // Translucent dark card_default (Win11FluentDark: white alpha=13 over #202020 -> #2B2B2B)
        // must flatten cleanly instead of dropping alpha to #FFFFFF.
        for variant in ALL_VARIANTS {
            let ov = UserOverrides { era_variant: Some(variant), ..Default::default() };
            let r = resolve(Style::Win11Classic, &empty, &ov, true);
            let t = theme_from_resolved(&r, None, true);
            let fg = ColorRef::from_raw(t.fg).to_rgba8();
            let dim = ColorRef::from_raw(t.dim).to_rgba8();
            let card = ColorRef::from_raw(t.card).to_rgba8();
            let bg = ColorRef::from_raw(t.bg).to_rgba8();
            let acc = ColorRef::from_raw(t.accent).to_rgba8();
            let on_acc = ColorRef::from_raw(t.on_accent).to_rgba8();
            assert!(contrast_ratio(fg, card) >= 4.5, "{variant:?} fg/card contrast < 4.5: {:.2}", contrast_ratio(fg, card));
            assert!(contrast_ratio(fg, bg) >= 4.5, "{variant:?} fg/bg contrast < 4.5: {:.2}", contrast_ratio(fg, bg));
            assert!(contrast_ratio(dim, card) >= 4.5, "{variant:?} dim/card contrast < 4.5: {:.2}", contrast_ratio(dim, card));
            assert!(contrast_ratio(dim, bg) >= 4.5, "{variant:?} dim/bg contrast < 4.5: {:.2}", contrast_ratio(dim, bg));
            assert!(contrast_ratio(on_acc, acc) >= 4.5, "{variant:?} on_accent/accent contrast < 4.5: {:.2}", contrast_ratio(on_acc, acc));
            if variant == EraVariant::Win11FluentDark {
                assert_eq!(t.card, rgb(0x2B, 0x2B, 0x2B));
                assert!(!t.light);
            }
        }
    }
}
