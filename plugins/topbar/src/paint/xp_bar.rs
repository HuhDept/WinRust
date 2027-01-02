//! Era-aware taskbar surfaces, XP wide text app buttons, differentiated XP systray,
//! and OS backdrop integration via `winrust_common::materials`.

use super::*;
use windows_sys::Win32::Graphics::GdiPlus::{
    GdipDrawRectangleI, GdipFillPolygon, GdipFillRectangleI, GdipSetSolidFillColor, PointF,
};
use i18n::materials::{
    AeroPassParams, BackdropRequest, LunaGradientParams, LunaVariant, OsBackdropAction, apply_os_backdrop,
    sample_vertical_srgb, select_os_backdrop,
};
use i18n::style::{
    BarSurfaceKind, EraVariant, ExtendedPalette, ResolvedTheme, StartLogoKind, TaskbarAppsStyle,
    color::SrgbPremul8,
    sys_ctx::{MaterialTier, effective_tier, system_theme_context},
};

/// Maps an active classic `EraVariant` to its `LunaVariant` gradient stops when XP-family.
pub(crate) const fn luna_variant_for(era: Option<EraVariant>) -> Option<LunaVariant> {
    match era {
        Some(EraVariant::XpLunaBlue) => Some(LunaVariant::Blue),
        Some(EraVariant::XpLunaOlive) => Some(LunaVariant::Olive),
        Some(EraVariant::XpLunaSilver) => Some(LunaVariant::Silver),
        Some(EraVariant::XpRoyale) => Some(LunaVariant::Royale),
        Some(EraVariant::XpZune) => Some(LunaVariant::Zune),
        _ => None,
    }
}

/// Returns `true` when the active theme pairs an XP-style taskbar with a visually distinct
/// `extended_palette.taskbar_systray_bg` (e.g. Luna Blue `#14A5F4` over `#245DDA`).
pub(crate) fn has_differentiated_systray(r: &ResolvedTheme) -> bool {
    let (bg, tray) = (r.extended_palette.taskbar_bg, r.extended_palette.taskbar_systray_bg);
    let rgb_diff = bg.r != tray.r || bg.g != tray.g || bg.b != tray.b;
    rgb_diff
        && (r.taskbar_apps_style == TaskbarAppsStyle::WideTextButtons
            || r.start_logo == StartLogoKind::WinXpPill)
}

/// Computes 9-slice patches for an XP taskbar strip when an external texture pack defines
/// `SliceSlot::TaskbarBg`; returns `None` to preserve the clean-room procedural sRGB gradient.
#[allow(dead_code)]
pub(crate) fn xp_taskbar_nine_slice_patches(
    cr: RECT,
    pack: Option<&i18n::materials::texture_pack::TexturePackManifest>,
) -> Option<[i18n::materials::nine_slice::PatchRect; 9]> {
    let spec = pack?.slices.iter().find(|s| s.slot == i18n::materials::nine_slice::SliceSlot::TaskbarBg)?;
    Some(i18n::materials::nine_slice::compute_nine_slice_patches(
        spec.src_rect[2] as i32,
        spec.src_rect[3] as i32,
        cr.left,
        cr.top,
        (cr.right - cr.left).max(0),
        (cr.bottom - cr.top).max(0),
        spec.margins,
    ))
}

/// Paints a Windows XP Luna/Royale/Zune taskbar background using multi-stop sRGB vertical gradients.
pub(crate) unsafe fn paint_luna_bar_bg(dc: HDC, cr: RECT, variant: LunaVariant) {
    let params = LunaGradientParams::for_variant(variant);
    let h = cr.bottom.max(1);
    for y in 0..h {
        let t = y as f32 / (h - 1).max(1) as f32;
        let col = sample_vertical_srgb(params.stops, t).to_colorref().raw();
        fill(dc, RECT { left: 0, top: y, right: cr.right, bottom: y + 1 }, col, 0);
    }
    let top_hi = mix(sample_vertical_srgb(params.stops, 0.0).to_colorref().raw(), rgb(255, 255, 255), 0.25);
    let edge = if at_top() { h - 1 } else { 0 };
    fill(dc, RECT { left: 0, top: edge, right: cr.right, bottom: edge + 1 }, top_hi, 0);
}

