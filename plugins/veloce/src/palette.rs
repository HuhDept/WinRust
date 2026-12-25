//! Design tokens: the only place colors, fonts and sizes come from. Pure (no Windows call), tested.

use crate::files::{self, Found};
use crate::scene::Paint;
use serde::Deserialize;

/// Straight (not premultiplied) RGBA, each channel in `0.0..=1.0`.
#[derive(Clone, Copy, Debug, PartialEq, Deserialize)]
#[serde(try_from = "String")]
pub struct Color {
    pub r: f32,
    pub g: f32,
    pub b: f32,
    pub a: f32,
}

impl Color {
    /// `#RRGGBB` (opaque) or `#RRGGBBAA`; the `#` is optional, case is ignored.
    pub fn from_hex(s: &str) -> Option<Color> {
        let h = s.trim();
        let h = h.strip_prefix('#').unwrap_or(h);
        if !(h.len() == 6 || h.len() == 8) || !h.bytes().all(|b| b.is_ascii_hexdigit()) {
            return None;
        }
        let ch = |i: usize| u8::from_str_radix(&h[i..i + 2], 16).ok().map(|v| v as f32 / 255.0);
        let a = if h.len() == 8 { ch(6)? } else { 1.0 };
        Some(Color { r: ch(0)?, g: ch(2)?, b: ch(4)?, a })
    }

    /// `from_hex` for the built-in defaults, which are known to parse.
    fn hex(s: &str) -> Color {
        Color::from_hex(s).unwrap_or(Color { r: 0.0, g: 0.0, b: 0.0, a: 0.0 })
    }
}

impl TryFrom<String> for Color {
    type Error = String;
    fn try_from(s: String) -> Result<Self, Self::Error> {
        Color::from_hex(&s).ok_or_else(|| format!("not a #RRGGBB or #RRGGBBAA color: {s:?}"))
    }
}

/// Fills and strokes of the pills (top-level keys of `palette.toml`).
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default)]
pub struct SurfaceTokens {
    pub bar_bg: Color,
    /// Behind the flyouts, the launcher and tooltips: nearly opaque, since nothing blurs what is under them.
    pub flyout_bg: Color,
    pub item_hover: Color,
    pub item_active: Color,
    pub border: Color,
    pub accent: Color,
    pub danger: Color,
    pub success: Color,
}

impl Default for SurfaceTokens {
    fn default() -> Self {
        SurfaceTokens {
            bar_bg: Color::hex("#17171CE0"),
            flyout_bg: Color::hex("#17171CF7"),
            item_hover: Color::hex("#FFFFFF14"),
            item_active: Color::hex("#FFFFFF22"),
            border: Color::hex("#FFFFFF1F"),
            accent: Color::hex("#7AA2F7FF"),
            danger: Color::hex("#F7768EFF"),
            success: Color::hex("#9ECE6AFF"),
        }
    }
}

/// `[text]`
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default)]
pub struct TextTokens {
    pub primary: Color,
    pub muted: Color,
    pub font_family: String,
    /// In DIPs (96 DPI pixels); scaled by the monitor DPI.
    pub font_size: f32,
}

impl Default for TextTokens {
    fn default() -> Self {
        TextTokens {
            primary: Color::hex("#F2F4F8FF"),
            muted: Color::hex("#9AA5B4FF"),
            font_family: "Segoe UI Variable".into(),
            font_size: 13.0,
        }
    }
}

/// `[layout]`, all in DIPs.
#[derive(Clone, Debug, PartialEq, Deserialize)]
#[serde(default)]
pub struct LayoutTokens {
    pub bar_height: f32,
    pub pill_radius: f32,
    pub module_gap: f32,
    pub top_margin: f32,
    pub border_width: f32,
}

