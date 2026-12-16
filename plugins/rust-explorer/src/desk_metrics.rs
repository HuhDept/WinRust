//! Desktop icon metrics: the icon size, the grid cell and the label font, in DIP.
//!
//! Kept apart from the shell code so the numbers can be reasoned about (and tested) without Windows.

/// The desktop size presets, smallest first (the "Desktop size" menu). As before, the percentages name presets rather
/// than scale one icon size: 100 is the 48 DIP Medium. The ones above 125 go up to 256 DIP (500), the size of the shell's
/// largest icon images (SHIL_JUMBO).
pub(crate) const DESKTOP_SIZES: [u32; 9] = [75, 85, 100, 125, 150, 200, 300, 400, 500];

/// (icon, cell width, cell height) in DIP for the desktop size preset `scale` (percent).
///
/// Modelled on the Windows 11 presets: the default is Medium (48 DIP), not the 32 DIP Small, and
/// the cell only grows with the icon plus the label it has to fit, not linearly with the preset.
pub(crate) fn desktop_metrics(scale: u32) -> (i32, i32, i32) {
    match scale {
        75 => (32, 76, 78),   // Small
        85 => (40, 76, 88),   // Compact-Medium (kept for the old preset)
        125 => (64, 92, 114), // Large
        // bigger icons keep 125's room around the icon: 28 DIP more in width, 50 DIP more in height (two label lines)
        150 => (72, 100, 122),
        200 => (96, 124, 146),
        300 => (144, 172, 194),
        400 => (192, 220, 242),
        500 => (256, 284, 306), // SHIL_JUMBO's size: the shell has no bigger icon images
        _ => (48, 78, 98),    // 100: Medium, the Windows 11 default
    }
}

/// Label font size in px from the system icon font height `base_h`.
///
/// `scale` is accepted for the callers, but deliberately ignored: Windows keeps the icon title
/// font (`SPI_GETICONTITLELOGFONT`) whatever the icon preset, so a bigger icon does not mean a
/// bigger label.
pub(crate) fn label_font_px(base_h: i32, scale: u32) -> f32 {
    let _ = scale;
    (base_h as f32 * 0.90).clamp(10.5, 22.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn windows_11_sizes() {
        // Medium, the Windows 11 default: 48 DIP icons in a 78x98 cell
        assert_eq!(desktop_metrics(100), (48, 78, 98));
        // Small, Compact-Medium, Large
        assert_eq!(desktop_metrics(75), (32, 76, 78));
        assert_eq!(desktop_metrics(85), (40, 76, 88));
        assert_eq!(desktop_metrics(125), (64, 92, 114));
        // an unknown value falls back to the default instead of a tiny icon
        assert_eq!(desktop_metrics(37), (48, 78, 98));
    }

    #[test]
    fn cell_grows_with_the_icon_not_faster() {
        // the cell follows the icon: at 125% the icon is half again as wide, the gap must not double
        let (i100, cx100, cy100) = desktop_metrics(100);
        let (i125, cx125, cy125) = desktop_metrics(125);
        assert!(i125 > i100);
        assert!(
            cx125 - i125 <= cx100 - i100,
            "cell padding grew with the icon size"
        );
        assert!(
            cy125 - i125 <= cy100 - i100,
            "cell padding grew with the icon size"
        );
    }

    #[test]
    fn bigger_sizes_reach_256_and_their_cells_do_not_grow_faster_than_the_icon() {
        let icons = DESKTOP_SIZES.map(|s| desktop_metrics(s).0);
        assert_eq!(icons, [32, 40, 48, 64, 72, 96, 144, 192, 256]);
        // from Medium up, each preset's room around the icon is no larger than the one before
        let from = DESKTOP_SIZES.iter().position(|&s| s == 100).unwrap();
        for pair in DESKTOP_SIZES[from..].windows(2) {
            let ((i0, x0, y0), (i1, x1, y1)) = (desktop_metrics(pair[0]), desktop_metrics(pair[1]));
            assert!(i1 > i0, "{pair:?}");
            assert!(x1 - i1 <= x0 - i0 && y1 - i1 <= y0 - i0, "{pair:?}: the cell padding grew with the icon size");
        }
    }

    #[test]
    fn label_font_does_not_grow_with_the_icon_size() {
        // the label keeps the system icon font size: only the icons get bigger
        assert_eq!(label_font_px(12, 100), label_font_px(12, 125));
        assert_eq!(label_font_px(12, 75), label_font_px(12, 100));
        assert_eq!(label_font_px(12, 500), label_font_px(12, 100));
    }
}
