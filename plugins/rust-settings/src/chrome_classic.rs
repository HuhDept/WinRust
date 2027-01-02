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
        color::{Rgba8, contrast_ratio}, era_variants::EraVariant,
    },
    ui_metrics::{DpiSnap, PhysRect, ScaledMetrics, TitleAlignment, WindowThemeState},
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

/// Returns `true` when Custom Chrome renders a dedicated top titlebar strip (XP/Win7/Win8/Win98).
pub(crate) fn has_classic_titlebar(r: &ResolvedTheme) -> bool {
    !r.use_native_window_frame && cluster_style_for(r) != CaptionClusterStyle::Win1011Flat
}

/// Resolves the inactive Win8/8.1 titlebar background, preferring Windows' `AccentColorInactive` when set.
pub(crate) fn win8_inactive_titlebar_bg(fallback: Rgba8, os_inactive: Option<winrust_common::style::color::ColorRef>) -> Rgba8 {
    os_inactive.map_or(fallback, |c| c.to_rgba8())
}

/// Resolves all Custom Chrome colours, dimensions, and era flags for `(r, state)`.
pub(crate) fn resolve_chrome_visual(r: &ResolvedTheme, state: WindowThemeState) -> ChromeVisualSpec {
    let cluster_style = cluster_style_for(r);
    let p = &r.extended_palette;
    let (mut titlebar_bg, mut titlebar_fg) = if state.active { (p.titlebar_active_bg, p.titlebar_active_fg) } else { (p.titlebar_inactive_bg, p.titlebar_inactive_fg) };
    if cluster_style == CaptionClusterStyle::Win8Flat && !state.active {
        titlebar_bg = win8_inactive_titlebar_bg(titlebar_bg, winrust_common::style::read_accent_color_inactive());
    }
    let mut close_colors = cluster_style.close_colors(p);
    if cluster_style == CaptionClusterStyle::XpJewels {
        close_colors.close_default_bg = Rgba8::opaque(0xDE, 0x5C, 0x2F);
    } else if cluster_style == CaptionClusterStyle::Win7Capsule {
        close_colors = CaptionButtonColors { close_default_bg: Rgba8::opaque(0xD5, 0x4F, 0x36), close_hover_bg: Rgba8::opaque(0xD4, 0x28, 0x09), close_hover_glow: Rgba8::opaque(0xE6, 0x8E, 0x75) };
    }
    let luna_variant = (cluster_style == CaptionClusterStyle::XpJewels).then(|| luna_variant_for(r));
    if state.active && luna_variant == Some(LunaVariant::Blue) {
        titlebar_fg = Rgba8::opaque(255, 255, 255);
    }
    let border_color = if let Some(lv) = luna_variant {
        if state.active {
            sample_vertical_srgb(LunaGradientParams::for_variant(lv).stops, 1.0)
        } else {
            p.titlebar_inactive_bg
        }
    } else {
        p.stroke_default
    };
    let border_dip = if cluster_style == CaptionClusterStyle::XpJewels { 3 } else { r.geometry.border_visible_dip.max(1) };
    ChromeVisualSpec {
        cluster_style, use_native_frame: r.use_native_window_frame, active: state.active,
        titlebar_bg, titlebar_fg, border_color,
        border_px: DpiSnap::dip_to_px(border_dip as f32, state.dpi.max(96)).max(1),
        close_colors,
        aero_glow_dip: if cluster_style == CaptionClusterStyle::Win7Capsule { r.aero_text_glow_dip.max(15) } else { 0 },
        luna_variant,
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
    let top_px = if !mini::active()
        && !r.use_native_window_frame
        && winrust_common::chrome::nc_frame::needs_top_rounded_rgn(&r.geometry, maximized)
    {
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

unsafe fn bottom_rounded_path(r: RECT, rad: i32) -> *mut GpPath {
    let (x, y, w, h) = (r.left as f32, r.top as f32, (r.right - r.left).max(1) as f32, (r.bottom - r.top).max(1) as f32);
    let d = ((rad.max(0) * 2) as f32).min(w).min(h);
    let mut path = null_mut();
    unsafe {
        GdipCreatePath(FillModeAlternate, &mut path);
        if path.is_null() { return null_mut(); }
        if d <= 0.5 {
            GdipAddPathRectangle(path, x, y, w, h);
        } else {
            GdipAddPathLine(path, x, y, x + w, y);
            GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
            GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
            GdipClosePathFigure(path);
        }
    }
    path
}

unsafe fn paint_bottom_rounded(g: *mut GpGraphics, r: RECT, rad: i32, fill: Option<u32>, stroke: Option<(u32, f32)>) {
    unsafe {
        let path = bottom_rounded_path(r, rad);
        if path.is_null() { return; }
        if let Some(argb) = fill {
            let mut br = null_mut();
            if GdipCreateSolidFill(argb, &mut br) == Ok && !br.is_null() { GdipFillPath(g, br as *mut GpBrush, path); GdipDeleteBrush(br as *mut GpBrush); }
        }
        if let Some((argb, w)) = stroke {
            let mut pen = null_mut();
            if GdipCreatePen1(argb, w, UnitPixel, &mut pen) == Ok && !pen.is_null() { GdipDrawPath(g, pen, path); GdipDeletePen(pen); }
        }
        GdipDeletePath(path);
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
                    glass::fill_rounded_on(g, r, bg.to_colorref().raw(), if held { 0.80 } else if hot { 1.0 } else { 0.94 }, 6);
                    let top_half = RECT { left: r.left + 1, top: r.top + 1, right: r.right - 1, bottom: r.top + (r.bottom - r.top) / 2 };
                    glass::fill_rounded_on(g, top_half, rgb(255, 255, 255), if held { 0.14 } else if hot { 0.44 } else { 0.30 }, 4);
                    glass::outline(g, r, rgb(255, 255, 255), if hot { 0.95 } else { 0.78 }, 1.0, 6);
                }
            }
            CaptionClusterStyle::Win7Capsule => {
                let aero = AeroPassParams::default();
                let tbh = (tb.bottom - tb.top).max(1);
                glass::fill_rounded_on(g, tb, spec.titlebar_bg.to_colorref().raw(), if spec.active { 0.65 } else { 0.36 }, 0);
                glass::fill_rounded_on(g, RECT { bottom: tb.top + tbh / 2, ..tb }, rgb(255, 255, 255), if spec.active { 0.32 } else { 0.18 }, 0);
                let mut pen = null_mut();
                if GdipCreatePen1(if spec.active { 0x2EFF_FFFF } else { 0x18FF_FFFF }, (tbh as f32 * 0.85).max(12.0), UnitPixel, &mut pen) == Ok && !pen.is_null() {
                    let dx = tbh as f32 / aero.static_reflection_angle_deg.to_radians().tan();
                    GdipDrawLine(g, pen, cw as f32 * 0.28, tb.top as f32, cw as f32 * 0.28 + dx, tb.bottom as f32);
                    GdipDeletePen(pen);
                }
                glass::fill_rounded_on(g, RECT { top: tb.bottom - 1, ..tb }, rgb(0, 0, 0), if spec.active { 0.24 } else { 0.14 }, 0);
                glass::outline(g, win_r, aero.bevel_outer.to_colorref().raw(), aero.bevel_outer.a as f32 / 255.0, 1.0, 0);
                glass::outline(g, inset(win_r, 1), aero.bevel_inner.to_colorref().raw(), aero.bevel_inner.a as f32 / 255.0, 1.0, 0);
                let cap = RECT { left: layout.minimize_rect.left, top: layout.minimize_rect.top, right: layout.close_rect.right, bottom: layout.close_rect.bottom };
                let rad = layout.bottom_radius_px;
                let well_a = if spec.active { 0x72 } else { 0x42 };
                paint_bottom_rounded(g, cap, rad, Some((well_a << 24) | 0x0010_2640), None);
                glass::fill_rounded_on(g, RECT { left: cap.left + 1, top: cap.top, right: cap.right - 1, bottom: cap.top + (cap.bottom - cap.top) / 2 }, rgb(255, 255, 255), 0.20, 0);
                for (kind, r) in cluster_rects(layout) {
                    let (hot, held) = (tr.hovered == Some(kind), tr.pressed == Some(kind));
                    let mid = r.top + (r.bottom - r.top) / 2;
                    if kind == CaptionButtonKind::Close {
                        let (top_c, bot_c) = if held { (rgb(0xA8, 0x32, 0x1F), rgb(0x7D, 0x0D, 0x01)) }
                            else if hot { (rgb(0xEE, 0x6D, 0x56), spec.close_colors.close_hover_bg.to_colorref().raw()) }
                            else { (rgb(0xE0, 0xA1, 0x97), spec.close_colors.close_default_bg.to_colorref().raw()) };
                        glass::fill_rounded_on(g, RECT { bottom: mid, ..r }, top_c, 0.96, 0);
                        glass::fill_rounded_on(g, RECT { top: mid, ..r }, bot_c, 0.98, 0);
                        if hot { glass::outline(g, r, spec.close_colors.close_hover_glow.to_colorref().raw(), 0.92, 1.5, 4); }
                    } else if hot {
                        glass::fill_rounded_on(g, r, rgb(0x5D, 0xC4, 0xF0), if held { 0.46 } else { 0.68 }, 0);
                    }
                }
                for sep_x in [layout.maximize_rect.left, layout.close_rect.left] {
                    glass::fill_rounded_on(g, RECT { left: sep_x, top: cap.top, right: sep_x + 1, bottom: cap.bottom }, rgb(0, 0, 0), 0.38, 0);
                }
                paint_bottom_rounded(g, cap, rad, None, Some((argb_rgba(aero.bevel_outer), 1.0)));
                paint_bottom_rounded(g, inset(cap, 1), (rad - 1).max(0), None, Some((0x70FF_FFFF, 1.0)));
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
    let title = tr!("rust_settings.settings_3");
    let white = Rgba8::opaque(255, 255, 255);
    let xp_std_fg = if contrast_ratio(white, spec.titlebar_bg) >= 4.0 { white } else { spec.titlebar_fg };
    unsafe {
        glass::with_canvas(mem, |g| {
            paint_era_bar(g, cw, ch, &spec, layout, tr);
            for (kind, rr) in cluster_rects(layout) {
                let fg = match (spec.cluster_style, kind) {
                    (CaptionClusterStyle::XpJewels, CaptionButtonKind::Close) => white,
                    (CaptionClusterStyle::XpJewels, _) => xp_std_fg,
                    (CaptionClusterStyle::Win7Capsule, _) => white,
                    (CaptionClusterStyle::Win8Flat, CaptionButtonKind::Close) => white,
                    (CaptionClusterStyle::Win1011Flat, CaptionButtonKind::Close) if tr.hovered == Some(kind) => white,
                    _ => spec.titlebar_fg,
                };
                paint_glyph(g, rr, caption_glyph_for(spec.cluster_style, kind, state.maximized), state.dpi, fg);
            }
            if spec.aero_glow_dip > 0 {
                let tr_rect = phys_rect(layout.title_rect);
                let pad = DpiSnap::dip_to_px((spec.aero_glow_dip / 3) as f32, state.dpi.max(96)).max(3);
                let span = DpiSnap::dip_to_px((title.chars().count() as f32 * 8.5 + 24.0).clamp(72.0, 180.0), state.dpi.max(96));
                let glow = RECT { left: (tr_rect.left - pad).max(2), top: (tr_rect.top + 2).min(tr_rect.bottom), right: (tr_rect.left + span).min(tr_rect.right), bottom: (tr_rect.bottom - 2).max(tr_rect.top) };
                for (ex, a) in [(pad, 0.24), (pad / 2, 0.38), (0, 0.56)] {
                    glass::fill_rounded_on(g, inset(glow, -ex), rgb(255, 255, 255), a, (pad + ex) * 2);
                }
            }
        });
        if spec.cluster_style != CaptionClusterStyle::Win1011Flat {
            let align = if r.geometry.title_alignment == TitleAlignment::Center { DT_CENTER } else { DT_LEFT };
            let tr_rect = if align == DT_CENTER {
                RECT { left: layout.titlebar_rect.left, top: layout.titlebar_rect.top, right: layout.minimize_rect.left, bottom: layout.titlebar_rect.bottom }
            } else {
                phys_rect(layout.title_rect)
            };
            if spec.cluster_style == CaptionClusterStyle::XpJewels {
                if contrast_ratio(white, spec.titlebar_fg) < 2.0 {
                    let sh = RECT { left: tr_rect.left + 1, top: tr_rect.top + 1, right: tr_rect.right + 1, bottom: tr_rect.bottom + 1 };
                    ink.bold(13.0, title, sh, rgb(0x00, 0x1E, 0x5A), align);
                }
                ink.bold(13.0, title, tr_rect, spec.titlebar_fg.to_colorref().raw(), align);
            } else {
                ink.body(12.5, title, tr_rect, spec.titlebar_fg.to_colorref().raw(), align);
            }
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
        assert_eq!(xp_act.titlebar_fg, Rgba8::opaque(255, 255, 255));
        assert_ne!(xp_act.titlebar_bg, xp_inact.titlebar_bg);
        assert_ne!(xp_act.border_color, xp_inact.border_color);
        assert!(has_classic_titlebar(&xp_r));
        assert!(has_classic_titlebar(&resolved_for(Style::Win7Classic, false)));
        assert!(has_classic_titlebar(&resolved_for(Style::Win8Classic, false)));
        assert!(has_classic_titlebar(&resolved_for(Style::Win81Classic, false)));
        assert!(!has_classic_titlebar(&resolved_for(Style::Win10Classic, false)));
        assert!(!has_classic_titlebar(&resolved_for(Style::Win11Classic, false)));
        assert!(!has_classic_titlebar(&resolved_for(Style::Win7Classic, true)));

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
        let fallback = Rgba8::opaque(0xEB, 0xEB, 0xEB);
        let custom = winrust_common::style::color::ColorRef::from_rgb(0x40, 0x60, 0x80);
        assert_eq!(win8_inactive_titlebar_bg(fallback, None), fallback);
        assert_eq!(win8_inactive_titlebar_bg(fallback, Some(custom)), Rgba8::opaque(0x40, 0x60, 0x80));
    }
}