/// Draws a subtle 1 px white border (`rgba(255,255,255,0.35)`) for XP Luna hover pills.
pub(crate) unsafe fn paint_xp_hover_border(dc: HDC, r: RECT) {
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    if w < 2 || h < 2 { return; }
    let mut g: *mut GpGraphics = null_mut();
    if GdipCreateFromHDC(dc, &mut g) != 0 || g.is_null() { return; }
    let mut pen: *mut GpPen = null_mut();
    GdipCreatePen1(0x59FF_FFFF, 1.0, UnitPixel, &mut pen);
    if !pen.is_null() {
        GdipDrawRectangleI(g, pen, r.left, r.top, w - 1, h - 1);
        GdipDeletePen(pen);
    }
    GdipDeleteGraphics(g);
}

/// Returns `true` when Win7 Aero Glass should force `per_pixel` / `UpdateLayeredWindow` compositing.
pub(crate) fn aero_glass_per_pixel_active(r: &ResolvedTheme) -> bool {
    if r.bar_surface != BarSurfaceKind::Win7Aero
        || matches!(r.era_variant, Some(EraVariant::Win7AeroOpaque | EraVariant::Win7AeroBasic))
    {
        return false;
    }
    let ctx = system_theme_context();
    effective_tier(&ctx, r.material_tier, false, false) == MaterialTier::Tier2GpuHw
}

/// Selects the OS compositor backdrop for `topbar`'s `WS_EX_LAYERED` + `UpdateLayeredWindow` bar windows.
///
/// DWM ignores `DWMWA_SYSTEMBACKDROP_TYPE` on `UpdateLayeredWindow` surfaces, whereas
/// `WCA_ACCENT_POLICY` (`ACCENT_ENABLE_BLURBEHIND`) delivers real Gaussian blur behind translucent
/// `ULW_ALPHA` bars on both Windows 10 and Windows 11 (21H2–25H2) without double-tinting or drag lag.
#[allow(dead_code)]
pub(crate) fn select_layered_bar_backdrop(
    r: &ResolvedTheme,
    tier: MaterialTier,
    alpha: u8,
) -> OsBackdropAction {
    if backdrop_request_for(r) == BackdropRequest::AeroGlass && tier == MaterialTier::Tier2GpuHw && alpha < 255 {
        OsBackdropAction::Win10AccentBlurBehind
    } else {
        OsBackdropAction::Clear
    }
}

