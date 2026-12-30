//! Era-authentic Custom Chrome rendering for `rust-settings` (Windows XP through Windows 11).
//! Driven purely by `ResolvedTheme` capabilities with zero `Style::*` coupling.

use crate::*;
use std::ptr::null_mut;
use windows_sys::Win32::Graphics::GdiPlus::*;
use winrust_common::{
    chrome::{
        caption_btns::{CaptionButtonColors, CaptionButtonKind, CaptionClusterLayout, CaptionClusterStyle},
        nc_frame::NcButtonTracking,
    },
    materials::{
        backdrop_os::BackdropRequest,
        render_passes::{AeroPassParams, LunaGradientParams, LunaVariant, sample_vertical_srgb},
    },
    style::{
        ChromeGlyph, ChromeKind, CornerMode, GlyphPrimitive, ResolvedTheme, build_chrome_glyph,
        color::Rgba8, era_variants::EraVariant,
    },
    ui_metrics::{DpiSnap, PhysRect, ScaledMetrics, WindowThemeState},
};

/// Pure resolved visual specification for a window's Custom Chrome (testable without Win32).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct ChromeVisualSpec {
    pub cluster_style: CaptionClusterStyle,
    pub use_native_frame: bool,
    pub active: bool,
    pub titlebar_bg: Rgba8,
    pub titlebar_fg: Rgba8,
    pub border_color: Rgba8,
    pub border_px: i32,
    pub close_colors: CaptionButtonColors,
    pub aero_glow_dip: u16,
    pub luna_variant: Option<LunaVariant>,
    pub backdrop_request: BackdropRequest,
    pub client_bg: Rgba8,
    pub dialog_bg: Rgba8,
}

/// Derives the caption button cluster era purely from `ResolvedTheme` capabilities.
pub(crate) fn cluster_style_for(r: &ResolvedTheme) -> CaptionClusterStyle {
    match r.window_chrome {
        ChromeKind::Win98Bevel => CaptionClusterStyle::XpJewels,
        ChromeKind::Win7Gloss => CaptionClusterStyle::Win7Capsule,
        ChromeKind::Modern if r.corners == CornerMode::Square && r.geometry.caption_btn_std_dip.0 == 26 => CaptionClusterStyle::Win8Flat,
        ChromeKind::Modern | ChromeKind::Glass => CaptionClusterStyle::Win1011Flat,
        ChromeKind::WinXpLuna => CaptionClusterStyle::XpJewels,
    }
}

/// Maps `ResolvedTheme` capabilities to an OS backdrop request (`AeroGlass`, `Acrylic`, `Mica`, or `None`).
pub(crate) fn backdrop_request_for(r: &ResolvedTheme) -> BackdropRequest {
    match r.window_chrome {
        ChromeKind::Win7Gloss if !matches!(r.era_variant, Some(EraVariant::Win7AeroOpaque | EraVariant::Win7AeroBasic)) => BackdropRequest::AeroGlass,
        ChromeKind::Glass => BackdropRequest::Acrylic,
        ChromeKind::Modern if r.corners == CornerMode::Round && r.geometry.caption_btn_std_dip.0 == 46 => BackdropRequest::Mica,
        _ => BackdropRequest::None,
    }
}

/// Selects the XP Luna/Royale/Zune multi-stop titlebar gradient variant from `era_variant`.
pub(crate) fn luna_variant_for(r: &ResolvedTheme) -> LunaVariant {
    match r.era_variant {
        Some(EraVariant::XpLunaOlive) => LunaVariant::Olive,
        Some(EraVariant::XpLunaSilver) => LunaVariant::Silver,
        Some(EraVariant::XpRoyale) => LunaVariant::Royale,
        Some(EraVariant::XpZune) => LunaVariant::Zune,
        _ => LunaVariant::Blue,
    }
}

