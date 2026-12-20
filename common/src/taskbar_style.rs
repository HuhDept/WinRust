//! The bounded, declarative style snapshot shared by the Rhai loader and Topbar.

use crate::style::{Pal, rgb};
use std::fmt::Write;
use std::path::PathBuf;

pub const MAX_BYTES: usize = 768;
pub const MAX_RADIUS: u8 = 24;
const COLORS: [&str; 14] = [
    "background", "border", "hover", "active", "accent", "text", "muted",
    "gradient_end", "button_background", "button_border", "pressed",
    "attention", "indicator_active", "indicator_inactive",
];
const NUMBERS: [(&str, u8); 6] = [
    ("button_radius", MAX_RADIUS), ("bar_radius", 32), ("bar_inset", 16),
    ("bar_opacity", 100), ("border_width", 4), ("button_inset", 6),
];

macro_rules! choices {
    ($ty:ident { $($variant:ident => $name:literal),+ $(,)? }) => {
        #[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
        pub enum $ty { $($variant),+ }
        impl $ty {
            fn parse(value: &str) -> Option<Self> {
                match value { $($name => Some(Self::$variant),)+ _ => None }
            }
            fn name(self) -> &'static str {
                match self { $(Self::$variant => $name,)+ }
            }
        }
    }
}
choices!(Layout {
    Full => "full", Inset => "inset", Dock => "dock",
    Split => "split", Tiles => "tiles", Clear => "clear",
});
choices!(Material { Solid => "solid", Gradient => "gradient", Glass => "glass", LiquidGlass => "liquid_glass" });
choices!(Indicator { Pill => "pill", Dot => "dot", Line => "line", None => "none" });

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash)]
pub struct TaskbarStyle {
    colors: [Option<u32>; COLORS.len()],
    numbers: [Option<u8>; NUMBERS.len()],
    pub layout: Option<Layout>,
    pub material: Option<Material>,
    pub indicator: Option<Indicator>,
}

pub fn path() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|dir| PathBuf::from(dir).join(r"WinRust\taskbar-style.txt"))
}

impl TaskbarStyle {
    pub fn number_key(name: &str) -> bool {
        NUMBERS.iter().any(|(key, _)| *key == name)
    }

    pub fn set_number(&mut self, name: &str, value: i64) -> Result<(), String> {
        let (index, &(_, max)) = NUMBERS.iter().enumerate().find(|(_, (key, _))| *key == name)
            .ok_or("unknown numeric style property")?;
        self.numbers[index] = Some(u8::try_from(value).ok().filter(|&n| n <= max)
            .ok_or_else(|| format!("expected an integer from 0 to {max}"))?);
        Ok(())
    }

