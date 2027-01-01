//! Cores, fonte e cantos da barra do WinRust, resolvidos via `winrust_common::style`.
use crate::bars;
use windows::{Win32::System::Registry::*, core::*};
use winrust_common::style::{self, CornerMode, FontSpec, ResolvedTheme, Style, UserOverrides};

#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct Rgb(pub u8, pub u8, pub u8);

#[derive(Clone, PartialEq, Debug, Default)]
pub struct Theme {
    pub bg: Rgb,
    pub line: Rgb,
    pub hover: Rgb,
    pub accent: Rgb,
    pub text: Rgb,
    pub dim: Rgb,
    pub square: bool,
    pub fonts: Vec<String>,
}

fn colorref(c: u32) -> Rgb {
    Rgb(c as u8, (c >> 8) as u8, (c >> 16) as u8)
}

fn light(value: PCWSTR, normal: bool) -> bool {
    let (mut v, mut n) = (0u32, 4u32);
    let key = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize");
    let r = unsafe { RegGetValueW(HKEY_CURRENT_USER, key, value, RRF_RT_REG_DWORD, None, Some(&mut v as *mut _ as _), Some(&mut n)) };
    if r.is_ok() { v != 0 } else { normal }
}

fn push_unique(list: &mut Vec<String>, face: &str) {
    let trimmed = face.trim();
    if !trimmed.is_empty() && !list.iter().any(|s| s.eq_ignore_ascii_case(trimmed)) {
        list.push(trimmed.to_string());
    }
}

fn fonts_for(font: &FontSpec, resolved_face: &str) -> Vec<String> {
    let mut fonts = Vec::new();
    match font {
        FontSpec::Monospace => push_unique(&mut fonts, "Consolas"),
        FontSpec::Tahoma => push_unique(&mut fonts, "Tahoma"),
        FontSpec::Inter => {
            push_unique(&mut fonts, resolved_face);
            push_unique(&mut fonts, "Inter");
            push_unique(&mut fonts, "Segoe UI Variable Text");
        }
        FontSpec::Custom(name) => {
            for part in name.split(',') {
                push_unique(&mut fonts, part);
            }
            push_unique(&mut fonts, "Segoe UI Variable Text");
        }
        FontSpec::SystemSans => {
            push_unique(&mut fonts, resolved_face);
            push_unique(&mut fonts, "Segoe UI Variable Text");
        }
    }
    push_unique(&mut fonts, "Segoe UI");
    fonts
}

/// Converts a `ResolvedTheme` snapshot and UI face into the widget's `Theme`.
pub(crate) fn from_resolved(r: &ResolvedTheme, face: &str) -> Theme {
    let p = r.pal;
    Theme {
        bg: colorref(p.bg),
        line: colorref(p.line),
        hover: colorref(p.hover),
        accent: colorref(p.accent),
        text: colorref(p.text),
        dim: colorref(p.dim),
        square: r.corners == CornerMode::Square,
        fonts: fonts_for(&r.font, face),
    }
}

pub fn load() -> Theme {
    if !bars::winrust() {
        let fallback = if light(w!("SystemUsesLightTheme"), false) { Style::Win11Light } else { Style::Win11Dark };
        let empty = UserOverrides::default();
        let r = style::resolve(fallback, &empty, &empty, false);
        return from_resolved(&r, "Segoe UI Variable Text");
    }
    style::reload();
    let r = style::resolved_bar();
    from_resolved(&r, style::ui_face())
}

#[cfg(test)]
mod tests {
    use super::*;
    use winrust_common::style::{ALL, PALS, rgb};

    #[test]
    fn covers_all_styles_including_sakura_lagoon_caelestia_and_classics() {
        let empty = UserOverrides::default();
        assert_eq!(ALL.len(), 21);
        for (idx, s) in ALL.into_iter().enumerate() {
            let r = style::resolve(s, &empty, &empty, false);
            let t = from_resolved(&r, "Segoe UI");
            assert_eq!(t.bg, colorref(PALS[idx].bg), "bg mismatch for {s:?}");
            assert_eq!(t.accent, colorref(PALS[idx].accent), "accent mismatch for {s:?}");
            assert_eq!(t.text, colorref(PALS[idx].text), "text mismatch for {s:?}");
            assert_eq!(t.square, r.corners == CornerMode::Square, "square mismatch for {s:?}");
            assert!(!t.fonts.is_empty(), "fonts empty for {s:?}");
        }
        for special in [
            Style::Sakura,
            Style::Lagoon,
            Style::Caelestia,
            Style::WinXpClassic,
            Style::Win7Classic,
            Style::Win8Classic,
            Style::Win81Classic,
            Style::Win10Classic,
            Style::Win11Classic,
        ] {
            let r = style::resolve(special, &empty, &empty, false);
            let t = from_resolved(&r, "Segoe UI");
            assert_eq!(t.accent, colorref(r.pal.accent));
        }
    }

    #[test]
    fn respects_user_overrides_for_colors_corners_and_font() {
        let empty = UserOverrides::default();
        let mut custom = [u32::MAX; 8];
        custom[0] = rgb(10, 20, 30);
        custom[4] = rgb(250, 100, 50);
        let overrides = UserOverrides {
            custom_colors: Some(custom),
            corners: Some(CornerMode::Square),
            font: Some(FontSpec::Custom("Fira Code".into())),
            ..Default::default()
        };
        let r = style::resolve(Style::Sakura, &empty, &overrides, false);
        let t = from_resolved(&r, "Fira Code");
        assert_eq!(t.bg, Rgb(10, 20, 30));
        assert_eq!(t.accent, Rgb(250, 100, 50));
        assert!(t.square);
        assert_eq!(t.fonts.first().map(String::as_str), Some("Fira Code"));
        assert!(t.fonts.iter().any(|f| f == "Segoe UI"));
    }
}