/// Returns the vector `ChromeGlyph` for a caption button in the given cluster era.
pub(crate) const fn caption_glyph_for(style: CaptionClusterStyle, kind: CaptionButtonKind, zoomed: bool) -> ChromeGlyph {
    match (style, kind) {
        (CaptionClusterStyle::XpJewels, CaptionButtonKind::Minimize) => ChromeGlyph::XpJewelMin,
        (CaptionClusterStyle::XpJewels, CaptionButtonKind::Maximize) => if zoomed { ChromeGlyph::Restore } else { ChromeGlyph::XpJewelMax },
        (CaptionClusterStyle::XpJewels, CaptionButtonKind::Close) => ChromeGlyph::XpJewelClose,
        (CaptionClusterStyle::Win7Capsule, CaptionButtonKind::Minimize) => ChromeGlyph::Win7CapsuleMin,
        (CaptionClusterStyle::Win7Capsule, CaptionButtonKind::Maximize) => if zoomed { ChromeGlyph::Restore } else { ChromeGlyph::Win7CapsuleMax },
        (CaptionClusterStyle::Win7Capsule, CaptionButtonKind::Close) => ChromeGlyph::Win7CapsuleClose,
        (_, CaptionButtonKind::Minimize) => ChromeGlyph::Minimize,
        (_, CaptionButtonKind::Maximize) => if zoomed { ChromeGlyph::Restore } else { ChromeGlyph::Maximize },
        (_, CaptionButtonKind::Close) => ChromeGlyph::Close,
    }
}

/// Resolves all Custom Chrome colours, dimensions, and era flags for `(r, state)`.
pub(crate) fn resolve_chrome_visual(r: &ResolvedTheme, state: WindowThemeState) -> ChromeVisualSpec {
    let cluster_style = cluster_style_for(r);
    let p = &r.extended_palette;
    let (titlebar_bg, titlebar_fg) = if state.active { (p.titlebar_active_bg, p.titlebar_active_fg) } else { (p.titlebar_inactive_bg, p.titlebar_inactive_fg) };
    let mut close_colors = cluster_style.close_colors(p);
    if cluster_style == CaptionClusterStyle::XpJewels {
        close_colors.close_default_bg = Rgba8::opaque(0xDE, 0x5C, 0x2F);
    } else if cluster_style == CaptionClusterStyle::Win7Capsule {
        close_colors = CaptionButtonColors { close_default_bg: Rgba8::opaque(0xD5, 0x4F, 0x36), close_hover_bg: Rgba8::opaque(0xD4, 0x28, 0x09), close_hover_glow: Rgba8::opaque(0xE6, 0x8E, 0x75) };
    }
    let border_dip = if cluster_style == CaptionClusterStyle::XpJewels { 3 } else { r.geometry.border_visible_dip.max(1) };
    ChromeVisualSpec {
        cluster_style, use_native_frame: r.use_native_window_frame, active: state.active,
        titlebar_bg, titlebar_fg, border_color: p.stroke_default,
        border_px: DpiSnap::dip_to_px(border_dip as f32, state.dpi.max(96)).max(1),
        close_colors,
        aero_glow_dip: if cluster_style == CaptionClusterStyle::Win7Capsule { r.aero_text_glow_dip.max(15) } else { 0 },
        luna_variant: (cluster_style == CaptionClusterStyle::XpJewels).then(|| luna_variant_for(r)),
        backdrop_request: backdrop_request_for(r),
        client_bg: p.window_client, dialog_bg: p.dialog_surface,
    }
}