/// Paints the Win7 Aero Glass double 1 px bevel and static 54-degree diagonal reflection streak
/// over `win7_layer` using GDI+ alpha compositing (never opaque `FillRect`).
pub(crate) unsafe fn paint_win7_aero_overlay(dc: HDC, cr: RECT, _r: &ResolvedTheme) {
    if vert() {
        return;
    }
    let (h, w) = (cr.bottom.max(1), cr.right.max(1));
    let params = AeroPassParams::default();
    let mut g: *mut GpGraphics = null_mut();
    if GdipCreateFromHDC(dc, &mut g) != 0 || g.is_null() {
        return;
    }
    GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
    let to_argb = |c: i18n::style::color::Rgba8| {
        ((c.a as u32) << 24) | ((c.r as u32) << 16) | ((c.g as u32) << 8) | (c.b as u32)
    };
    let (y_out, y_in) = if at_top() { (h - 1, (h - 2).max(0)) } else { (0, 1.min(h - 1)) };
    let mut br: *mut GpSolidFill = null_mut();
    GdipCreateSolidFill(to_argb(params.bevel_outer), &mut br);
    if !br.is_null() {
        GdipFillRectangleI(g, br as *mut GpBrush, 0, y_out, w, 1);
        GdipSetSolidFillColor(br, to_argb(params.bevel_inner));
        GdipFillRectangleI(g, br as *mut GpBrush, 0, y_in, w, 1);
        // Static 54-degree diagonal glass reflection band (no parallax on WM_MOVE).
        let rad = params.static_reflection_angle_deg.to_radians();
        let dx = (h as f32 - 3.0).max(1.0) / rad.tan().max(0.2);
        let streak_w = sc(56).max(12) as f32;
        let base_x = (w / 4).max(sc(64)) as f32;
        let (y0, y1) = (2.0f32, (h - 1).max(2) as f32);
        let pts = [
            PointF { X: base_x, Y: y0 },
            PointF { X: base_x + streak_w, Y: y0 },
            PointF { X: base_x + streak_w - dx, Y: y1 },
            PointF { X: base_x - dx, Y: y1 },
        ];
        GdipSetSolidFillColor(br, 0x26FF_FFFF);
        GdipFillPolygon(g, br as *mut GpBrush, pts.as_ptr(), 4, FillModeAlternate);
        GdipDeleteBrush(br as *mut GpBrush);
    }
    GdipDeleteGraphics(g);
}

/// Paints a Windows 8 / 8.1 dark translucent taskbar surface from `extended_palette.taskbar_bg`
/// with a subtle `taskbar_btn_border` top hairline and no harsh dark outline.
pub(crate) unsafe fn paint_win8_dark_bar_bg(dc: HDC, cr: RECT, ext: &ExtendedPalette) {
    let bg = ext.taskbar_bg.to_colorref().raw();
    fill(dc, cr, bg, 0);
    if !vert() {
        let line = SrgbPremul8::from_rgba(ext.taskbar_btn_border)
            .over_opaque(ext.taskbar_bg.with_alpha(255))
            .to_colorref()
            .raw();
        let edge = if at_top() { cr.bottom - 1 } else { 0 };
        fill(dc, RECT { left: 0, top: edge, right: cr.right, bottom: edge + 1 }, line, 0);
    }
}

/// Paints the differentiated XP notification area (systray + clock) in `taskbar_systray_bg`
/// (Luna Blue `#0F8FEF -> #14A5F4`) with a crisp left separator bevel.
pub(crate) unsafe fn paint_xp_systray_bg(dc: HDC, x0: i32, x1: i32, h: i32, ext: &ExtendedPalette) {
    if x1 <= x0 || h <= 0 {
        return;
    }
    let base = ext.taskbar_systray_bg.to_colorref().raw();
    let (top_col, bot_col) = if base == rgb(0x14, 0xA5, 0xF4) {
        (rgb(0x0F, 0x8F, 0xEF), rgb(0x14, 0xA5, 0xF4))
    } else {
        (mix(base, rgb(255, 255, 255), 0.24), mix(base, 0, 0.14))
    };
    for y in 0..h {
        let t = y as f32 / (h - 1).max(1) as f32;
        let c = mix(top_col, bot_col, t);
        fill(dc, RECT { left: x0, top: y, right: x1, bottom: y + 1 }, c, 0);
    }
    let top_hi = mix(top_col, rgb(255, 255, 255), 0.28);
    let edge = if at_top() { h - 1 } else { 0 };
    fill(dc, RECT { left: x0, top: edge, right: x1, bottom: edge + 1 }, top_hi, 0);
    let sep_dark = ext.taskbar_btn_border.to_colorref().raw();
    let sep_light = mix(bot_col, rgb(255, 255, 255), 0.42);
    fill(dc, RECT { left: x0, top: 0, right: x0 + 1, bottom: h }, sep_dark, 0);
    fill(dc, RECT { left: x0 + 1, top: 0, right: x0 + 2, bottom: h }, sep_light, 0);
}

