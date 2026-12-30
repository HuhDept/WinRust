//! Chrome Lite (Red-Team M6): native OS window frame enhanced with DWM attributes
//! `19`/`20`, `33`, `34`, `35`, and `36` for hybrid apps with Win32 child HWNDs.

use super::nc_frame::{apply_top_rounded_rgn, needs_top_rounded_rgn};
use crate::{
    style::{CornerMode, ResolvedTheme, color::ColorRef, set_dark_title_bar},
    ui_metrics::DpiSnap,
};
use windows_sys::Win32::{
    Foundation::{HWND, RECT},
    Graphics::Dwm::DwmSetWindowAttribute,
    UI::{HiDpi::GetDpiForWindow, WindowsAndMessaging::{GetWindowRect, IsZoomed}},
};

const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
const DWMWA_BORDER_COLOR: u32 = 34;
const DWMWA_CAPTION_COLOR: u32 = 35;
const DWMWA_TEXT_COLOR: u32 = 36;

/// `DWMWCP_DONOTROUND` (Win11 SDK).
pub const DWMWCP_DONOTROUND: u32 = 1;
/// `DWMWCP_ROUND` (Win11 SDK).
pub const DWMWCP_ROUND: u32 = 2;

/// Pure DWM attribute payload derived from a `ResolvedTheme` for Chrome Lite windows.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ChromeLiteAttrs {
    pub dark_mode: bool,
    pub corner_preference: u32,
    pub border_color: ColorRef,
    pub caption_color: ColorRef,
    pub text_color: ColorRef,
}

/// Computes the DWM Chrome Lite attributes for `theme` without touching Win32.
pub fn chrome_lite_attrs(theme: &ResolvedTheme) -> ChromeLiteAttrs {
    let corner_preference = if needs_top_rounded_rgn(&theme.geometry, false) {
        DWMWCP_DONOTROUND
    } else {
        match theme.corners {
            CornerMode::Square => DWMWCP_DONOTROUND,
            CornerMode::Round => DWMWCP_ROUND,
        }
    };
    ChromeLiteAttrs {
        dark_mode: !theme.light,
        corner_preference,
        border_color: theme.extended_palette.stroke_secondary.to_colorref(),
        caption_color: theme.extended_palette.titlebar_active_bg.to_colorref(),
        text_color: theme.extended_palette.titlebar_active_fg.to_colorref(),
    }
}

/// Applies or clears asymmetric XP top-only rounded corners (`SetWindowRgn`) for a Chrome Lite window.
pub fn sync_chrome_lite_rgn(hwnd: isize, theme: &ResolvedTheme) {
    let raw = hwnd as HWND;
    if raw.is_null() {
        return;
    }
    let maximized = unsafe { IsZoomed(raw) != 0 };
    let mut rc = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    if unsafe { GetWindowRect(raw, &mut rc) } == 0 {
        return;
    }
    let dpi = match unsafe { GetDpiForWindow(raw) } {
        0 => 96,
        d => d,
    };
    let top_r = if needs_top_rounded_rgn(&theme.geometry, maximized) {
        DpiSnap::dip_to_px(theme.geometry.window_radius_top_dip as f32, dpi)
    } else {
        0
    };
    apply_top_rounded_rgn(hwnd, rc.right - rc.left, rc.bottom - rc.top, top_r, maximized);
}

/// Applies Chrome Lite (native OS frame + DWM attributes 19/20, 33, 34, 35, 36 + XP top-rounded region) to `hwnd`.
///
/// Silently tolerates `E_INVALIDARG` on Windows 10 1809–22H2 where Win11 attributes 33–36
/// are unsupported.
pub fn apply_chrome_lite(hwnd: isize, theme: &ResolvedTheme) {
    let attrs = chrome_lite_attrs(theme);
    apply_chrome_lite_attrs(hwnd, &attrs);
    sync_chrome_lite_rgn(hwnd, theme);
}

/// Applies explicit `ChromeLiteAttrs` to `hwnd`, tolerating unsupported Win11 DWM attributes.
pub fn apply_chrome_lite_attrs(hwnd: isize, attrs: &ChromeLiteAttrs) {
    let hwnd = hwnd as HWND;
    if hwnd.is_null() {
        return;
    }
    // DWM 19 (Win10 1809–1909) or 20 (Win10 2004+ / Win11)
    set_dark_title_bar(hwnd, attrs.dark_mode);
    let pairs = [
        (DWMWA_WINDOW_CORNER_PREFERENCE, attrs.corner_preference),
        (DWMWA_BORDER_COLOR, attrs.border_color.raw()),
        (DWMWA_CAPTION_COLOR, attrs.caption_color.raw()),
        (DWMWA_TEXT_COLOR, attrs.text_color.raw()),
    ];
    for (attr, val) in pairs {
        unsafe {
            // Win10 1809–22H2 returns E_INVALIDARG for attrs 33..=36; ignore silently.
            let _ = DwmSetWindowAttribute(hwnd, attr, (&raw const val).cast(), size_of::<u32>() as u32);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::style::{Style, UserOverrides, resolve};

    #[test]
    fn chrome_lite_attrs_map_theme_corners_and_palette_colors() {
        let empty = UserOverrides::default();
        let round_dark = resolve(
            Style::Normal,
            &empty,
            &UserOverrides { corners: Some(CornerMode::Round), light: Some(false), ..Default::default() },
            true,
        );
        let a = chrome_lite_attrs(&round_dark);
        assert!(a.dark_mode);
        assert_eq!(a.corner_preference, DWMWCP_ROUND);
        assert_eq!(a.border_color, round_dark.extended_palette.stroke_secondary.to_colorref());
        assert_eq!(a.caption_color, round_dark.extended_palette.titlebar_active_bg.to_colorref());
        assert_eq!(a.text_color, round_dark.extended_palette.titlebar_active_fg.to_colorref());

        let square_light = resolve(
            Style::Normal,
            &empty,
            &UserOverrides { corners: Some(CornerMode::Square), light: Some(true), ..Default::default() },
            true,
        );
        let b = chrome_lite_attrs(&square_light);
        assert!(!b.dark_mode);
        assert_eq!(b.corner_preference, DWMWCP_DONOTROUND);

        // Null HWND is a safe no-op.
        apply_chrome_lite(0, &round_dark);
    }
}
