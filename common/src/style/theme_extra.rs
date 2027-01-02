//! Optional 5th-column attributes for saved `Theme` templates (`themes.txt` and `WINRUST-LOOK-1:` codes).
//!
//! Format: `;`-separated `key=value` pairs after the 4th TAB column (omitted when all fields are `None`,
//! keeping 4-column legacy lines byte-identical). Unknown keys and invalid values are silently ignored.
//!
//! Scope note: `corners`, `font`, `icon_var`, `explorer_look`, `side`, `bar_size`, `icon_size`,
//! `align_left`, `start_left`, and `floating` are shared `%ProgramData%\WinRust` settings, while
//! `aurora`, `flat_bar`, and `tools` are per-user (`%APPDATA%`) preferences carried inside a shared template.
//! `Theme::apply()` applies all shared settings plus `tools`; `aurora` (`settings-no-aurora.txt`) and
//! `flat_bar` (`topbar-flat.txt`) are applied by `rust-settings` while `topbar` ignores `aurora`.

use super::{ALL, BAR_SIZES, Corners, ICON_SIZES, OwnStyle, SIDES, Side};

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
    /// Rust Explorer icon look (`0` = WinRust, `1` = blue folder, `2` = Windows).
    pub explorer_look: Option<u8>,
    /// Per-user `wintools` theme preference (`bar`, `windows`, or a `Style` name).
    pub tools: Option<OwnStyle>,
    /// Taskbar screen edge (`bottom`, `top`, `left`, `right`).
    pub side: Option<Side>,
    /// Taskbar size preset (`0..=3`, see `BAR_SIZES`).
    pub bar_size: Option<u8>,
    /// Taskbar icon scale percent (`50..=100`, see `ICON_SIZES`).
    pub icon_size: Option<u8>,
    /// App buttons aligned left (`1`) or centered (`0`).
    pub align_left: Option<bool>,
    /// Start button pinned in the corner (`1`) or with the apps (`0`).
    pub start_left: Option<bool>,
    /// Floating taskbar appearance (`0` or `1`).
    pub floating: Option<bool>,
    /// Per-user `topbar` flat-bar toggle (`%APPDATA%\topbar-flat.txt`, `0` or `1`).
    pub flat_bar: Option<bool>,
}

impl ThemeExtra {
    pub fn is_empty(&self) -> bool {
        self.corners.is_none()
            && self.font.is_none()
            && self.aurora.is_none()
            && self.icon_var.is_none()
            && self.explorer_look.is_none()
            && self.tools.is_none()
            && self.side.is_none()
            && self.bar_size.is_none()
            && self.icon_size.is_none()
            && self.align_left.is_none()
            && self.start_left.is_none()
            && self.floating.is_none()
            && self.flat_bar.is_none()
    }

    /// Returns `true` when any taskbar-layout or Explorer-icon field is set in this extra payload.
    pub fn has_layout_changes(&self) -> bool {
        self.explorer_look.is_some()
            || self.side.is_some()
            || self.bar_size.is_some()
            || self.icon_size.is_some()
            || self.align_left.is_some()
            || self.start_left.is_some()
            || self.floating.is_some()
            || self.flat_bar.is_some()
    }

    pub(super) fn format(&self) -> String {
        let mut parts = Vec::new();
        let flag = |parts: &mut Vec<String>, k: &str, v: Option<bool>| {
            if let Some(b) = v { parts.push(format!("{k}={}", u8::from(b))); }
        };
        if let Some(c) = self.corners {
            let name = match c { Corners::Style => "style", Corners::Round => "round", Corners::Square => "square" };
            parts.push(format!("corners={name}"));
        }
        if let Some(f) = self.font.as_deref() {
            parts.push(format!("font={}", pct_encode(f.trim())));
        }
        flag(&mut parts, "aurora", self.aurora);
        if let Some(v) = self.icon_var { parts.push(format!("icon_var={}", v.min(2))); }
        if let Some(v) = self.explorer_look { parts.push(format!("explorer_look={}", v.min(2))); }
        if let Some(t) = self.tools { parts.push(format!("tools={}", t.name())); }
        if let Some(s) = self.side { parts.push(format!("side={}", s.name())); }
        if let Some(v) = self.bar_size.filter(|v| BAR_SIZES.contains(v)) { parts.push(format!("bar_size={v}")); }
        if let Some(v) = self.icon_size.filter(|v| ICON_SIZES.contains(v)) { parts.push(format!("icon_size={v}")); }
        flag(&mut parts, "align_left", self.align_left);
        flag(&mut parts, "start_left", self.start_left);
        flag(&mut parts, "floating", self.floating);
        flag(&mut parts, "flat_bar", self.flat_bar);
        parts.join(";")
    }