/// Pure colour stops `(top, bottom, top_bevel)` for an XP-style wide taskbar app button.
/// For Luna Blue: sunken darker active (`#1941A5`) vs bright raised inactive (`#3C81F3`).
pub(crate) fn xp_app_button_colors(
    era: Option<EraVariant>,
    tb_bg: u32,
    act: bool,
    att: bool,
    hover: f32,
    press: f32,
) -> (u32, u32, u32) {
    if att {
        return (rgb(0xF3, 0xA5, 0x4A), rgb(0xE6, 0x8B, 0x2C), rgb(0xFF, 0xD2, 0x8A));
    }
    let sunken = act || press > 0.3;
    if era == Some(EraVariant::XpLunaBlue) {
        if sunken {
            (rgb(0x13, 0x33, 0x88), rgb(0x19, 0x41, 0xA5), rgb(0x0C, 0x24, 0x6B))
        } else {
            let top = mix(rgb(0x56, 0x98, 0xFA), rgb(255, 255, 255), 0.16 * hover);
            let bot = mix(rgb(0x3C, 0x81, 0xF3), rgb(255, 255, 255), 0.14 * hover);
            (top, bot, mix(top, rgb(255, 255, 255), 0.25))
        }
    } else if sunken {
        let mid = mix(tb_bg, 0, 0.30);
        (mix(mid, 0, 0.16), mid, mix(tb_bg, 0, 0.45))
    } else {
        let mid = mix(mix(tb_bg, rgb(255, 255, 255), 0.16), rgb(255, 255, 255), 0.16 * hover);
        (mix(mid, rgb(255, 255, 255), 0.16), mix(mid, 0, 0.08), mix(mid, rgb(255, 255, 255), 0.28))
    }
}

/// Paints a single XP-style wide taskbar button (`TaskbarAppsStyle::WideTextButtons`) with a
/// soft vertical Luna gradient capsule, 2-3 DIP rounded corners, 16x16 icon, and truncated title.
#[allow(clippy::too_many_arguments)]
pub(crate) unsafe fn paint_xp_app_button(
    dc: HDC,
    r: RECT,
    title: &str,
    ic: HICON,
    act: bool,
    att: bool,
    th: f32,
    tp: f32,
    wins: &[HWND],
    show_label: bool,
) {
    let theme = i18n::style::resolved_bar();
    let tb_bg = theme.extended_palette.taskbar_bg.to_colorref().raw();
    let fg = theme.extended_palette.taskbar_fg.to_colorref().raw();
    let (top_c, bot_c, bevel_c) = xp_app_button_colors(theme.era_variant, tb_bg, act, att, th, tp);
    let h = (r.bottom - r.top).max(1);
    let rad = sc(3).min(h / 3).max(2);
    // Smooth vertical gradient clipped to subtle 2-3 DIP rounded corners.
    for row in 0..h {
        let t = row as f32 / (h - 1).max(1) as f32;
        let c = if row == 0 { bevel_c } else { mix(top_c, bot_c, t) };
        let inset = if row == 0 || row == h - 1 {
            rad.min(2)
        } else if row == 1 || row == h - 2 {
            1
        } else {
            0
        };
        let left = r.left + inset;
        let right = (r.right - inset).max(left + 1);
        fill(dc, RECT { left, top: r.top + row, right, bottom: r.top + row + 1 }, c, 0);
    }

    let mid = (r.top + r.bottom) / 2;
    let isz = sc(16).min((r.bottom - r.top - sc(4)).max(sc(12)));
    if show_label {
        let ix = r.left + sc(6);
        task_icon(dc, ic, ix, mid - isz / 2, isz, att, wins);
        let min = wins.iter().all(|&w| IsIconic(w) != 0);
        let tc = if act || att { fg } else if min { mix(fg, tb_bg, 0.32) } else { fg };
        text(dc, title, RECT { left: ix + isz + sc(5), top: r.top, right: r.right - sc(6), bottom: r.bottom }, tc, DT_LEFT);
    } else {
        let bw = r.right - r.left;
        task_icon(dc, ic, r.left + (bw - isz) / 2, mid - isz / 2, isz, att, wins);
    }
}

