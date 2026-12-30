//! Optional 5th-column attributes for saved `Theme` templates (`themes.txt` and `WINRUST-LOOK-1:` codes).
//!
//! Format: `;`-separated `key=value` pairs after the 4th TAB column (omitted when all fields are `None`,
//! keeping 4-column legacy lines byte-identical). Unknown keys and invalid values are silently ignored.
//!
//! Scope note: `corners`, `font`, and `icon_var` are shared `%ProgramData%\WinRust` settings, while
//! `aurora` and `tools` are per-user (`%APPDATA%\WinRust`) preferences carried inside a shared template.
//! `Theme::apply()` applies `corners`, `font`, `icon_var`, and `tools`; `aurora` belongs to `rust-settings`
//! (`settings-no-aurora.txt`) and is applied by `rust-settings` while `topbar` ignores it.

use super::{ALL, Corners, OwnStyle};

#[derive(Clone, Default, PartialEq, Eq, Debug)]
pub struct ThemeExtra {
    /// Window corner override (`style`, `round`, `square`).
    pub corners: Option<Corners>,
    /// Custom UI font family name (percent-encoded on the wire for `%`, `;`, `=`, control chars).
    pub font: Option<String>,
    /// Per-user `rust-settings` Aurora backdrop toggle (`0` or `1`); ignored by `topbar`.
    pub aurora: Option<bool>,
    /// App icon variant (`0` = A, `1` = B, `2` = C).
    pub icon_var: Option<u8>,
    /// Per-user `wintools` theme preference (`bar`, `windows`, or a `Style` name).
    pub tools: Option<OwnStyle>,
}

impl ThemeExtra {
    pub fn is_empty(&self) -> bool {
        self.corners.is_none()
            && self.font.is_none()
            && self.aurora.is_none()
            && self.icon_var.is_none()
            && self.tools.is_none()
    }

    pub(super) fn format(&self) -> String {
        let mut parts = Vec::new();
        if let Some(c) = self.corners {
            let name = match c {
                Corners::Style => "style",
                Corners::Round => "round",
                Corners::Square => "square",
            };
            parts.push(format!("corners={name}"));
        }
        if let Some(f) = self.font.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
            parts.push(format!("font={}", pct_encode(f)));
        }
        if let Some(a) = self.aurora {
            parts.push(format!("aurora={}", if a { 1 } else { 0 }));
        }
        if let Some(v) = self.icon_var {
            parts.push(format!("icon_var={}", v.min(2)));
        }
        if let Some(t) = self.tools {
            parts.push(format!("tools={}", t.name()));
        }
        parts.join(";")
    }

    pub(super) fn parse(s: &str) -> Self {
        let mut out = Self::default();
        for pair in s.split(';') {
            let Some((k, v)) = pair.split_once('=') else { continue };
            let (k, v) = (k.trim(), v.trim());
            match k {
                "corners" => {
                    out.corners = match v.to_ascii_lowercase().as_str() {
                        "style" => Some(Corners::Style),
                        "round" => Some(Corners::Round),
                        "square" => Some(Corners::Square),
                        _ => out.corners,
                    };
                }
                "font" => {
                    if let Some(dec) = pct_decode(v) {
                        let clean = dec.trim();
                        if !clean.is_empty() && !clean.chars().any(|c| c.is_control()) {
                            out.font = Some(clean.to_string());
                        }
                    }
                }
                "aurora" => match v {
                    "0" => out.aurora = Some(false),
                    "1" => out.aurora = Some(true),
                    _ => {}
                },
                "icon_var" => {
                    out.icon_var = match v.to_ascii_lowercase().as_str() {
                        "0" | "a" => Some(0),
                        "1" | "b" => Some(1),
                        "2" | "c" => Some(2),
                        _ => out.icon_var,
                    };
                }
                "tools" => {
                    if v.eq_ignore_ascii_case("bar") {
                        out.tools = Some(OwnStyle::Bar);
                    } else if v.eq_ignore_ascii_case("windows") {
                        out.tools = Some(OwnStyle::Windows);
                    } else if let Some(st) = ALL.into_iter().find(|s| s.name().eq_ignore_ascii_case(v)) {
                        out.tools = Some(OwnStyle::Fixed(st));
                    }
                }
                _ => {}
            }
        }
        out
    }
}

fn pct_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for b in s.bytes() {
        if matches!(b, b'%' | b';' | b'=' | b'\t' | b'\r' | b'\n') {
            out.push_str(&format!("%{b:02X}"));
        } else {
            out.push(b as char);
        }
    }
    out
}

fn pct_decode(s: &str) -> Option<String> {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        if bytes[i] == b'%' {
            if i + 2 >= bytes.len() {
                return None;
            }
            let hi = (bytes[i + 1] as char).to_digit(16)?;
            let lo = (bytes[i + 2] as char).to_digit(16)?;
            out.push(((hi << 4) | lo) as u8);
            i += 3;
        } else {
            out.push(bytes[i]);
            i += 1;
        }
    }
    String::from_utf8(out).ok()
}

#[cfg(test)]
mod tests {
    use super::super::Style;
    use super::*;

    #[test]
    fn empty_extra_is_empty_and_formats_empty() {
        let e = ThemeExtra::default();
        assert!(e.is_empty());
        assert_eq!(e.format(), "");
        assert_eq!(ThemeExtra::parse(""), e);
    }

    #[test]
    fn full_extra_round_trips_and_preserves_special_font_chars() {
        let e = ThemeExtra {
            corners: Some(Corners::Square),
            font: Some("My;Font=100%".into()),
            aurora: Some(false),
            icon_var: Some(1),
            tools: Some(OwnStyle::Fixed(Style::Lagoon)),
        };
        assert!(!e.is_empty());
        let text = e.format();
        assert!(!text.contains(['\t', '\r', '\n']));
        assert!(text.contains("font=My%3BFont%3D100%25"));
        assert_eq!(ThemeExtra::parse(&text), e);
    }

    #[test]
    fn unknown_keys_and_malformed_values_are_ignored_without_panicking() {
        let parsed = ThemeExtra::parse("future=123;corners=oval;aurora=maybe;icon_var=9;tools=unknown;font=%ZZ;corners=round;aurora=1;icon_var=b;tools=windows");
        assert_eq!(parsed.corners, Some(Corners::Round));
        assert_eq!(parsed.font, None);
        assert_eq!(parsed.aurora, Some(true));
        assert_eq!(parsed.icon_var, Some(1));
        assert_eq!(parsed.tools, Some(OwnStyle::Windows));
        assert_eq!(ThemeExtra::parse(";;;===;%"), ThemeExtra::default());
    }
}
