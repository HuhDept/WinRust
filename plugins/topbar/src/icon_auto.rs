//! Auto sizes for app and tray icons from the monitor's resolution and display scale, kept free of Windows calls so
//! it can be tested on any host.
//!
//! The monitor size is divided by the display scale first, so a 4K screen at 200% is treated as a 1080p desktop, not
//! grown twice. The shorter side is used, so portrait and ultrawide monitors follow the same table. A 1920x1080
//! logical desktop is the baseline; larger logical screens grow the icons up to the largest sizes the bar layout
//! supports.

/// Shorter side of the baseline 1920x1080 desktop.
const BASE_SHORT: f32 = 1080.0;
/// Cap on the auto growth factor: larger screens use the largest offered sizes.
const MAX_GROWTH: f32 = 1.5;
/// The fixed tray icon sizes settings offer; Auto snaps to one of these.
pub(crate) const TRAY_SIZES: [i32; 4] = [16, 18, 20, 22];

/// Growth factor for a monitor of `width_px` x `height_px` physical pixels at display `scale`. The size is divided by
/// the scale first: a 4K screen at 200% is a 1080p logical screen and keeps the baseline size, while the same 4K at
/// 100% is about 1.41x and 8K scales through 200, 300 and 400 percent the same way. Invalid or tiny sizes stay at 1.0.
pub(crate) fn growth(width_px: i32, height_px: i32, scale: f32) -> f32 {
    let scale = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
    let short = width_px.min(height_px) as f32 / scale;
    if short <= 0.0 {
        return 1.0;
    }
    (short / BASE_SHORT).sqrt().clamp(1.0, MAX_GROWTH)
}

fn snap(target: f32, sizes: &[i32]) -> i32 {
    let target = target.round() as i32;
    sizes.iter().copied().min_by_key(|&s| (s - target).abs()).unwrap_or(target)
}

/// Auto app icon size in logical px for `bar_size` on a monitor of `width_px` x `height_px` physical pixels at
/// `scale`. The screen growth snaps to the offered app-icon sizes, so smaller bars stay smaller than normal and
/// large bars stay at the top size.
pub(crate) fn app_px(bar_size: u8, width_px: i32, height_px: i32, scale: f32) -> i32 {
    let base = [16.0, 24.0, 32.0, 16.0][bar_size as usize % 4];
    let sizes = crate::APP_ICON_SIZES.map(|v| v as i32);
    snap(base * growth(width_px, height_px, scale), &sizes)
}

/// Auto tray icon size in logical px for a monitor of `width_px` x `height_px` physical pixels at `scale`.
pub(crate) fn tray_px(width_px: i32, height_px: i32, scale: f32) -> i32 {
    snap(16.0 * growth(width_px, height_px, scale), &TRAY_SIZES)
}

/// Auto labeled-button icon cap in logical px; the title beside it costs room, so it starts below the compact size.
pub(crate) fn labeled_px(width_px: i32, height_px: i32, scale: f32, win7: bool) -> i32 {
    let base = if win7 { 18.0 } else { 20.0 };
    ((base * growth(width_px, height_px, scale)).round() as i32).clamp(16, 32)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn growth_tracks_logical_resolution_and_handles_8k() {
        assert_eq!(growth(1024, 768, 1.0), 1.0); // 4:3 desktop, never shrinks
        assert_eq!(growth(1920, 1080, 1.0), 1.0);
        assert!((growth(2560, 1440, 1.0) - 1.1547).abs() < 0.001);
        assert!((growth(3840, 2160, 1.0) - std::f32::consts::SQRT_2).abs() < 0.001);
        assert_eq!(growth(7680, 4320, 1.0), MAX_GROWTH);
        assert_eq!(growth(5120, 2880, 1.0), MAX_GROWTH);
        // The display scale divides the screen before the size is chosen: 4K at 200 % is 1080p, 8K at 300 % is 1440p.
        assert!((growth(3840, 2160, 1.5) - 1.1547).abs() < 0.001);
        assert_eq!(growth(3840, 2160, 2.0), 1.0);
        assert!((growth(7680, 4320, 3.0) - 1.1547).abs() < 0.001);
        assert_eq!(growth(7680, 4320, 4.0), 1.0);
        // portrait and ultrawide use the shorter side too
        assert_eq!(growth(1080, 1920, 1.0), 1.0);
        assert!((growth(3440, 1440, 1.0) - growth(2560, 1440, 1.0)).abs() < 0.001);
        // bad sizes and scales stay on the baseline
        for (w, h, s) in [(0, 0, 1.0), (-1920, 1080, 1.0), (1920, 0, 1.0), (1920, 1080, 0.0), (1920, 1080, f32::NAN)] {
            assert_eq!(growth(w, h, s), 1.0);
        }
    }

    #[test]
    fn auto_sizes_scale_from_1080p_through_8k() {
        let normal = |w, h, s| app_px(1, w, h, s);
        let tray = |w, h, s| tray_px(w, h, s);
        assert_eq!((normal(1920, 1080, 1.0), tray(1920, 1080, 1.0)), (24, 16));
        assert_eq!((normal(2560, 1440, 1.0), tray(2560, 1440, 1.0)), (28, 18));
        assert_eq!((normal(1920, 1200, 1.0), tray(1920, 1200, 1.0)), (24, 16));
        assert_eq!((normal(2560, 1600, 1.0), tray(2560, 1600, 1.0)), (28, 18));
        assert_eq!((normal(3840, 2160, 1.0), tray(3840, 2160, 1.0)), (32, 22));
        assert_eq!((normal(3840, 2160, 1.5), tray(3840, 2160, 1.5)), (28, 18));
        assert_eq!((normal(3840, 2160, 2.0), tray(3840, 2160, 2.0)), (24, 16));
        assert_eq!((normal(7680, 4320, 1.0), tray(7680, 4320, 1.0)), (32, 22));
        assert_eq!((normal(7680, 4320, 2.0), tray(7680, 4320, 2.0)), (32, 22));
        assert_eq!((normal(7680, 4320, 3.0), tray(7680, 4320, 3.0)), (28, 18));
        assert_eq!((normal(7680, 4320, 4.0), tray(7680, 4320, 4.0)), (24, 16));
    }

    #[test]
    fn auto_keeps_bar_size_differences_on_big_screens() {
        assert_eq!([0, 1, 2, 3].map(|b| app_px(b, 1920, 1080, 1.0)), [16, 24, 32, 16]);
        assert_eq!([0, 1, 2, 3].map(|b| app_px(b, 2560, 1440, 1.0)), [16, 28, 32, 16]);
        assert_eq!([0, 1, 2, 3].map(|b| app_px(b, 3840, 2160, 1.0)), [24, 32, 32, 24]);
        assert_eq!([0, 1, 2, 3].map(|b| app_px(b, 7680, 4320, 1.0)), [24, 32, 32, 24]);
    }

    #[test]
    fn labeled_caps_grow_with_the_same_rule() {
        assert_eq!((labeled_px(1920, 1080, 1.0, false), labeled_px(1920, 1080, 1.0, true)), (20, 18));
        assert_eq!((labeled_px(3840, 2160, 1.0, false), labeled_px(3840, 2160, 1.0, true)), (28, 25));
        assert_eq!((labeled_px(7680, 4320, 1.0, false), labeled_px(7680, 4320, 1.0, true)), (30, 27));
        assert_eq!((labeled_px(3840, 2160, 2.0, false), labeled_px(3840, 2160, 2.0, true)), (20, 18));
    }
}
