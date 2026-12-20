//! The bounded, declarative style snapshot shared by the Rhai loader and Topbar.

use crate::style::{Pal, rgb};
use std::fmt::Write;
use std::path::PathBuf;

pub const MAX_BYTES: usize = 256;
pub const MAX_RADIUS: u8 = 24;
pub const COLORS: [&str; 7] = ["background", "border", "hover", "active", "accent", "text", "muted"];

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct TaskbarStyle {
    colors: [Option<u32>; COLORS.len()],
    pub button_radius: Option<u8>,
}

pub fn path() -> Option<PathBuf> {
    std::env::var_os("LOCALAPPDATA").map(|dir| PathBuf::from(dir).join(r"WinRust\taskbar-style.txt"))
}

impl TaskbarStyle {
    pub fn set_color(&mut self, name: &str, value: &str) -> Result<(), &'static str> {
        let index = COLORS.iter().position(|&key| key == name).ok_or("unknown style property")?;
        let value = value.strip_prefix('#').ok_or("expected a color in #RRGGBB form")?;
        if value.len() != 6 || !value.bytes().all(|b| b.is_ascii_hexdigit()) {
            return Err("expected a color in #RRGGBB form");
        }
        let n = u32::from_str_radix(value, 16).map_err(|_| "expected a color in #RRGGBB form")?;
        self.colors[index] = Some(rgb((n >> 16) as u8, (n >> 8) as u8, n as u8));
        Ok(())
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
        if let Some(radius) = self.button_radius {
            let _ = writeln!(body, "button_radius={radius}");
        }
        body
    }

    pub fn decode(body: &str) -> Option<Self> {
        if body.len() > MAX_BYTES { return None; }
        let mut style = Self::default();
        for line in body.lines() {
            let (key, value) = line.split_once('=')?;
            if key == "button_radius" {
                let radius = value.parse::<u8>().ok().filter(|&n| n <= MAX_RADIUS)?;
                style.button_radius = Some(radius);
            } else {
                style.set_color(key, value).ok()?;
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
    fn rejects_bad_data_and_accepts_empty_reset() {
        for body in ["background=123456", "text=#12345💡", "text=#+12345", "other=#123456", "button_radius=25"] {
            assert!(TaskbarStyle::decode(body).is_none(), "{body}");
        }
        assert!(TaskbarStyle::decode(&"x".repeat(MAX_BYTES + 1)).is_none());
        assert_eq!(TaskbarStyle::decode(""), Some(TaskbarStyle::default()));
    }
}
