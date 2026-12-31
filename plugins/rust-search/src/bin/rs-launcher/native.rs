//! Windows 11 (24H2) Fluent tokens and pure helpers for the Alt+Space search card.
//!
//! The card keeps its own Windows colours (as the Task Manager does) instead of the WinRust style:
//! surfaces, text, accent and radii come from Windows 11 dark/light Fluent values, and the theme
//! follows Windows' app mode (`AppsUseLightTheme`). Cards, menus and the store windows that share
//! this crate keep their own WinRust palette (`c_*` in `state.rs`).
use crate::*;
use std::cell::Cell;

/// One set of Fluent colours, as plain RGB.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Palette {
    pub(crate) bg: Rgb,          // window surface #202020 / #F3F3F3
    pub(crate) border: Rgb,      // 1 px outer frame #303030 / #D6D6D6
    pub(crate) field: Rgb,       // search box fill #2D2D2D / #FFFFFF
    pub(crate) field_line: Rgb,  // focused bottom rule 2 px, accent
    pub(crate) text: Rgb,        // primary #FFFFFF / #1A1A1A
    pub(crate) dim: Rgb,         // secondary text and placeholder #CDCDCD / #5D5D5D
    pub(crate) faint: Rgb,       // hints, tertiary #8F8F8F / #767676
    pub(crate) accent: Rgb,      // Win11 dark accent #60CDFF / light #0067C0 (caret, indicator, matched text, accent buttons)
    pub(crate) sel: Rgb,         // selected row pill (white 6 % over bg) #2D2D2D / #E4E4E4
    pub(crate) chip: Rgb,        // search history chip #2D2D2D / #E6E6E6
    pub(crate) divider: Rgb,     // footer rule #2E2E2E / #E0E0E0
    pub(crate) scroll: Rgb,      // slim scrollbar thumb #7A7A7A / #9A9A9A
    pub(crate) menu_bg: Rgb,     // flyout #2C2C2C / #FFFFFF
    pub(crate) menu_border: Rgb, // flyout edge #404040 / #D0D0D0
    pub(crate) menu_hot: Rgb,    // hot menu item #3A3A3A / #F0F0F0
    pub(crate) danger: Rgb,      // destructive action #FF99A4 / #C42B1C
    pub(crate) input_sel: Rgb,   // selected text in the field #386379 / #BDD8EF
    pub(crate) on_accent: Rgb,   // text on an accent-filled button #000000 / #FFFFFF
}

/// Windows 11 dark mode (the Fluent 2 dark tokens: #202020 surface, #2D2D2D field, #CDCDCD secondary, #60CDFF accent,
/// #000000 ink on accent — the same accent as WinRust's Windows 11 dark style, slightly softer and less cyan than the
/// Task Manager's #4CC2FF indicator).
pub(crate) const DARK: Palette = Palette {
    bg: (0x20, 0x20, 0x20),
    border: (0x30, 0x30, 0x30),
    field: (0x2D, 0x2D, 0x2D),
    field_line: (0x60, 0xCD, 0xFF),
    text: (0xFF, 0xFF, 0xFF),
    dim: (0xCD, 0xCD, 0xCD),
    faint: (0x8F, 0x8F, 0x8F),
    accent: (0x60, 0xCD, 0xFF),
    sel: (0x2D, 0x2D, 0x2D),
    chip: (0x2D, 0x2D, 0x2D),
    divider: (0x2E, 0x2E, 0x2E),
    scroll: (0x7A, 0x7A, 0x7A),
    menu_bg: (0x2C, 0x2C, 0x2C),
    menu_border: (0x40, 0x40, 0x40),
    menu_hot: (0x3A, 0x3A, 0x3A),
    danger: (0xFF, 0x99, 0xA4),
    input_sel: (0x38, 0x63, 0x79),
    on_accent: (0x00, 0x00, 0x00),
};

/// Windows 11 light mode: light grey surface, white field, dark text, #0067C0 accent.
pub(crate) const LIGHT: Palette = Palette {
    bg: (0xF3, 0xF3, 0xF3),
    border: (0xD6, 0xD6, 0xD6),
    field: (0xFF, 0xFF, 0xFF),
    field_line: (0x00, 0x67, 0xC0),
    text: (0x1A, 0x1A, 0x1A),
    dim: (0x5D, 0x5D, 0x5D),
    faint: (0x76, 0x76, 0x76),
    accent: (0x00, 0x67, 0xC0),
    sel: (0xE4, 0xE4, 0xE4),
    chip: (0xE6, 0xE6, 0xE6),
    divider: (0xE0, 0xE0, 0xE0),
    scroll: (0x9A, 0x9A, 0x9A),
    menu_bg: (0xFF, 0xFF, 0xFF),
    menu_border: (0xD0, 0xD0, 0xD0),
    menu_hot: (0xF0, 0xF0, 0xF0),
    danger: (0xC4, 0x2B, 0x1C),
    input_sel: (0xBD, 0xD8, 0xEF),
    on_accent: (0xFF, 0xFF, 0xFF),
};

