//! Windows DWM accent color sync for the Windows 11 light and dark styles.
use super::{mix, now_ms, rgb};
use std::sync::atomic::{AtomicU32, AtomicU64, Ordering::Relaxed};

const DWM_KEY: &str = r"HKCU\Software\Microsoft\Windows\DWM";
const MISSING: u32 = 0;

static RAW: AtomicU32 = AtomicU32::new(MISSING);
static AT: AtomicU64 = AtomicU64::new(0);

fn read_dwm_accent() -> u32 {
    crate::reg::get_dword(DWM_KEY, "AccentColor").unwrap_or(MISSING)
}

fn cached_raw() -> u32 {
    let now = now_ms();
    let prev = AT.load(Relaxed);
    if prev != 0 && now.saturating_sub(prev) < 2_000 {
        return RAW.load(Relaxed);
    }
    let val = read_dwm_accent();
    RAW.store(val, Relaxed);
    AT.store(now.max(1), Relaxed);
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
    AT.store(now_ms().max(1), Relaxed);
    RAW.swap(val, Relaxed) != val
}

pub(super) fn invalidate() {
    AT.store(0, Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_abgr_and_preserves_midtone_accents() {
        // Windows default blue RGB(0, 120, 212) -> ABGR 0xFFD47800
        let abgr = 0xFF00_0000 | (212 << 16) | (120 << 8);
        assert_eq!(accent_for(Some(abgr), true), Some(rgb(0, 120, 212)));
        assert_eq!(accent_for(Some(abgr), false), Some(rgb(0, 120, 212)));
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