/// Applies or clears asymmetric XP top-only rounded window corners (`SetWindowRgn`).
pub(crate) unsafe fn sync_top_rounded_rgn(hwnd: HWND) {
    if hwnd.is_null() {
        return;
    }
    let r = winrust_common::style::resolved();
    let maximized = unsafe { IsZoomed(hwnd) != 0 };
    let mut rc = RECT::default();
    if unsafe { GetWindowRect(hwnd, &mut rc) } == 0 {
        return;
    }
    let dpi = match unsafe { windows_sys::Win32::UI::HiDpi::GetDpiForWindow(hwnd) } {
        0 => 96,
        d => d,
    };
    let top_px = if !mini::active() && winrust_common::chrome::nc_frame::needs_top_rounded_rgn(&r.geometry, maximized) {
        DpiSnap::dip_to_px(r.geometry.window_radius_top_dip as f32, dpi)
    } else {
        0
    };
    winrust_common::chrome::nc_frame::apply_top_rounded_rgn(
        hwnd as isize,
        rc.right - rc.left,
        rc.bottom - rc.top,
        top_px,
        maximized,
    );
}

/// Computes `CaptionClusterLayout` in client-local physical pixels (`left = 0, top = 0`).
pub(crate) fn client_cluster_layout(cw: i32, ch: i32, metrics: &ScaledMetrics, r: &ResolvedTheme, zoomed: bool) -> CaptionClusterLayout {
    CaptionClusterLayout::compute(PhysRect { left: 0, top: 0, right: cw.max(1), bottom: ch.max(1) }, metrics, cluster_style_for(r), zoomed)
}

#[inline] fn argb_rgba(c: Rgba8) -> u32 { ((c.a as u32) << 24) | ((c.r as u32) << 16) | ((c.g as u32) << 8) | (c.b as u32) }
#[inline] fn phys_rect(r: PhysRect) -> RECT { RECT { left: r.left, top: r.top, right: r.right, bottom: r.bottom } }

fn cluster_rects(l: &CaptionClusterLayout) -> [(CaptionButtonKind, RECT); 3] {
    [(CaptionButtonKind::Minimize, phys_rect(l.minimize_rect)), (CaptionButtonKind::Maximize, phys_rect(l.maximize_rect)), (CaptionButtonKind::Close, phys_rect(l.close_rect))]
}

unsafe fn paint_glyph(g: *mut GpGraphics, r: RECT, glyph: ChromeGlyph, dpi: u32, color: Rgba8) {
    let scale = DpiSnap::scale_from_dpi(dpi.max(96));
    let prims = build_chrome_glyph(glyph, (r.right - r.left).max(2) as f32 / scale, (r.bottom - r.top).max(2) as f32 / scale, scale);
    let (col, ox, oy) = (argb_rgba(color), r.left as f32, r.top as f32);
    unsafe {
        let mut br = null_mut();
        let _ = GdipCreateSolidFill(col, &mut br);
        for p in prims {
            match p {
                GlyphPrimitive::Line { x0, y0, x1, y1, stroke_px } => {
                    let mut pen = null_mut();
                    if GdipCreatePen1(col, stroke_px, UnitPixel, &mut pen) == Ok && !pen.is_null() { GdipDrawLine(g, pen, ox + x0, oy + y0, ox + x1, oy + y1); GdipDeletePen(pen); }
                }
                GlyphPrimitive::RectStroke { x, y, w, h, stroke_px } => {
                    let mut pen = null_mut();
                    if GdipCreatePen1(col, stroke_px, UnitPixel, &mut pen) == Ok && !pen.is_null() { GdipDrawRectangle(g, pen, ox + x, oy + y, w, h); GdipDeletePen(pen); }
                }
                GlyphPrimitive::RectFill { x, y, w, h } if !br.is_null() => { GdipFillRectangle(g, br as *mut GpBrush, ox + x, oy + y, w, h); }
                _ => {}
            }
        }
        if !br.is_null() { GdipDeleteBrush(br as *mut GpBrush); }
    }
}