    pub fn set_text(&mut self, name: &str, value: &str) -> Result<(), &'static str> {
        match name {
            "layout" => self.layout = Some(Layout::parse(value).ok_or("unknown layout")?),
            "material" => self.material = Some(Material::parse(value).ok_or("unknown material")?),
            "indicator" => self.indicator = Some(Indicator::parse(value).ok_or("unknown indicator")?),
            _ => {
                let index = COLORS.iter().position(|&key| key == name).ok_or("unknown style property")?;
                let value = value.strip_prefix('#').ok_or("expected a color in #RRGGBB form")?;
                if value.len() != 6 || !value.bytes().all(|b| b.is_ascii_hexdigit()) {
                    return Err("expected a color in #RRGGBB form");
                }
                let n = u32::from_str_radix(value, 16).map_err(|_| "expected a color in #RRGGBB form")?;
                self.colors[index] = Some(rgb((n >> 16) as u8, (n >> 8) as u8, n as u8));
            }
        }
        Ok(())
    }

    pub fn button_radius(self) -> Option<u8> { self.numbers[0] }
    pub fn bar_radius(self) -> u8 { self.numbers[1].unwrap_or(0) }
    pub fn bar_inset(self) -> u8 { self.numbers[2].unwrap_or(0) }
    pub fn bar_opacity(self) -> u8 { self.numbers[3].unwrap_or(100) }
    pub fn border_width(self) -> u8 { self.numbers[4].unwrap_or(0) }
    pub fn button_inset(self) -> u8 { self.numbers[5].unwrap_or(0) }
    pub fn gradient_end(self) -> Option<u32> { self.colors[7] }
    pub fn button_background(self) -> Option<u32> { self.colors[8] }
    pub fn button_border(self) -> Option<u32> { self.colors[9] }
    pub fn pressed(self) -> Option<u32> { self.colors[10] }
    pub fn attention(self) -> Option<u32> { self.colors[11] }
    pub fn indicator_color(self, active: bool) -> Option<u32> { self.colors[if active { 12 } else { 13 }] }

    pub fn custom_surface(self) -> bool {
        self.layout.is_some() || self.material.is_some() || self.gradient_end().is_some()
            || self.numbers[1].is_some() || self.numbers[2].is_some() || self.numbers[4].is_some()
    }

    pub fn palette(self, mut base: Pal) -> Pal {
        let fields = [&mut base.bg, &mut base.line, &mut base.hover, &mut base.active, &mut base.accent, &mut base.text, &mut base.dim];
        for (field, color) in fields.into_iter().zip(self.colors) {
            if let Some(color) = color { *field = color; }
        }
        base
    }

    pub fn encode(self) -> String {
        let mut body = String::new();
        for (key, color) in COLORS.into_iter().zip(self.colors) {
            if let Some(color) = color {
                let _ = writeln!(body, "{key}=#{:06X}", color.swap_bytes() >> 8);
            }
        }
        for ((key, _), value) in NUMBERS.into_iter().zip(self.numbers) {
            if let Some(value) = value { let _ = writeln!(body, "{key}={value}"); }
        }
        for (key, value) in [("layout", self.layout.map(Layout::name)), ("material", self.material.map(Material::name)), ("indicator", self.indicator.map(Indicator::name))] {
            if let Some(value) = value { let _ = writeln!(body, "{key}={value}"); }
        }
        body
    }

    pub fn decode(body: &str) -> Option<Self> {
        if body.len() > MAX_BYTES { return None; }
        let mut style = Self::default();
        for line in body.lines() {
            let (key, value) = line.split_once('=')?;
            if Self::number_key(key) {
                style.set_number(key, value.parse().ok()?).ok()?;
            } else {
                style.set_text(key, value).ok()?;
            }
        }
        Some(style)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn round_trip_preserves_rgb_order_and_unspecified_fields() {
        let source = "background=#123456\ntext=#ABCDEF\nbutton_radius=0\n";
        let style = TaskbarStyle::decode(source).unwrap();
        assert_eq!(style.encode(), source);
        let base = Pal { bg: 0, line: 3, hover: 0, active: 0, accent: 0, text: 0, dim: 0 };
        let pal = style.palette(base);
        assert_eq!(pal.bg, rgb(0x12, 0x34, 0x56));
        assert_eq!(pal.text, rgb(0xAB, 0xCD, 0xEF));
        assert_eq!(pal.line, 3);
    }

    #[test]
    fn surface_and_button_fields_round_trip() {
        let source = concat!(
            "background=#123456\n", "gradient_end=#334455\n", "button_background=#6789AB\n",
            "indicator_active=#FFFFFF\n", "button_radius=24\n", "bar_radius=32\n",
            "bar_inset=4\n", "bar_opacity=55\n", "border_width=1\n", "button_inset=2\n",
            "layout=split\n", "material=glass\n", "indicator=dot\n",
        );
        let style = TaskbarStyle::decode(source).unwrap();
        assert_eq!(style.encode(), source);
        assert!(style.custom_surface());
        assert_eq!(style.layout, Some(Layout::Split));
        assert_eq!(style.indicator_color(true), Some(rgb(255, 255, 255)));
        for bad in ["bar_opacity=101", "bar_radius=-1", "layout=xyz", "material=none", "indicator=weird"] {
            assert!(TaskbarStyle::decode(bad).is_none(), "{bad}");
        }
    }

    #[test]
    fn rejects_bad_data_and_accepts_empty_reset() {
        for body in ["background=123456", "text=#12345💡", "text=#+12345", "other=#123456", "button_radius=25"] {
            assert!(TaskbarStyle::decode(body).is_none(), "{body}");
        }
        assert!(TaskbarStyle::decode(&"x".repeat(MAX_BYTES + 1)).is_none());
        assert_eq!(TaskbarStyle::decode(""), Some(TaskbarStyle::default()));
    }
}
