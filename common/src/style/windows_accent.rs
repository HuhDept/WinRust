//! Windows DWM accent color sync for the Windows 11 light and dark styles.
use super::{color::ColorRef, mix, now_ms, rgb};
use std::sync::Mutex;
use windows_sys::Win32::System::Registry::REG_BINARY;

const DWM_KEY: &str = r"HKCU\Software\Microsoft\Windows\DWM";
const ACCENT_KEY: &str = r"HKCU\Software\Microsoft\Windows\CurrentVersion\Explorer\Accent";
const MISSING: u32 = 0;

/// Windows 8-tone `Explorer\Accent\AccentPalette`:
/// `[Light3, Light2, Light1, Accent, Dark1, Dark2, Dark3, Reserved]`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct AccentPalette8 {
    pub tones: [ColorRef; 8],
}

impl AccentPalette8 {
    /// Primary accent tone (slot 3).
    #[inline]
    pub const fn accent(self) -> ColorRef {
        self.tones[3]
    }
}

/// Converts a DWM ABGR DWORD (`0xAABBGGRR`) to a `ColorRef` (`0x00BBGGRR`), returning `None` if RGB is 0.
pub fn abgr_to_colorref(abgr: u32) -> Option<ColorRef> {
    let rgb24 = abgr & 0x00FF_FFFF;
    (rgb24 != 0).then(|| ColorRef::from_raw(rgb24))
}

/// Synthesizes an 8-tone luminance ramp around `base` when `AccentPalette` is absent or malformed.
pub fn fallback_accent_palette(base: ColorRef) -> AccentPalette8 {
    let b = base.raw();
    let white = rgb(255, 255, 255);
    let black = rgb(0, 0, 0);
    AccentPalette8 {
        tones: [
            ColorRef::from_raw(mix(b, white, 0.62)),
            ColorRef::from_raw(mix(b, white, 0.42)),
            ColorRef::from_raw(mix(b, white, 0.22)),
            base,
            ColorRef::from_raw(mix(b, black, 0.20)),
            ColorRef::from_raw(mix(b, black, 0.40)),
            ColorRef::from_raw(mix(b, black, 0.60)),
            ColorRef::from_raw(0),
        ],
    }
}

/// Parses the 32-byte `AccentPalette` binary (`8 × [R, G, B, 0]`).
/// Falls back to a luminance-derived 8-tone ramp when `bytes.len() != 32` and `fallback_base` is provided.
pub fn parse_accent_palette_bytes(bytes: &[u8], fallback_base: Option<ColorRef>) -> Option<AccentPalette8> {
    if bytes.len() != 32 {
        return fallback_base.map(fallback_accent_palette);
    }
    let mut tones = [ColorRef::from_raw(0); 8];
    for (i, chunk) in bytes.chunks_exact(4).enumerate() {
        tones[i] = ColorRef::from_rgb(chunk[0], chunk[1], chunk[2]);
    }
    Some(AccentPalette8 { tones })
}

/// Reads `HKCU\...\Explorer\Accent\AccentPalette` (32-byte `REG_BINARY`), falling back to DWM `AccentColor`.
pub fn read_accent_palette() -> Option<AccentPalette8> {
    let fallback_base = crate::reg::get_dword(DWM_KEY, "AccentColor").and_then(abgr_to_colorref);
    match crate::reg::raw(ACCENT_KEY, Some("AccentPalette")) {
        Some((ty, bytes)) if ty == REG_BINARY => parse_accent_palette_bytes(&bytes, fallback_base),
        _ => fallback_base.map(fallback_accent_palette),
    }
}

/// Reads `HKCU\Software\Microsoft\Windows\DWM\AccentColorInactive` (ABGR) as a `ColorRef`.
pub fn read_accent_color_inactive() -> Option<ColorRef> {
    crate::reg::get_dword(DWM_KEY, "AccentColorInactive").and_then(abgr_to_colorref)
}

static CACHE: Mutex<(u32, u64)> = Mutex::new((MISSING, 0));

fn read_dwm_accent() -> u32 {
    crate::reg::get_dword(DWM_KEY, "AccentColor").unwrap_or(MISSING)
}