thread_local!(static LIGHT_MODE: Cell<bool> = const { Cell::new(false) });

/// The palette for a given brightness. Pure: the tests use it directly.
pub(crate) fn palette(light: bool) -> Palette {
    if light { LIGHT } else { DARK }
}

pub(crate) fn is_light() -> bool {
    LIGHT_MODE.get()
}

/// Windows' app mode: `AppsUseLightTheme` under HKCU (dark when the value is 0 or missing, as Windows 11 ships it).
fn system_light() -> bool {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RegGetValueW};
    let (key, value) = (wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"), wide("AppsUseLightTheme"));
    let (mut data, mut size) = (0u32, 4u32);
    // RRF_RT_REG_DWORD = 0x10; a missing value reads as dark, which matches the default Windows 11 app mode.
    let rc = unsafe { RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), value.as_ptr(), 0x10, null_mut(), &mut data as *mut u32 as *mut _, &mut size) };
    rc == 0 && data != 0
}

/// Re-reads Windows' app mode and switches the palette; true when it changed (callers then re-apply the frame).
pub(crate) fn refresh_from_system() -> bool {
    let light = system_light();
    LIGHT_MODE.replace(light) != light
}

fn cur() -> Palette {
    palette(is_light())
}

pub(crate) fn n_bg() -> Rgb {
    cur().bg
}
pub(crate) fn n_border() -> Rgb {
    cur().border
}
pub(crate) fn n_field() -> Rgb {
    cur().field
}
pub(crate) fn n_field_line() -> Rgb {
    cur().field_line
}
pub(crate) fn n_text() -> Rgb {
    cur().text
}
pub(crate) fn n_dim() -> Rgb {
    cur().dim
}
pub(crate) fn n_faint() -> Rgb {
    cur().faint
}
pub(crate) fn n_accent() -> Rgb {
    cur().accent
}
pub(crate) fn n_sel() -> Rgb {
    cur().sel
}
pub(crate) fn n_chip() -> Rgb {
    cur().chip
}
pub(crate) fn n_divider() -> Rgb {
    cur().divider
}
pub(crate) fn n_scroll() -> Rgb {
    cur().scroll
}
pub(crate) fn n_menu_bg() -> Rgb {
    cur().menu_bg
}
pub(crate) fn n_menu_border() -> Rgb {
    cur().menu_border
}
pub(crate) fn n_menu_hot() -> Rgb {
    cur().menu_hot
}
pub(crate) fn n_danger() -> Rgb {
    cur().danger
}
pub(crate) fn n_input_sel() -> Rgb {
    cur().input_sel
}
pub(crate) fn n_on_accent() -> Rgb {
    cur().on_accent
}

/// UTF-16 ranges of `title` that match `query`, compared case-insensitively (one folded character at a time so the
/// ranges stay valid for `DrawTextW`/DirectWrite). Matches do not overlap; directly adjacent matches merge.
pub(crate) fn match_ranges(title: &str, query: &str) -> Vec<(usize, usize)> {
    let q: Vec<char> = query.trim().chars().map(fold).collect();
    if q.is_empty() {
        return Vec::new();
    }
    let mut off = 0usize;
    let chars: Vec<(char, usize)> = title
        .chars()
        .map(|c| {
            let at = off;
            off += c.len_utf16();
            (fold(c), at)
        })
        .collect();
    let mut out: Vec<(usize, usize)> = Vec::new();
    let mut i = 0;
    while i + q.len() <= chars.len() {
        if chars[i..i + q.len()].iter().map(|&(c, _)| c).eq(q.iter().copied()) {
            let start = chars[i].1;
            let end = chars[i + q.len() - 1].1 + orig_len(title, chars[i + q.len() - 1].1);
            match out.last_mut() {
                Some(last) if last.1 == start => last.1 = end,
                _ => out.push((start, end)),
            }
            i += q.len();
        } else {
            i += 1;
        }
    }
    out
}

