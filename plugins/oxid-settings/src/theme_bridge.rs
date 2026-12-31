//! Read-only bridge from the shared style engine (`winrust_common::style::resolved()`) into Oxid's rust-glass
//! values: accent colour, light/dark, corners and font family.
//!
//! The bridge only observes the resolved theme. The drawing path keeps its current `ctx.theme.dark = true`
//! hardcode and its own accent resolution (`accent_color(self.accent)`), so Oxid's window stays byte-for-byte
//! identical; `drawing_accent` makes that boundary explicit and testable.

use rust_glass::prelude::{Color, Corner};
use winrust_common::style::{self as st, CornerMode, FontSpec, ResolvedTheme};

/// Resolved shared-theme values Oxid consumes.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct BridgeTheme {
    /// `resolved().pal.accent` as an sRGB colour.
    pub accent: Color,
    /// `resolved().light`.
    pub light: bool,
    /// `resolved().corners`.
    pub corners: CornerMode,
    /// `resolved().font` as a family name.
    pub font: String,
}

impl BridgeTheme {
    /// `corners` mapped to a rust-glass corner with `radius` (square corners become a zero radius).
    pub(crate) fn corner(&self, radius: f32) -> Corner {
        corner_of(self.corners, radius)
    }
}

/// Maps the resolved corner mode to rust-glass: round keeps `radius`, square is zero.
pub(crate) fn corner_of(mode: CornerMode, radius: f32) -> Corner {
    match mode {
        CornerMode::Round => Corner::Radius(radius),
        CornerMode::Square => Corner::Radius(0.0),
    }
}

/// Family name of a resolved font spec.
pub(crate) fn font_family(spec: &FontSpec) -> &str {
    match spec {
        FontSpec::SystemSans => "Segoe UI",
        FontSpec::Monospace => "Consolas",
        FontSpec::Tahoma => "Tahoma",
        FontSpec::Inter => "Inter",
        FontSpec::Custom(name) => name.as_str(),
    }
}

/// Builds the bridge values from a resolved theme snapshot.
pub(crate) fn from_resolved(r: &ResolvedTheme) -> BridgeTheme {
    BridgeTheme {
        accent: crate::accent::hex(crate::accent::colorref_to_hex(r.pal.accent)),
        light: r.light,
        corners: r.corners,
        font: font_family(&r.font).to_string(),
    }
}

/// Reads the current shared resolved theme.
pub(crate) fn read() -> BridgeTheme {
    from_resolved(&st::resolved())
}

/// The accent Oxid draws with today: its own swatch/stored accent (`current`). The engine accent in `bridge` is
/// read-only until the drawing switches over, so this returns `current` unchanged.
pub(crate) fn drawing_accent(bridge: &BridgeTheme, current: Color) -> Color {
    let _ = bridge.accent;
    current
}

/// The dock corner Oxid draws with today (`current`). The bridge's resolved corner mapping is read-only until the
/// drawing switches over, so this returns `current` unchanged.
pub(crate) fn drawing_corner(bridge: &BridgeTheme, radius: f32, current: Corner) -> Corner {
    let _ = bridge.corner(radius);
    current
}

#[cfg(test)]
mod tests {
    use super::*;
    use winrust_common::style::{UserOverrides, rgb};

    #[test]
    fn maps_resolved_accent_light_corners_and_font() {
        let empty = UserOverrides::default();
        let r = st::resolve(st::Style::Mac, &empty, &empty, true);
        let b = from_resolved(&r);
        assert_eq!(b.accent, crate::accent::hex(0x0A84FF));
        assert!(!b.light);
        assert_eq!(b.corners, CornerMode::Round);
        assert_eq!(b.font, "Inter");
        assert_eq!(b.corner(12.0), Corner::Radius(12.0));

        let user = UserOverrides {
            light: Some(true),
            corners: Some(CornerMode::Square),
            font: Some(FontSpec::Custom("JetBrains Mono".into())),
            custom_colors: Some([u32::MAX, u32::MAX, u32::MAX, u32::MAX, rgb(0xBF, 0x5A, 0xF2), u32::MAX, u32::MAX, u32::MAX]),
            ..Default::default()
        };
        let r = st::resolve(st::Style::Mac, &empty, &user, true);
        let b = from_resolved(&r);
        assert_eq!(b.accent, crate::accent::hex(0xBF5AF2));
        assert!(b.light);
        assert_eq!(b.corners, CornerMode::Square);
        assert_eq!(b.corner(12.0), Corner::Radius(0.0));
        assert_eq!(b.font, "JetBrains Mono");
    }

    #[test]
    fn font_families_cover_every_spec() {
        assert_eq!(font_family(&FontSpec::SystemSans), "Segoe UI");
        assert_eq!(font_family(&FontSpec::Monospace), "Consolas");
        assert_eq!(font_family(&FontSpec::Tahoma), "Tahoma");
        assert_eq!(font_family(&FontSpec::Inter), "Inter");
        assert_eq!(font_family(&FontSpec::Custom("Fira Code".into())), "Fira Code");
    }

    #[test]
    fn drawing_accent_stays_the_current_swatch_accent() {
        let bridge = BridgeTheme { accent: Color::hex(0x0A84FF), light: false, corners: CornerMode::Round, font: "Inter".into() };
        let current = crate::accent::hex(0xFF375F);
        assert_eq!(drawing_accent(&bridge, current), current);
        let square = BridgeTheme { corners: CornerMode::Square, ..bridge };
        assert_eq!(drawing_corner(&square, 12.0, Corner::Radius(12.0)), Corner::Radius(12.0));
    }
}