fn cached_raw() -> u32 {
    let now = now_ms();
    let mut c = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    if c.1 != 0 && now.saturating_sub(c.1) < 2_000 {
        return c.0;
    }
    let val = read_dwm_accent();
    *c = (val, now.max(1));
    val
}

/// Maps a DWM `AccentColor` DWORD (`0xAABBGGRR`) to a legible GDI `COLORREF` (`0x00BBGGRR`)
/// for Windows 11 light or dark surfaces. Returns `None` when absent or black/zero.
pub(super) fn accent_for(abgr: Option<u32>, light: bool) -> Option<u32> {
    let v = abgr.filter(|&v| v & 0x00FF_FFFF != 0)?;
    let (r, g, b) = ((v & 0xFF) as u8, ((v >> 8) & 0xFF) as u8, ((v >> 16) & 0xFF) as u8);
    let c = rgb(r, g, b);
    let lum = r as u32 * 299 + g as u32 * 587 + b as u32 * 114;
    if !light && lum < 95_000 {
        let t = ((95_000 - lum) as f32 / 160_000.0).clamp(0.15, 0.55);
        Some(mix(c, rgb(255, 255, 255), t))
    } else if light && lum > 175_000 {
        let t = ((lum - 175_000) as f32 / 160_000.0).clamp(0.15, 0.50);
        Some(mix(c, rgb(0, 0, 0), t))
    } else {
        Some(c)
    }
}

/// Current Windows accent color adjusted for Win11 light or dark mode, or `None` when unavailable.
pub(super) fn current(light: bool) -> Option<u32> {
    let raw = cached_raw();
    accent_for((raw != MISSING).then_some(raw), light)
}

/// Re-reads the Windows DWM accent color immediately; returns whether the raw value changed.
pub(super) fn refresh() -> bool {
    let val = read_dwm_accent();
    let mut c = CACHE.lock().unwrap_or_else(|e| e.into_inner());
    let changed = c.0 != val;
    *c = (val, now_ms().max(1));
    changed
}

pub(super) fn invalidate() {
    CACHE.lock().unwrap_or_else(|e| e.into_inner()).1 = 0;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_abgr_and_preserves_midtone_accents() {
        // Midtone blue RGB(30, 140, 210) -> ABGR 0xFFD28C1E (lum 115_090, kept verbatim in both modes)
        let mid = 0xFF00_0000 | (210 << 16) | (140 << 8) | 30;
        assert_eq!(accent_for(Some(mid), true), Some(rgb(30, 140, 210)));
        assert_eq!(accent_for(Some(mid), false), Some(rgb(30, 140, 210)));
        // Windows default blue RGB(0, 120, 212) is preserved in light mode and lifted slightly for dark surfaces.
        let win_blue = 0xFF00_0000 | (212 << 16) | (120 << 8);
        assert_eq!(accent_for(Some(win_blue), true), Some(rgb(0, 120, 212)));
        let win_blue_dark = accent_for(Some(win_blue), false).unwrap();
        assert!(((win_blue_dark >> 8) & 0xFF) > 120);
        assert_eq!(accent_for(None, true), None);
        assert_eq!(accent_for(Some(0), false), None);
        assert_eq!(accent_for(Some(0xFF00_0000), false), None);
    }

    #[test]
    fn lifts_dark_accents_on_dark_mode_and_darkens_pale_accents_on_light_mode() {
        // Very dark navy RGB(10, 20, 90)
        let dark_abgr = 0xFF00_0000 | (90 << 16) | (20 << 8) | 10;
        let on_dark = accent_for(Some(dark_abgr), false).unwrap();
        assert!((on_dark & 0xFF) > 10 && ((on_dark >> 16) & 0xFF) > 90);
        assert_eq!(accent_for(Some(dark_abgr), true), Some(rgb(10, 20, 90)));

        // Very pale yellow RGB(245, 240, 180)
        let pale_abgr = 0xFF00_0000 | (180 << 16) | (240 << 8) | 245;
        let on_light = accent_for(Some(pale_abgr), true).unwrap();
        assert!((on_light & 0xFF) < 245 && ((on_light >> 8) & 0xFF) < 240);
        assert_eq!(accent_for(Some(pale_abgr), false), Some(rgb(245, 240, 180)));
    }
}