unsafe fn paint_era_bar(g: *mut GpGraphics, cw: i32, ch: i32, spec: &ChromeVisualSpec, layout: &CaptionClusterLayout, tr: NcButtonTracking) {
    let (tb, win_r) = (phys_rect(layout.titlebar_rect), RECT { left: 0, top: 0, right: cw, bottom: ch });
    unsafe {
        match spec.cluster_style {
            CaptionClusterStyle::XpJewels => {
                let (h, stops) = ((tb.bottom - tb.top).max(1), spec.luna_variant.map(LunaGradientParams::for_variant));
                for y in 0..h {
                    let c = match (spec.active, stops) { (true, Some(luna)) => sample_vertical_srgb(luna.stops, y as f32 / (h - 1).max(1) as f32), _ => spec.titlebar_bg };
                    glass::fill_rounded_on(g, RECT { left: tb.left, top: tb.top + y, right: tb.right, bottom: tb.top + y + 1 }, c.to_colorref().raw(), 1.0, 0);
                }
                glass::outline(g, win_r, spec.border_color.to_colorref().raw(), 1.0, spec.border_px as f32, 0);
                for (kind, r) in cluster_rects(layout) {
                    let (hot, held) = (tr.hovered == Some(kind), tr.pressed == Some(kind));
                    let bg = if kind == CaptionButtonKind::Close { if hot { spec.close_colors.close_hover_bg } else { spec.close_colors.close_default_bg } } else { spec.titlebar_bg };
                    glass::fill_rounded_on(g, r, bg.to_colorref().raw(), if held { 0.80 } else if hot { 1.0 } else { 0.92 }, 6);
                    glass::outline(g, r, rgb(255, 255, 255), 0.72, 1.0, 6);
                }
            }
            CaptionClusterStyle::Win7Capsule => {
                let aero = AeroPassParams::default();
                glass::fill_rounded_on(g, tb, spec.titlebar_bg.to_colorref().raw(), if spec.active { 0.62 } else { 0.36 }, 0);
                let mut pen = null_mut();
                if GdipCreatePen1(0x28FF_FFFF, ((tb.bottom - tb.top) as f32 * 0.85).max(12.0), UnitPixel, &mut pen) == Ok && !pen.is_null() {
                    let dx = (tb.bottom - tb.top) as f32 / aero.static_reflection_angle_deg.to_radians().tan();
                    GdipDrawLine(g, pen, cw as f32 * 0.28, tb.top as f32, cw as f32 * 0.28 + dx, tb.bottom as f32);
                    GdipDeletePen(pen);
                }
                glass::outline(g, win_r, aero.bevel_outer.to_colorref().raw(), aero.bevel_outer.a as f32 / 255.0, 1.0, 0);
                glass::outline(g, inset(win_r, 1), aero.bevel_inner.to_colorref().raw(), aero.bevel_inner.a as f32 / 255.0, 1.0, 0);
                let cap = RECT { left: layout.minimize_rect.left, top: layout.minimize_rect.top, right: layout.close_rect.right, bottom: layout.close_rect.bottom };
                let d = layout.bottom_radius_px * 2;
                glass::fill_rounded_on(g, cap, rgb(255, 255, 255), 0.14, d);
                for (kind, r) in cluster_rects(layout) {
                    let (hot, held) = (tr.hovered == Some(kind), tr.pressed == Some(kind));
                    if kind == CaptionButtonKind::Close {
                        let bg = if hot { spec.close_colors.close_hover_bg } else { spec.close_colors.close_default_bg };
                        glass::fill_rounded_on(g, r, bg.to_colorref().raw(), if held { 0.85 } else { 0.96 }, d / 2);
                        if hot { glass::outline(g, r, spec.close_colors.close_hover_glow.to_colorref().raw(), 0.90, 1.5, d / 2); }
                    } else if hot { glass::fill_rounded_on(g, r, rgb(0x5D, 0xC4, 0xF0), if held { 0.45 } else { 0.65 }, d / 2); }
                }
                glass::outline(g, cap, aero.bevel_outer.to_colorref().raw(), 0.55, 1.0, d);
            }
            CaptionClusterStyle::Win8Flat => {
                glass::fill_rounded_on(g, tb, spec.titlebar_bg.to_colorref().raw(), 1.0, 0);
                glass::outline(g, win_r, spec.border_color.to_colorref().raw(), 1.0, 1.0, 0);
                for (kind, r) in cluster_rects(layout) {
                    let (hot, held) = (tr.hovered == Some(kind), tr.pressed == Some(kind));
                    if kind == CaptionButtonKind::Close {
                        glass::fill_rounded_on(g, r, if hot { spec.close_colors.close_hover_bg } else { spec.close_colors.close_default_bg }.to_colorref().raw(), if held { 0.80 } else { 1.0 }, 0);
                    } else if hot { glass::fill_rounded_on(g, r, spec.titlebar_fg.to_colorref().raw(), if held { 0.22 } else { 0.14 }, 0); }
                }
            }
            CaptionClusterStyle::Win1011Flat => {
                for (kind, r) in cluster_rects(layout) {
                    if tr.hovered == Some(kind) {
                        let k = if tr.pressed == Some(kind) { 0.72 } else { 1.0 };
                        if kind == CaptionButtonKind::Close { glass::fill_rounded_on(g, r, spec.close_colors.close_hover_bg.to_colorref().raw(), k, 0); }
                        else { glass::fill_rounded_on(g, r, spec.titlebar_fg.to_colorref().raw(), 0.12 * k, 0); }
                    }
                }
            }
        }
    }
}