/// Maps the resolved bar surface and era variant to a `BackdropRequest` for `select_os_backdrop`.
pub(crate) fn backdrop_request_for(r: &ResolvedTheme) -> BackdropRequest {
    match r.bar_surface {
        BarSurfaceKind::Win7Aero => match r.era_variant {
            Some(EraVariant::Win7AeroOpaque | EraVariant::Win7AeroBasic) => BackdropRequest::None,
            _ => BackdropRequest::AeroGlass,
        },
        BarSurfaceKind::Frosted => match r.era_variant {
            Some(EraVariant::Win10FluentDark | EraVariant::Win10FluentLight) => BackdropRequest::Acrylic,
            Some(EraVariant::Win11FluentDark | EraVariant::Win11FluentLight) => BackdropRequest::Mica,
            _ => BackdropRequest::None,
        },
        _ => BackdropRequest::None,
    }
}

/// Synchronizes the OS-level backdrop (DWMWA_SYSTEMBACKDROP_TYPE / WCA_ACCENT_POLICY) for the
/// taskbar window according to `resolved_bar()` and `effective_tier()`.
pub(crate) unsafe fn sync_bar_os_backdrop(hwnd: HWND) {
    let r = i18n::style::resolved_bar();
    let req = backdrop_request_for(&r);
    let ctx = system_theme_context();
    let allow_hc_override = i18n::style::user_overrides()
        .a11y_media.as_ref().and_then(|a| a.hc_override_system).unwrap_or(false);
    let tier = effective_tier(&ctx, r.material_tier, false, allow_hc_override);
    let fallback = r.extended_palette.taskbar_bg.to_colorref();
    let build = win_build_number();
    let action = select_os_backdrop(build, req, tier, false, false, fallback);
    let _ = apply_os_backdrop(hwnd as isize, action);
}