/// First lowercase of a character; enough for the case-insensitive matching of names.
fn fold(c: char) -> char {
    c.to_lowercase().next().unwrap_or(c)
}

/// UTF-16 length of the original character starting at `at` (not its folded form).
fn orig_len(title: &str, at: usize) -> usize {
    title.get(at..).and_then(|s| s.chars().next()).map_or(1, char::len_utf16)
}

/// Slim scrollbar thumb: `(position, length)` as fractions of the track (0..=1), None while every row is shown.
/// `top` is the first visible row, `visible` the number of row slots, `total` the number of results.
pub(crate) fn scroll_thumb(top: usize, visible: usize, total: usize) -> Option<(f32, f32)> {
    if visible == 0 || total <= visible {
        return None;
    }
    let len = (visible as f32 / total as f32).max(0.08);
    let pos = (top as f32 / total as f32).min(1.0 - len).max(0.0);
    Some((pos, len))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palettes_match_windows_11_surfaces_and_flip_with_the_mode() {
        let d = palette(false);
        let l = palette(true);
        assert_eq!(d.bg, (0x20, 0x20, 0x20));
        assert_eq!(d.field, (0x2D, 0x2D, 0x2D));
        assert_eq!(d.accent, (0x60, 0xCD, 0xFF));
        assert_eq!(d.field_line, d.accent);
        assert_eq!(d.on_accent, (0x00, 0x00, 0x00));
        assert_eq!(d.dim, (0xCD, 0xCD, 0xCD));
        assert_eq!(l.bg, (0xF3, 0xF3, 0xF3));
        assert_eq!(l.field, (0xFF, 0xFF, 0xFF));
        assert_eq!(l.accent, (0x00, 0x67, 0xC0));
        // light text is dark, dark text is light, and the selection stands off its own surface
        let lum = |c: Rgb| c.0 as u32 + c.1 as u32 + c.2 as u32;
        assert!(lum(l.text) < lum(d.text));
        for p in [d, l] {
            assert_ne!(p.sel, p.bg);
            assert_ne!(p.field, p.bg);
            assert_ne!(p.menu_bg, p.menu_hot);
        }
    }

    #[test]
    fn match_ranges_find_every_occurrence_case_insensitively() {
        assert_eq!(match_ranges("Report_Final.PDF", "rep"), vec![(0, 3)]);
        assert_eq!(match_ranges("aREPORTreport", "report"), vec![(1, 13)], "adjacent matches merge into one run");
        assert_eq!(match_ranges("Документы.doc", "докум"), vec![(0, 5)]);
        assert_eq!(match_ranges("one two one", "ONE"), vec![(0, 3), (8, 11)]);
        assert_eq!(match_ranges("aaaa", "aa"), vec![(0, 4)], "non-overlapping pairs, merged when adjacent");
        assert_eq!(match_ranges("ababab", "ab"), vec![(0, 6)]);
        assert!(match_ranges("Report.txt", "  ").is_empty());
        assert!(match_ranges("Report.txt", "zzz").is_empty());
        assert!(match_ranges("short", "much longer query").is_empty());
    }

    #[test]
    fn match_ranges_count_utf16_units_of_wide_characters() {
        // 😀 is two UTF-16 units; the match after it starts at offset 2
        assert_eq!(match_ranges("😀file.txt", "file"), vec![(2, 6)]);
        // a supplementary character inside the match keeps its two units
        assert_eq!(match_ranges("a😀b", "😀b"), vec![(1, 4)]);
        assert_eq!(match_ranges("中文报告.docx", "报告"), vec![(2, 4)]);
    }

    #[test]
    fn scroll_thumb_shows_only_when_rows_are_hidden() {
        assert_eq!(scroll_thumb(0, 7, 7), None);
        assert_eq!(scroll_thumb(0, 7, 3), None);
        assert_eq!(scroll_thumb(0, 0, 10), None);
        let (pos, len) = scroll_thumb(0, 7, 14).unwrap();
        assert_eq!(pos, 0.0);
        assert!((len - 0.5).abs() < 1e-6);
        let (pos, len) = scroll_thumb(7, 7, 14).unwrap();
        assert!((pos + len - 1.0).abs() < 1e-6, "scrolled to the end: the thumb touches the bottom");
        let (small_pos, small_len) = scroll_thumb(1, 7, 1000).unwrap();
        assert!(small_len >= 0.08 && small_pos + small_len <= 1.0);
    }
}