    pub(super) fn parse(s: &str) -> Self {
        let mut out = Self::default();
        let parse_bool = |v: &str| match v { "0" => Some(false), "1" => Some(true), _ => None };
        for pair in s.split(';') {
            let Some((k, v)) = pair.split_once('=') else { continue };
            let (k, v) = (k.trim(), v.trim());
            match k {
                "corners" => match v.to_ascii_lowercase().as_str() {
                    "style" => out.corners = Some(Corners::Style),
                    "round" => out.corners = Some(Corners::Round),
                    "square" => out.corners = Some(Corners::Square),
                    _ => {}
                },
                "font" => if let Some(dec) = pct_decode(v) {
                    let clean = dec.trim();
                    if !clean.chars().any(|c| c.is_control()) {
                        out.font = Some(clean.to_string());
                    }
                },
                "aurora" => if let Some(b) = parse_bool(v) { out.aurora = Some(b); },
                "icon_var" => match v.to_ascii_lowercase().as_str() {
                    "0" | "a" => out.icon_var = Some(0),
                    "1" | "b" => out.icon_var = Some(1),
                    "2" | "c" => out.icon_var = Some(2),
                    _ => {}
                },
                "explorer_look" => if let Ok(n) = v.parse::<u8>() && n <= 2 { out.explorer_look = Some(n); },
                "tools" => {
                    if v.eq_ignore_ascii_case("bar") {
                        out.tools = Some(OwnStyle::Bar);
                    } else if v.eq_ignore_ascii_case("windows") {
                        out.tools = Some(OwnStyle::Windows);
                    } else if let Some(st) = ALL.into_iter().find(|s| s.name().eq_ignore_ascii_case(v)) {
                        out.tools = Some(OwnStyle::Fixed(st));
                    }
                }
                "side" => if let Some(side) = SIDES.into_iter().find(|s| s.name().eq_ignore_ascii_case(v)) { out.side = Some(side); },
                "bar_size" => if let Ok(n) = v.parse::<u8>() && BAR_SIZES.contains(&n) { out.bar_size = Some(n); },
                "icon_size" => if let Ok(n) = v.parse::<u8>() && ICON_SIZES.contains(&n) { out.icon_size = Some(n); },
                "align_left" => if let Some(b) = parse_bool(v) { out.align_left = Some(b); },
                "start_left" => if let Some(b) = parse_bool(v) { out.start_left = Some(b); },
                "floating" => if let Some(b) = parse_bool(v) { out.floating = Some(b); },
                "flat_bar" => if let Some(b) = parse_bool(v) { out.flat_bar = Some(b); },
                _ => {}
            }
        }
        out
    }
}

