//! Live Windows theme signals: ColorPrevalence (Personalize + DWM), 8-tone `AccentPalette`,
//! `AccentColorInactive`, and DPI-96 `NONCLIENTMETRICS` in logical DIPs.

use super::color::ColorRef;
use super::windows_accent::{AccentPalette8, read_accent_color_inactive, read_accent_palette};
use windows_sys::Win32::UI::{
    HiDpi::SystemParametersInfoForDpi,
    WindowsAndMessaging::{NONCLIENTMETRICSW, SPI_GETNONCLIENTMETRICS},
};

const PERSONALIZE_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Themes\Personalize";
const DWM_KEY: &str = r"HKCU\Software\Microsoft\Windows\DWM";
const REFERENCE_DPI: u32 = 96;

/// Logical (96-DPI) non-client metrics extracted from `NONCLIENTMETRICSW`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct NonClientMetricsDip {
    pub border_width: i32,
    pub scroll_width: i32,
    pub scroll_height: i32,
    pub caption_height: i32,
    pub menu_height: i32,
    pub caption_font_height: i32,
    pub message_font_height: i32,
}

impl NonClientMetricsDip {
    /// Extracts pure logical DIP metrics from a `NONCLIENTMETRICSW` queried at 96 DPI.
    pub const fn from_raw(m: &NONCLIENTMETRICSW) -> Self {
        Self {
            border_width: m.iBorderWidth,
            scroll_width: m.iScrollWidth,
            scroll_height: m.iScrollHeight,
            caption_height: m.iCaptionHeight,
            menu_height: m.iMenuHeight,
            caption_font_height: m.lfCaptionFont.lfHeight.abs(),
            message_font_height: m.lfMessageFont.lfHeight.abs(),
        }
    }

    /// Queries Windows `SPI_GETNONCLIENTMETRICS` strictly at `dpi = 96` so metrics remain
    /// scale-independent DIPs and never contaminate secondary monitors.
    pub fn read_live_96() -> Option<Self> {
        let mut ncm: NONCLIENTMETRICSW = unsafe { std::mem::zeroed() };
        ncm.cbSize = size_of::<NONCLIENTMETRICSW>() as u32;
        let ok = unsafe {
            SystemParametersInfoForDpi(
                SPI_GETNONCLIENTMETRICS,
                ncm.cbSize,
                (&raw mut ncm).cast(),
                0,
                REFERENCE_DPI,
            )
        };
        (ok != 0).then(|| Self::from_raw(&ncm))
    }
}

/// Snapshot of Windows accent, prevalence, and 96-DPI non-client metric signals.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct SystemThemeSignals {
    /// `HKCU\...\Themes\Personalize\ColorPrevalence == 1` (accent on Start & taskbar).
    pub color_prevalence_shell: bool,
    /// `HKCU\...\DWM\ColorPrevalence == 1` (accent on title bars & window borders).
    pub color_prevalence_titlebar: bool,
    /// 8-tone `Explorer\Accent\AccentPalette` (or luminance-derived fallback).
    pub accent_palette: Option<AccentPalette8>,
    /// `HKCU\...\DWM\AccentColorInactive` converted from ABGR to `ColorRef`.
    pub accent_color_inactive: Option<ColorRef>,
    /// 96-DPI logical `NONCLIENTMETRICS` (never scaled by primary monitor DPI).
    pub non_client_metrics_96: Option<NonClientMetricsDip>,
}

impl SystemThemeSignals {
    /// Reads all signals live from Windows registry and Win32 APIs (never hold a lock when calling).
    pub fn read_live() -> Self {
        let color_prevalence_shell = crate::reg::get_dword(PERSONALIZE_KEY, "ColorPrevalence") == Some(1);
        let color_prevalence_titlebar = crate::reg::get_dword(DWM_KEY, "ColorPrevalence") == Some(1);
        let accent_palette = read_accent_palette();
        let accent_color_inactive = read_accent_color_inactive();
        let non_client_metrics_96 = NonClientMetricsDip::read_live_96();
        Self {
            color_prevalence_shell,
            color_prevalence_titlebar,
            accent_palette,
            accent_color_inactive,
            non_client_metrics_96,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::style::windows_accent::{abgr_to_colorref, parse_accent_palette_bytes};

    #[test]
    fn accent_palette_parses_32_byte_binary_and_falls_back_on_invalid_len() {
        let mut raw = [0u8; 32];
        for i in 0..8usize {
            raw[i * 4] = (i as u8) * 20 + 10;
            raw[i * 4 + 1] = (i as u8) * 15 + 30;
            raw[i * 4 + 2] = (i as u8) * 10 + 50;
            raw[i * 4 + 3] = 0;
        }
        let parsed = parse_accent_palette_bytes(&raw, None).expect("32-byte palette");
        assert_eq!(parsed.tones[0], ColorRef::from_rgb(10, 30, 50));
        assert_eq!(parsed.accent(), ColorRef::from_rgb(70, 75, 80));
        assert_eq!(parsed.tones[6], ColorRef::from_rgb(130, 120, 110));

        // Invalid length without fallback returns None.
        assert!(parse_accent_palette_bytes(&raw[..16], None).is_none());
        // Invalid length with fallback derives 8 luminance-ordered tones.
        let base = ColorRef::from_rgb(0, 120, 212);
        let fb = parse_accent_palette_bytes(&raw[..12], Some(base)).expect("fallback palette");
        assert_eq!(fb.accent(), base);
        assert_ne!(fb.tones[0], base);
        assert_ne!(fb.tones[6], base);
    }

    #[test]
    fn abgr_to_colorref_strips_alpha_and_rejects_zero() {
        // ABGR 0xFF_CC_88_22 -> R=0x22, G=0x88, B=0xCC -> COLORREF 0x00_CC_88_22
        assert_eq!(abgr_to_colorref(0xFFCC_8822), Some(ColorRef::from_rgb(0x22, 0x88, 0xCC)));
        assert_eq!(abgr_to_colorref(0x0000_0000), None);
        assert_eq!(abgr_to_colorref(0xFF00_0000), None);
    }

    #[test]
    fn non_client_metrics_from_raw_uses_positive_font_heights() {
        let mut raw: NONCLIENTMETRICSW = unsafe { std::mem::zeroed() };
        raw.iBorderWidth = 1;
        raw.iScrollWidth = 17;
        raw.iScrollHeight = 17;
        raw.iCaptionHeight = 22;
        raw.iMenuHeight = 19;
        raw.lfCaptionFont.lfHeight = -12;
        raw.lfMessageFont.lfHeight = -14;
        let dip = NonClientMetricsDip::from_raw(&raw);
        assert_eq!(dip.border_width, 1);
        assert_eq!(dip.scroll_width, 17);
        assert_eq!(dip.caption_height, 22);
        assert_eq!(dip.caption_font_height, 12);
        assert_eq!(dip.message_font_height, 14);
    }
}