impl Default for LayoutTokens {
    fn default() -> Self {
        LayoutTokens { bar_height: 40.0, pill_radius: 12.0, module_gap: 10.0, top_margin: 8.0, border_width: 1.0 }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Palette {
    #[serde(flatten)]
    pub surface: SurfaceTokens,
    pub text: TextTokens,
    pub layout: LayoutTokens,
}

impl Palette {
    /// A `palette.toml` text; keys left out keep their defaults.
    pub fn parse(text: &str) -> Result<Palette, toml::de::Error> {
        let mut p: Palette = toml::from_str(text)?;
        p.sanitize();
        Ok(p)
    }

    /// The settings file: `palette.toml` (see `files`).
    pub const FILE: &'static str = "palette.toml";

    /// Reads the first existing `palette.toml`.
    pub fn find() -> Found<Palette> {
        files::find(&files::candidates(Self::FILE), |t| Palette::parse(t).map(|p| (p, Vec::new())).map_err(|e| e.to_string()))
    }

    /// The color of a token.
    pub fn paint(&self, p: Paint) -> Color {
        let s = &self.surface;
        match p {
            Paint::Surface => s.bar_bg,
            Paint::Panel => s.flyout_bg,
            Paint::Hover => s.item_hover,
            Paint::Active => s.item_active,
            Paint::Border => s.border,
            Paint::Accent => s.accent,
            Paint::Danger => s.danger,
            Paint::Success => s.success,
            Paint::Primary => self.text.primary,
            Paint::Muted => self.text.muted,
            Paint::OnAccent => Color { a: 1.0, ..s.bar_bg },
        }
    }

    /// Sizes that would break the layout (zero, negative, NaN) fall back to the defaults.
    fn sanitize(&mut self) {
        let d = LayoutTokens::default();
        let fix = |v: &mut f32, def: f32, min: f32| {
            if !v.is_finite() || *v < min {
                *v = def;
            }
        };
        fix(&mut self.layout.bar_height, d.bar_height, 1.0);
        fix(&mut self.layout.pill_radius, d.pill_radius, 0.0);
        fix(&mut self.layout.module_gap, d.module_gap, 0.0);
        fix(&mut self.layout.top_margin, d.top_margin, 0.0);
        fix(&mut self.layout.border_width, d.border_width, 0.0);
        fix(&mut self.text.font_size, TextTokens::default().font_size, 1.0);
        if self.text.font_family.trim().is_empty() {
            self.text.font_family = TextTokens::default().font_family;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn close(a: f32, b: f32) -> bool {
        (a - b).abs() < 1e-6
    }

    #[test]
    fn hex_rgb_and_rgba() {
        let c = Color::from_hex("#17171CE0").unwrap();
        assert!(close(c.r, 0x17 as f32 / 255.0) && close(c.b, 0x1C as f32 / 255.0) && close(c.a, 0xE0 as f32 / 255.0));
        let c = Color::from_hex("ff0000").unwrap();
        assert_eq!(c, Color { r: 1.0, g: 0.0, b: 0.0, a: 1.0 });
        assert_eq!(Color::from_hex(" #7aa2f7ff "), Color::from_hex("#7AA2F7FF"));
    }

    #[test]
    fn hex_rejects_garbage() {
        for s in ["", "#", "#FFF", "#FFFFF", "#FFFFFFF", "#FFFFFFFFF", "#GG0000", "#12345é"] {
            assert_eq!(Color::from_hex(s), None, "{s}");
        }
    }

    #[test]
    fn partial_toml_keeps_defaults() {
        let p = Palette::parse("accent = \"#112233\"\n[text]\nfont_size = 15.0\n[layout]\nmodule_gap = 4.0\n").unwrap();
        let d = Palette::default();
        assert_eq!(p.surface.accent, Color::from_hex("#112233").unwrap());
        assert_eq!(p.surface.bar_bg, d.surface.bar_bg);
        assert!(close(p.text.font_size, 15.0));
        assert_eq!(p.text.font_family, d.text.font_family);
        assert!(close(p.layout.module_gap, 4.0));
        assert!(close(p.layout.bar_height, d.layout.bar_height));
    }

    #[test]
    fn empty_toml_is_default() {
        assert_eq!(Palette::parse("").unwrap(), Palette::default());
    }

    #[test]
    fn repo_palette_matches_defaults() {
        let text = include_str!("../../../palette.toml");
        assert_eq!(Palette::parse(text).unwrap(), Palette::default());
    }

    #[test]
    fn tokens_resolve_to_palette_colors() {
        let p = Palette::default();
        assert_eq!(p.paint(Paint::Accent), p.surface.accent);
        assert_eq!(p.paint(Paint::Muted), p.text.muted);
        let on = p.paint(Paint::OnAccent);
        assert_eq!((on.r, on.a), (p.surface.bar_bg.r, 1.0));
    }

    #[test]
    fn bad_color_is_an_error() {
        assert!(Palette::parse("border = \"red\"").is_err());
        assert!(Palette::parse("[text]\nprimary = \"#12\"").is_err());
    }

    #[test]
    fn broken_sizes_fall_back() {
        let p = Palette::parse("[layout]\nbar_height = 0.0\nmodule_gap = -3.0\n[text]\nfont_family = \" \"").unwrap();
        let d = Palette::default();
        assert_eq!(p.layout, d.layout);
        assert_eq!(p.text.font_family, d.text.font_family);
    }
}
