//! WCAG 2.1 contrast calculation, translucent material worst-case analysis, and class validation.

use super::{Rgba8, SrgbPremul8, srgb_u8_to_linear};

const BLACK: Rgba8 = Rgba8::opaque(0, 0, 0);
const WHITE: Rgba8 = Rgba8::opaque(255, 255, 255);
/// Approximates Windows 7 Aero `TextGlowSize=15` white halo behind titlebar captions (~80% white).
const AERO_TEXT_GLOW: Rgba8 = Rgba8::new(255, 255, 255, 204);

/// WCAG 2.1 relative luminance in `[0.0, 1.0]` computed from IEC 61966-2-1 linear channels.
#[inline]
pub fn relative_luminance(c: Rgba8) -> f32 {
    0.2126 * srgb_u8_to_linear(c.r)
        + 0.7152 * srgb_u8_to_linear(c.g)
        + 0.0722 * srgb_u8_to_linear(c.b)
}

/// WCAG 2.1 contrast ratio in `[1.0, 21.0]`.
#[inline]
pub fn contrast_ratio(a: Rgba8, b: Rgba8) -> f32 {
    let la = relative_luminance(a);
    let lb = relative_luminance(b);
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// Semantic contrast tier determining the minimum acceptable contrast ratio.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum ContrastClass {
    /// Body text, active labels, and semantic status text (`>= 4.5`).
    PrimaryActiveSemantic,
    /// Normal body text (`>= 4.5`, WCAG 2.1 1.4.3).
    TextNormal,
    /// Non-text UI components and graphical indicators (`>= 3.0`, WCAG 2.1 1.4.11).
    NonTextUi,
    /// Keyboard focus indicators (`>= 3.0` contrast + `>= 2 DIP` perimeter, WCAG 2.2 2.4.13).
    FocusAppearance,
    /// Large headings / display text (`>= 3.0`).
    LargeDisplay,
    /// High-contrast accessibility target (`>= 7.0`).
    HighContrastPreview,
    /// Disabled controls, inactive captions, and placeholders (`>= 1.3`, exempt from 4.5).
    DisabledInactivePlaceholder,
    /// Windows 7 Aero title text evaluated over the composited white glow halo (`TextGlowSize=15`).
    AeroTitleWithGlow,
}

impl ContrastClass {
    #[inline]
    pub const fn min_ratio(self) -> f32 {
        match self {
            Self::PrimaryActiveSemantic | Self::TextNormal => 4.5,
            Self::NonTextUi | Self::FocusAppearance | Self::LargeDisplay => 3.0,
            Self::HighContrastPreview => 7.0,
            Self::DisabledInactivePlaceholder => 1.3,
            Self::AeroTitleWithGlow => 4.5,
        }
    }

    /// Minimum focus-ring perimeter thickness in logical DIPs when required by WCAG 2.2 2.4.13.
    #[inline]
    pub const fn min_perimeter_dip(self) -> Option<u32> {
        match self {
            Self::FocusAppearance => Some(2),
            _ => None,
        }
    }
}

/// Worst-case contrast of `fg` over a translucent material tinted with `tint` at `min_opacity`.
///
/// Composites `tint` (at `min_opacity`) in `SrgbPremul8` over both `#000000` and `#FFFFFF`
/// (assuming zero blur safety margin) and returns the lower contrast ratio.
pub fn worst_case_on_material(fg: Rgba8, tint: Rgba8, min_opacity: f32) -> f32 {
    let a = (min_opacity.clamp(0.0, 1.0) * 255.0).round() as u8;
    let premul = SrgbPremul8::from_rgba(tint.with_alpha(a));
    let on_black = premul.over_opaque(BLACK);
    let on_white = premul.over_opaque(WHITE);
    contrast_ratio(fg, on_black).min(contrast_ratio(fg, on_white))
}

/// Validates a foreground/background pair against `class`.
///
/// Returns `Ok(ratio)` when `ratio >= class.min_ratio()`, or `Err(ratio)` otherwise.
pub fn check_pair(fg: Rgba8, bg: Rgba8, class: ContrastClass) -> Result<f32, f32> {
    let effective_bg = match class {
        ContrastClass::AeroTitleWithGlow => SrgbPremul8::from_rgba(AERO_TEXT_GLOW).over_opaque(bg),
        _ => bg,
    };
    let ratio = contrast_ratio(fg, effective_bg);
    if ratio >= class.min_ratio() {
        Ok(ratio)
    } else {
        Err(ratio)
    }
}