fn pct_encode(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        if matches!(ch, '%' | ';' | '=' | '\t' | '\r' | '\n') {
            let mut buf = [0u8; 4];
            for b in ch.encode_utf8(&mut buf).bytes() {
                out.push_str(&format!("%{b:02X}"));
            }
        } else {
            out.push(ch);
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
            font: Some("微软雅黑;ПТ=100%".into()),
            aurora: Some(false),
            icon_var: Some(1),
            explorer_look: Some(2),
            tools: Some(OwnStyle::Fixed(Style::Lagoon)),
            side: Some(Side::Top),
            bar_size: Some(2),
            icon_size: Some(80),
            align_left: Some(true),
            start_left: Some(false),
            floating: Some(true),
            flat_bar: Some(true),
        };
        assert!(!e.is_empty());
        let text = e.format();
        assert!(!text.contains(['\t', '\r', '\n']));
        assert!(text.contains("font=微软雅黑%3BПТ%3D100%25"));
        assert_eq!(ThemeExtra::parse(&text), e);
    }

    #[test]
    fn unknown_keys_and_malformed_values_are_ignored_without_panicking() {
        let parsed = ThemeExtra::parse("future=123;corners=oval;aurora=maybe;icon_var=9;explorer_look=7;side=diag;bar_size=99;icon_size=77;align_left=yes;start_left=2;floating=x;flat_bar=nope;tools=unknown;font=%ZZ;corners=round;aurora=1;icon_var=b;explorer_look=1;side=left;bar_size=3;icon_size=70;align_left=0;start_left=1;floating=0;flat_bar=1;tools=windows");
        assert_eq!(parsed.corners, Some(Corners::Round));
        assert_eq!(parsed.font, None);
        assert_eq!(parsed.aurora, Some(true));
        assert_eq!(parsed.icon_var, Some(1));
        assert_eq!(parsed.explorer_look, Some(1));
        assert_eq!(parsed.tools, Some(OwnStyle::Windows));
        assert_eq!(parsed.side, Some(Side::Left));
        assert_eq!(parsed.bar_size, Some(3));
        assert_eq!(parsed.icon_size, Some(70));
        assert_eq!(parsed.align_left, Some(false));
        assert_eq!(parsed.start_left, Some(true));
        assert_eq!(parsed.floating, Some(false));
        assert_eq!(parsed.flat_bar, Some(true));
        assert_eq!(ThemeExtra::parse(";;;===;%"), ThemeExtra::default());
    }

    #[test]
    fn three_state_font_round_trips_on_the_wire() {
        // None = unchanged (omitted on the wire)
        let unchanged = ThemeExtra::default();
        assert_eq!(unchanged.format(), "");
        assert_eq!(ThemeExtra::parse(&unchanged.format()).font, None);

        // Some("") = explicit reset to default UI font (serialized as `font=`)
        let cleared = ThemeExtra { font: Some(String::new()), ..Default::default() };
        assert!(!cleared.is_empty());
        assert_eq!(cleared.format(), "font=");
        assert_eq!(ThemeExtra::parse("font=").font, Some(String::new()));
        assert_eq!(ThemeExtra::parse("corners=round;font=;aurora=1").font, Some(String::new()));

        // Some("Segoe UI") = explicit font family
        let named = ThemeExtra { font: Some("Segoe UI".into()), ..Default::default() };
        assert_eq!(named.format(), "font=Segoe UI");
        assert_eq!(ThemeExtra::parse(&named.format()).font.as_deref(), Some("Segoe UI"));
    }

    #[test]
    fn has_layout_changes_distinguishes_appearance_from_taskbar_layout() {
        let appearance_only = ThemeExtra {
            corners: Some(Corners::Square),
            font: Some(String::new()),
            aurora: Some(false),
            icon_var: Some(1),
            tools: Some(OwnStyle::Windows),
            ..Default::default()
        };
        assert!(!appearance_only.has_layout_changes());
        assert!(ThemeExtra { side: Some(Side::Top), ..Default::default() }.has_layout_changes());
        assert!(ThemeExtra { bar_size: Some(2), ..Default::default() }.has_layout_changes());
        assert!(ThemeExtra { icon_size: Some(80), ..Default::default() }.has_layout_changes());
        assert!(ThemeExtra { align_left: Some(true), ..Default::default() }.has_layout_changes());
        assert!(ThemeExtra { start_left: Some(true), ..Default::default() }.has_layout_changes());
        assert!(ThemeExtra { floating: Some(true), ..Default::default() }.has_layout_changes());
        assert!(ThemeExtra { flat_bar: Some(true), ..Default::default() }.has_layout_changes());
        assert!(ThemeExtra { explorer_look: Some(1), ..Default::default() }.has_layout_changes());
    }
}