/// Paints era-authentic Custom Chrome (titlebar strip, borders, caption buttons, vector glyphs, and Aero title halo).
pub(crate) unsafe fn paint_classic_chrome(mem: HDC, cw: i32, ch: i32, state: WindowThemeState, r: &ResolvedTheme, layout: &CaptionClusterLayout, tr: NcButtonTracking, ink: &mut Ink) {
    let spec = resolve_chrome_visual(r, state);
    if spec.use_native_frame { return; }
    let title = t!("Параметры", "Settings", ar: "الإعدادات", ja: "設定", pt: "Configurações", zh: "设置", es: "Configuración", de: "Einstellungen", fr: "Paramètres", tr: "Ayarlar", tw: "設定", uk: "Параметри", pl: "Ustawienia");
    unsafe {
        glass::with_canvas(mem, |g| {
            paint_era_bar(g, cw, ch, &spec, layout, tr);
            for (kind, rr) in cluster_rects(layout) {
                let fg = match (spec.cluster_style, kind) {
                    (CaptionClusterStyle::XpJewels | CaptionClusterStyle::Win7Capsule, _) => Rgba8::opaque(255, 255, 255),
                    (CaptionClusterStyle::Win8Flat, CaptionButtonKind::Close) => Rgba8::opaque(255, 255, 255),
                    (CaptionClusterStyle::Win1011Flat, CaptionButtonKind::Close) if tr.hovered == Some(kind) => Rgba8::opaque(255, 255, 255),
                    _ => spec.titlebar_fg,
                };
                paint_glyph(g, rr, caption_glyph_for(spec.cluster_style, kind, state.maximized), state.dpi, fg);
            }
            if spec.aero_glow_dip > 0 {
                let tr_rect = phys_rect(layout.title_rect);
                let pad = DpiSnap::dip_to_px((spec.aero_glow_dip / 3) as f32, state.dpi.max(96)).max(2);
                let glow = RECT { left: tr_rect.left, top: (tr_rect.top + 2).min(tr_rect.bottom), right: (tr_rect.left + DpiSnap::dip_to_px(130.0, state.dpi.max(96))).min(tr_rect.right), bottom: (tr_rect.bottom - 2).max(tr_rect.top) };
                glass::fill_rounded_on(g, glow, rgb(255, 255, 255), 0.58, pad * 3);
            }
        });
        if spec.cluster_style != CaptionClusterStyle::Win1011Flat {
            ink.body(12.5, title, phys_rect(layout.title_rect), spec.titlebar_fg.to_colorref().raw(), DT_LEFT);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use winrust_common::style::{Style, UserOverrides, resolve};

    fn resolved_for(style: Style, native_frame: bool) -> ResolvedTheme {
        let empty = UserOverrides::default();
        resolve(style, &empty, &UserOverrides { use_native_window_frame: native_frame.then_some(true), ..Default::default() }, true)
    }

    #[test]
    fn resolves_classic_eras_titlebar_buttons_close_colors_and_native_bypass() {
        let (active_st, inactive_st) = (WindowThemeState::new(true, false, 96), WindowThemeState::new(false, false, 96));

        let xp_r = resolved_for(Style::WinXpClassic, false);
        let (xp_act, xp_inact) = (resolve_chrome_visual(&xp_r, active_st), resolve_chrome_visual(&xp_r, inactive_st));
        assert_eq!(xp_act.cluster_style, CaptionClusterStyle::XpJewels);
        assert_eq!(xp_act.cluster_style.dip_spec().0, 21);
        assert_eq!(xp_act.close_colors.close_default_bg, Rgba8::opaque(0xDE, 0x5C, 0x2F));
        assert_eq!(xp_act.border_px, 3);
        assert!(xp_act.luna_variant.is_some());
        assert_ne!(xp_act.titlebar_bg, xp_inact.titlebar_bg);

        let w7 = resolve_chrome_visual(&resolved_for(Style::Win7Classic, false), active_st);
        assert_eq!(w7.cluster_style, CaptionClusterStyle::Win7Capsule);
        assert_eq!((w7.cluster_style.dip_spec().0, w7.cluster_style.dip_spec().1), (29, 48));
        assert_eq!(w7.close_colors.close_default_bg, Rgba8::opaque(0xD5, 0x4F, 0x36));
        assert_eq!(w7.close_colors.close_hover_bg, Rgba8::opaque(0xD4, 0x28, 0x09));
        assert_eq!(w7.close_colors.close_hover_glow, Rgba8::opaque(0xE6, 0x8E, 0x75));
        assert_eq!(w7.aero_glow_dip, 15);
        assert_eq!(w7.backdrop_request, BackdropRequest::AeroGlass);

        let w81 = resolve_chrome_visual(&resolved_for(Style::Win81Classic, false), active_st);
        assert_eq!(w81.cluster_style, CaptionClusterStyle::Win8Flat);
        assert_eq!(w81.titlebar_bg, Rgba8::opaque(0x70, 0xAE, 0xE8));
        assert_eq!(w81.titlebar_fg, Rgba8::opaque(0x10, 0x18, 0x22));
        assert_eq!((w81.cluster_style.dip_spec().0, w81.cluster_style.dip_spec().1), (26, 45));
        assert_eq!(w81.close_colors.close_default_bg, Rgba8::opaque(0xC7, 0x50, 0x50));
        assert_eq!(w81.close_colors.close_hover_bg, Rgba8::opaque(0xE0, 0x43, 0x43));

        let w10 = resolve_chrome_visual(&resolved_for(Style::Win10Classic, false), active_st);
        let w11 = resolve_chrome_visual(&resolved_for(Style::Win11Classic, false), active_st);
        assert_eq!((w10.cluster_style, w11.cluster_style), (CaptionClusterStyle::Win1011Flat, CaptionClusterStyle::Win1011Flat));
        assert_eq!(w10.close_colors.close_hover_bg, Rgba8::opaque(0xE8, 0x11, 0x23));
        assert_eq!(w11.close_colors.close_hover_bg, Rgba8::opaque(0xE8, 0x11, 0x23));
        assert_eq!(w11.backdrop_request, BackdropRequest::Mica);

        assert!(resolve_chrome_visual(&resolved_for(Style::Win7Classic, true), active_st).use_native_frame);
    }
}
