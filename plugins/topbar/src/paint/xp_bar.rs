//! Era-aware taskbar surfaces, XP wide text app buttons, differentiated XP systray,
//! and OS backdrop integration via `winrust_common::materials`.

use super::*;
use i18n::materials::{
    AeroPassParams, BackdropRequest, LunaGradientParams, LunaVariant, apply_os_backdrop,
    sample_vertical_srgb, select_os_backdrop,
};
use i18n::style::{
    BarSurfaceKind, EraVariant, ExtendedPalette, ResolvedTheme, StartLogoKind, TaskbarAppsStyle,
    color::SrgbPremul8,
    sys_ctx::{effective_tier, system_theme_context},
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

/// Paints the Win7 Aero Glass double 1 px bevel and static 54-degree diagonal reflection streak
/// over `win7_layer` using `AeroPassParams`.
pub(crate) unsafe fn paint_win7_aero_overlay(dc: HDC, cr: RECT, r: &ResolvedTheme) {
    if vert() {
        return;
    }
    let params = AeroPassParams::default();
    let base = r.extended_palette.taskbar_bg.with_alpha(255);
    let outer = SrgbPremul8::from_rgba(params.bevel_outer).over_opaque(base).to_colorref().raw();
    let inner = SrgbPremul8::from_rgba(params.bevel_inner).over_opaque(base).to_colorref().raw();
    let (h, w) = (cr.bottom.max(1), cr.right.max(1));
    let (y_out, y_in) = if at_top() { (h - 1, (h - 2).max(0)) } else { (0, 1.min(h - 1)) };
    fill(dc, RECT { left: 0, top: y_out, right: w, bottom: y_out + 1 }, outer, 0);
    fill(dc, RECT { left: 0, top: y_in, right: w, bottom: y_in + 1 }, inner, 0);
    // Static 54-degree diagonal glass reflection band (no parallax on WM_MOVE).
    let rad = params.static_reflection_angle_deg.to_radians();
    let dx_per_y = 1.0 / rad.tan().max(0.2);
    let streak_w = sc(56).max(12);
    let base_x = (w / 4).max(sc(64));
    let glint = mix(base.to_colorref().raw(), rgb(255, 255, 255), 0.14);
    for y in 2..(h - 1).max(2) {
        let sx = base_x - (y as f32 * dx_per_y).round() as i32;
        if sx + streak_w > 0 && sx < w {
            fill(dc, RECT { left: sx.max(0), top: y, right: (sx + streak_w).min(w), bottom: y + 1 }, glint, 0);
        }
    }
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
/// with a crisp left separator bevel.
pub(crate) unsafe fn paint_xp_systray_bg(dc: HDC, x0: i32, x1: i32, h: i32, ext: &ExtendedPalette) {
    if x1 <= x0 || h <= 0 {
        return;
    }
    let base = ext.taskbar_systray_bg.to_colorref().raw();
    let top_hi = mix(base, rgb(255, 255, 255), 0.30);
    let bot_lo = mix(base, 0, 0.18);
    for y in 0..h {
        let t = y as f32 / (h - 1).max(1) as f32;
        let c = if t < 0.16 { mix(top_hi, base, t / 0.16) } else { mix(base, bot_lo, (t - 0.16) / 0.84) };
        fill(dc, RECT { left: x0, top: y, right: x1, bottom: y + 1 }, c, 0);
    }
    let sep_dark = ext.taskbar_btn_border.to_colorref().raw();
    let sep_light = mix(base, rgb(255, 255, 255), 0.42);
    fill(dc, RECT { left: x0, top: 0, right: x0 + 1, bottom: h }, sep_dark, 0);
    fill(dc, RECT { left: x0 + 1, top: 0, right: x0 + 2, bottom: h }, sep_light, 0);
}

/// Paints a single XP-style wide taskbar button (`TaskbarAppsStyle::WideTextButtons`) with a
/// Luna gradient capsule derived from `extended_palette.taskbar_bg`, 16x16 icon, and truncated title.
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
    let border = theme.extended_palette.taskbar_btn_border.to_colorref().raw();
    let fg = theme.extended_palette.taskbar_fg.to_colorref().raw();
    let rad = sc(3);
    let body = if att {
        rgb(0xE6, 0x8B, 0x2C)
    } else if act || tp > 0.3 {
        mix(tb_bg, 0, 0.28)
    } else {
        mix(mix(tb_bg, rgb(255, 255, 255), 0.14), rgb(255, 255, 255), 0.18 * th)
    };
    fill(dc, r, body, rad);
    // Top highlight on raised rest/hover; dark top inner edge when sunken active.
    let edge_c = if act || tp > 0.3 { mix(border, 0, 0.30) } else { mix(body, rgb(255, 255, 255), 0.28) };
    fill(dc, RECT { left: r.left + 1, top: r.top, right: r.right - 1, bottom: r.top + 1 }, edge_c, 0);
    fill(dc, RECT { left: r.left + 1, top: r.bottom - 1, right: r.right - 1, bottom: r.bottom }, border, 0);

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
    let tier = effective_tier(&ctx, r.material_tier, false, false);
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
    fn backdrop_request_routes_win7_aero_win10_acrylic_and_win11_mica() {
        let empty = UserOverrides::default();
        assert_eq!(backdrop_request_for(&resolve(Style::Win7Classic, &empty, &empty, true)), BackdropRequest::AeroGlass);
        let opaque_ov = UserOverrides { era_variant: Some(EraVariant::Win7AeroOpaque), ..Default::default() };
        assert_eq!(backdrop_request_for(&resolve(Style::Win7Classic, &empty, &opaque_ov, true)), BackdropRequest::None);
        assert_eq!(backdrop_request_for(&resolve(Style::Win10Classic, &empty, &empty, true)), BackdropRequest::Acrylic);
        assert_eq!(backdrop_request_for(&resolve(Style::Win11Classic, &empty, &empty, true)), BackdropRequest::Mica);
        assert_eq!(backdrop_request_for(&resolve(Style::WinXpClassic, &empty, &empty, true)), BackdropRequest::None);
    }
}
