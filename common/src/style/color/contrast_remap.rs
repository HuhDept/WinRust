//! Automatic accent tone remapping against WCAG 2.1 / 2.2 contrast thresholds.

use super::{
    ColorRef, ContrastClass, Rgba8, check_pair, contrast_ratio, worst_case_on_material,
};

const WHITE_CR: ColorRef = ColorRef::from_rgb(255, 255, 255);
const BLACK_CR: ColorRef = ColorRef::from_rgb(0, 0, 0);

/// Search order around the primary `Accent` slot (index 3) in Windows' 8-tone `AccentPalette`:
/// `[Light3(0), Light2(1), Light1(2), Accent(3), Dark1(4), Dark2(5), Dark3(6), Reserved(7)]`.
const FALLBACK_ORDER: [usize; 6] = [2, 4, 1, 5, 0, 6];

/// Picks the closest tone from `palette_8` that satisfies `class` against opaque `bg`.
///
/// Returns `(chosen_color, remapped)` where `remapped` is `false` when `palette_8[3]` (the
/// primary accent) already satisfies `class.min_ratio()`, and `true` when an alternate tone
/// or high-contrast black/white fallback had to be selected.
pub fn remap_accent_for_contrast(
    bg: ColorRef,
    palette_8: [ColorRef; 8],
    class: ContrastClass,
) -> (ColorRef, bool) {
    let bg_rgba = bg.to_rgba8();
    let primary = palette_8[3];
    if check_pair(primary.to_rgba8(), bg_rgba, class).is_ok() {
        return (primary, false);
    }
    for &idx in &FALLBACK_ORDER {
        let cand = palette_8[idx];
        if check_pair(cand.to_rgba8(), bg_rgba, class).is_ok() {
            return (cand, true);
        }
    }
    // No palette tone passed: choose whichever of white/black yields the higher contrast ratio.
    let w_ratio = contrast_ratio(WHITE_CR.to_rgba8(), bg_rgba);
    let b_ratio = contrast_ratio(BLACK_CR.to_rgba8(), bg_rgba);
    (if w_ratio >= b_ratio { WHITE_CR } else { BLACK_CR }, true)
}

/// Picks the closest tone from `palette_8` whose worst-case contrast over a translucent material
/// (`tint` at `min_opacity`, composited over both `#000000` and `#FFFFFF`) meets `class`.
///
/// Returns `(chosen_color, remapped)`. When translucency is too low for any colour to reach
/// `class.min_ratio()`, returns the candidate with the highest worst-case contrast ratio.
pub fn remap_accent_on_translucent(
    tint: Rgba8,
    min_opacity: f32,
    palette_8: [ColorRef; 8],
    class: ContrastClass,
) -> (ColorRef, bool) {
    let target = class.min_ratio();
    let primary = palette_8[3];
    let mut best = (primary, worst_case_on_material(primary.to_rgba8(), tint, min_opacity));
    if best.1 >= target {
        return (primary, false);
    }
    for &idx in &FALLBACK_ORDER {
        let cand = palette_8[idx];
        let r = worst_case_on_material(cand.to_rgba8(), tint, min_opacity);
        if r >= target {
            return (cand, true);
        }
        if r > best.1 {
            best = (cand, r);
        }
    }
    for extreme in [WHITE_CR, BLACK_CR] {
        let r = worst_case_on_material(extreme.to_rgba8(), tint, min_opacity);
        if r >= target {
            return (extreme, true);
        }
        if r > best.1 {
            best = (extreme, r);
        }
    }
    (best.0, true)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blue_palette() -> [ColorRef; 8] {
        [
            ColorRef::from_rgb(166, 216, 255), // Light3
            ColorRef::from_rgb(118, 185, 237), // Light2
            ColorRef::from_rgb(66, 156, 227),  // Light1
            ColorRef::from_rgb(0, 120, 212),   // Accent
            ColorRef::from_rgb(0, 90, 158),    // Dark1
            ColorRef::from_rgb(0, 66, 117),    // Dark2
            ColorRef::from_rgb(0, 42, 74),     // Dark3
            ColorRef::from_rgb(0, 0, 0),       // Reserved
        ]
    }

    #[test]
    fn edge_first_opaque_black_and_white_backgrounds_always_meet_wcag() {
        let pal = blue_palette();
        for class in [
            ContrastClass::TextNormal,
            ContrastClass::NonTextUi,
            ContrastClass::FocusAppearance,
        ] {
            for bg in [BLACK_CR, WHITE_CR] {
                let (chosen, _) = remap_accent_for_contrast(bg, pal, class);
                let ratio = contrast_ratio(chosen.to_rgba8(), bg.to_rgba8());
                assert!(
                    ratio >= class.min_ratio(),
                    "bg={bg:?} class={class:?} chosen={chosen:?} ratio={ratio}"
                );
            }
        }
    }

    #[test]
    fn remaps_dark_accent_on_black_and_preserves_legible_primary() {
        let pal = blue_palette();
        // Primary Windows blue (#0078D4) on #000000 has ratio ~4.84:1 (>= 4.5), so no remap needed.
        let (on_black, remapped_black) = remap_accent_for_contrast(BLACK_CR, pal, ContrastClass::TextNormal);
        assert_eq!(on_black, pal[3]);
        assert!(!remapped_black);

        // Very dark accent as primary on #000000 MUST remap to a lighter tone.
        let mut dark_primary = pal;
        dark_primary[3] = ColorRef::from_rgb(0, 30, 60);
        let (chosen, remapped) = remap_accent_for_contrast(BLACK_CR, dark_primary, ContrastClass::TextNormal);
        assert!(remapped);
        assert!(contrast_ratio(chosen.to_rgba8(), BLACK_CR.to_rgba8()) >= 4.5);

        // Very pale accent as primary on #FFFFFF MUST remap to a darker tone.
        let mut pale_primary = pal;
        pale_primary[3] = ColorRef::from_rgb(230, 240, 255);
        let (chosen_w, remapped_w) = remap_accent_for_contrast(WHITE_CR, pale_primary, ContrastClass::TextNormal);
        assert!(remapped_w);
        assert!(contrast_ratio(chosen_w.to_rgba8(), WHITE_CR.to_rgba8()) >= 4.5);
    }

    #[test]
    fn translucent_material_remaps_to_protect_worst_case_contrast() {
        let pal = blue_palette();
        // High-opacity dark tint (0.90) allows a bright tone to meet >= 3.0 NonTextUi worst-case.
        let (chosen, _) = remap_accent_on_translucent(
            Rgba8::opaque(24, 24, 24),
            0.90,
            pal,
            ContrastClass::NonTextUi,
        );
        assert!(
            worst_case_on_material(chosen.to_rgba8(), Rgba8::opaque(24, 24, 24), 0.90) >= 3.0
        );

        // FocusAppearance requires >= 3.0 ratio and >= 2 DIP perimeter.
        assert_eq!(ContrastClass::FocusAppearance.min_ratio(), 3.0);
        assert_eq!(ContrastClass::FocusAppearance.min_perimeter_dip(), Some(2));
        assert_eq!(ContrastClass::NonTextUi.min_ratio(), 3.0);
        assert_eq!(ContrastClass::TextNormal.min_ratio(), 4.5);
    }
}
