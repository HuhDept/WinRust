//! Built-in Win11 high-contrast preset palettes (Aquatic, Desert, Dusk, Night Sky).
//! Colours are `Rgba8` (sRGB). WCAG AAA gate via `common::style::color::wcag`.

use crate::style::color::{contrast_ratio, Rgba8};

const WHITE: Rgba8 = Rgba8::opaque(255, 255, 255);
const BLACK: Rgba8 = Rgba8::opaque(0, 0, 0);

fn rgb8(r: u8, g: u8, b: u8) -> Rgba8 {
    Rgba8::opaque(r, g, b)
}

/// The four Win11 contrast themes.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum HighContrastPreset {
    #[default]
    Aquatic,
    Desert,
    Dusk,
    NightSky,
}

/// One full preset palette.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct HcPalette {
    pub bg: Rgba8,
    pub text: Rgba8,
    pub link: Rgba8,
    pub surface: Rgba8, // controls / buttons
    pub border: Rgba8,  // interactive borders
    pub accent: Rgba8,  // brand accent (not contrast-validated against bg)
}

impl HcPalette {
    /// WCAG AAA: primary text / controls / links >= 7.0:1 on bg; interactive borders >= 4.5:1.
    pub fn assert_wcag_aaa(&self) {
        assert!(
            contrast_ratio(self.text, self.bg) >= 7.0,
            "primary text >= 7:1"
        );
        assert!(contrast_ratio(self.link, self.bg) >= 7.0, "links >= 7:1");
        assert!(
            contrast_ratio(self.surface, self.bg) >= 7.0,
            "controls/surface >= 7:1"
        );
        assert!(
            contrast_ratio(self.border, self.bg) >= 4.5,
            "interactive borders >= 4.5:1"
        );
    }
}

/// Resolve a preset to its palette (official Win11 contrast-theme values).
pub fn hc_palette(preset: HighContrastPreset) -> HcPalette {
    let p = match preset {
        HighContrastPreset::Aquatic => HcPalette {
            bg: rgb8(0x20, 0x20, 0x20),
            text: WHITE,
            link: rgb8(0x8E, 0xE3, 0xF0),
            surface: WHITE,
            border: WHITE,
            accent: rgb8(0x75, 0xE9, 0xFC),
        },
        HighContrastPreset::Desert => HcPalette {
            bg: rgb8(0xFF, 0xFA, 0xEF),
            text: rgb8(0x20, 0x20, 0x20),
            link: rgb8(0x00, 0x4A, 0x8C),
            surface: rgb8(0x3D, 0x3D, 0x3D),
            border: rgb8(0x20, 0x20, 0x20),
            accent: rgb8(0x90, 0x39, 0x09),
        },
        HighContrastPreset::Dusk => HcPalette {
            bg: rgb8(0x2D, 0x32, 0x36),
            text: WHITE,
            link: rgb8(0x4C, 0xE6, 0xE6),
            surface: rgb8(0x7F, 0xCF, 0xE6),
            border: WHITE,
            accent: rgb8(0x00, 0x78, 0xD4),
        },
        HighContrastPreset::NightSky => HcPalette {
            bg: BLACK,
            text: WHITE,
            link: rgb8(0xB4, 0x8E, 0xAD),
            surface: rgb8(0xFF, 0xD7, 0x00),
            border: WHITE,
            accent: rgb8(0xC6, 0x78, 0xDD),
        },
    };
    p.assert_wcag_aaa();
    p
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_preset_passes_wcag_aaa_gate() {
        for preset in [
            HighContrastPreset::Aquatic,
            HighContrastPreset::Desert,
            HighContrastPreset::Dusk,
            HighContrastPreset::NightSky,
        ] {
            hc_palette(preset).assert_wcag_aaa();
        }
    }

    #[test]
    fn contrast_ratios() {
        let aq = hc_palette(HighContrastPreset::Aquatic);
        assert!((contrast_ratio(aq.text, aq.bg) - 16.1).abs() < 0.5);
        assert!(contrast_ratio(aq.border, aq.bg) >= 4.5);
        let ns = hc_palette(HighContrastPreset::NightSky);
        assert!((contrast_ratio(ns.text, ns.bg) - 21.0).abs() < 0.5);
    }
}
