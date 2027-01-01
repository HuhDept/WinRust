//! Windows DWM accent color sync for the Windows 11 light and dark styles.
use super::{mix, now_ms, rgb};
use std::sync::Mutex;

const DWM_KEY: &str = r"HKCU\Software\Microsoft\Windows\DWM";
const MISSING: u32 = 0;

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