fn win_build_number() -> u32 {
    static BUILD: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *BUILD.get_or_init(|| {
        winrust_common::reg::get_text(r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion", "CurrentBuildNumber")
            .and_then(|s| s.trim().parse::<u32>().ok())
            .unwrap_or(22621)
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use i18n::style::{Style, UserOverrides, resolve};

    #[test]
    fn differentiated_systray_is_active_for_xp_variants_and_off_for_win98_and_hc() {
        let empty = UserOverrides::default();
        let xp = resolve(Style::WinXpClassic, &empty, &empty, true);
        assert!(has_differentiated_systray(&xp));

        let win98 = resolve(Style::Win98, &empty, &empty, true);
        assert!(!has_differentiated_systray(&win98));

        let norm = resolve(Style::Normal, &empty, &empty, true);
        assert!(!has_differentiated_systray(&norm));

        let hc_ov = UserOverrides {
            era_variant: Some(EraVariant::Win11HcNightSky),
            taskbar_apps_style: Some(TaskbarAppsStyle::WideTextButtons),
            ..Default::default()
        };
        assert!(!has_differentiated_systray(&resolve(Style::Win11Classic, &empty, &hc_ov, true)));
    }

    #[test]
    fn xp_luna_app_button_colors_distinguish_sunken_active_from_bright_inactive() {
        let tb_bg = rgb(0x24, 0x5D, 0xDA);
        let (act_top, act_bot, _) = xp_app_button_colors(Some(EraVariant::XpLunaBlue), tb_bg, true, false, 0.0, 0.0);
        let (rest_top, rest_bot, _) = xp_app_button_colors(Some(EraVariant::XpLunaBlue), tb_bg, false, false, 0.0, 0.0);
        assert_eq!(act_bot, rgb(0x19, 0x41, 0xA5));
        assert_eq!(rest_bot, rgb(0x3C, 0x81, 0xF3));
        assert_ne!(act_top, rest_top);
    }

    #[test]
    fn backdrop_request_routes_win7_aero_win10_acrylic_and_win11_mica() {
        let empty = UserOverrides::default();
        assert_eq!(backdrop_request_for(&resolve(Style::Win7Classic, &empty, &empty, true)), BackdropRequest::AeroGlass);
        let opaque_ov = UserOverrides { era_variant: Some(EraVariant::Win7AeroOpaque), ..Default::default() };
        assert_eq!(backdrop_request_for(&resolve(Style::Win7Classic, &empty, &opaque_ov, true)), BackdropRequest::None);
        assert_eq!(backdrop_request_for(&resolve(Style::Win10Classic, &empty, &empty, true)), BackdropRequest::Acrylic);
        assert_eq!(backdrop_request_for(&resolve(Style::Win11Classic, &empty, &empty, true)), BackdropRequest::Mica);
        assert_eq!(backdrop_request_for(&resolve(Style::WinXpClassic, &empty, &empty, true)), BackdropRequest::None);
    }

    #[test]
    fn layered_bar_backdrop_enables_real_blur_for_win7_aero_and_respects_fallbacks() {
        let empty = UserOverrides::default();
        let w7c = resolve(Style::Win7Classic, &empty, &empty, true);
        let w7 = resolve(Style::Win7, &empty, &empty, true);
        // Translucent Win7Classic & Win7 on Tier2 enable WCA ACCENT_ENABLE_BLURBEHIND (works with ULW on Win10 & Win11).
        assert_eq!(select_layered_bar_backdrop(&w7c, MaterialTier::Tier2GpuHw, 156), OsBackdropAction::Win10AccentBlurBehind);
        assert_eq!(select_layered_bar_backdrop(&w7, MaterialTier::Tier2GpuHw, 156), OsBackdropAction::Win10AccentBlurBehind);
        // Fully opaque (OpaqueMaximized or bar_opacity=100) clears OS blur.
        assert_eq!(select_layered_bar_backdrop(&w7c, MaterialTier::Tier2GpuHw, 255), OsBackdropAction::Clear);
        // Degraded tiers (transparency off / RDP / battery saver / High Contrast) clear OS blur and fall back opaque.
        for tier in [MaterialTier::Tier1OpaqueGdi, MaterialTier::Tier0HighContrast] {
            assert_eq!(select_layered_bar_backdrop(&w7c, tier, 156), OsBackdropAction::Clear);
            assert_eq!(i18n::style::bar_alpha_with_transparency(&w7c, tier, 0, false), 255);
            // Explicit UserOverrides.bar_opacity is preserved even on Tier1.
            let ov80 = UserOverrides { bar_opacity: Some(80), ..Default::default() };
            let w7_op = resolve(Style::Win7Classic, &empty, &ov80, true);
            assert_eq!(i18n::style::bar_alpha_with_transparency(&w7_op, tier, 0, true), 164);
        }
        assert_eq!(i18n::style::bar_alpha_with_transparency(&w7c, MaterialTier::Tier2GpuHw, 0, false), 156);
        // Win7AeroOpaque / Win7AeroBasic and non-Aero styles clear blur.
        for variant in [EraVariant::Win7AeroOpaque, EraVariant::Win7AeroBasic] {
            let ov = UserOverrides { era_variant: Some(variant), ..Default::default() };
            let r = resolve(Style::Win7Classic, &empty, &ov, true);
            assert_eq!(select_layered_bar_backdrop(&r, MaterialTier::Tier2GpuHw, 156), OsBackdropAction::Clear);
        }
        assert_eq!(
            select_layered_bar_backdrop(&resolve(Style::WinXpClassic, &empty, &empty, true), MaterialTier::Tier2GpuHw, 156),
            OsBackdropAction::Clear
        );
    }
}
