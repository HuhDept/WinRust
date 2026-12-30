//! Windows 8.1 Metro-style Start menu: flat square tiles, sharp 0 px geometry, header search/power,
//! and an All Apps alphabetical toggle view.

use super::*;
use crate::mac::draw_icon;
use crate::fly::tiles_engine::{FlowAxis, TileSize, pack_tiles};
use winrust_common::style::Pal;

/// Panel logical dimensions (px).
pub(crate) const METRO_W: i32 = 680;
pub(crate) const METRO_MIN_H: i32 = 380;
pub(crate) const METRO_MAX_H: i32 = 580;

/// Structural logical metrics (px), all strictly square (0 px corner radius).
pub(super) const MARGIN: i32 = 28;
pub(super) const HEADER_H: i32 = 68;
pub(super) const SEARCH_BAR_H: i32 = 40;
pub(super) const SEARCH_BAR_GAP: i32 = 10;
pub(super) const FOOTER_H: i32 = 48;
pub(super) const HEADER_BTN: i32 = 36;
pub(super) const HEADER_BTN_GAP: i32 = 8;

/// Tile grid metrics (logical px).
pub(super) const TILE_COLS: usize = 4;
pub(super) const TILE_GAP: i32 = 8;
pub(super) const TILE_H: i32 = 96;
pub(super) const FALLBACK_TILE_CAP: usize = 16;

/// All Apps & search list metrics (logical px).
pub(super) const LETTER_BOX: i32 = 28;
pub(super) const LETTER_GAP: i32 = 10;
pub(super) const APP_ROW_H: i32 = 40;
pub(super) const APP_COL_GAP: i32 = 16;
pub(super) const ALL_APPS_COLS: usize = 2;

/// Power dropdown metrics (logical px).
pub(super) const POWER_MENU_W: i32 = 192;
pub(super) const POWER_ROW_H: i32 = 36;
pub(super) const POWER_MENU_PAD: i32 = 4;

thread_local! {
    static ALL_APPS: Cell<bool> = const { Cell::new(false) };
    static SEARCH_OPEN: Cell<bool> = const { Cell::new(false) };
    static SCREEN_LOGICAL: Cell<(i32, i32)> = const { Cell::new((0, 0)) };
    static CUSTOM_SIZES: std::cell::RefCell<std::collections::HashMap<usize, TileSize>> =
        const { std::cell::RefCell::new(std::collections::HashMap::new()) };
}

/// Custom Live Tile size override for tile `i`, if the user resized it (Small/Medium/Wide/Large).
pub(crate) fn custom_tile_size(i: usize) -> Option<TileSize> {
    CUSTOM_SIZES.with(|m| m.borrow().get(&i).copied())
}

/// Sets (`Some`) or clears (`None`) a tile's size override and repaints an open Start.
#[allow(dead_code)] // wired to the tiles' context menu in the next phase
pub(crate) fn set_custom_tile_size(i: usize, s: Option<TileSize>) {
    CUSTOM_SIZES.with(|m| match s {
        Some(s) => {
            m.borrow_mut().insert(i, s);
        }
        None => {
            m.borrow_mut().remove(&i);
        }
    });
    if crate::fly::is_open(crate::fly::Kind::Start) {
        unsafe { crate::fly::invalidate() };
    }
}

pub(crate) fn reset_state() {
    ALL_APPS.set(false);
    SEARCH_OPEN.set(false);
}

pub(crate) fn set_screen_logical(w: i32, h: i32) {
    SCREEN_LOGICAL.set((w.max(0), h.max(0)));
}

pub(crate) fn screen_w_or_default() -> i32 {
    let w = SCREEN_LOGICAL.get().0;
    if w > 0 { w } else { METRO_W }
}

pub(crate) fn screen_h_or_default() -> i32 {
    let h = SCREEN_LOGICAL.get().1;
    if h > 0 { h } else { METRO_MAX_H }
}

pub(crate) fn all_apps() -> bool { ALL_APPS.get() }
pub(crate) fn set_all_apps(v: bool) { ALL_APPS.set(v); }
pub(crate) fn toggle_all_apps() -> bool {
    let next = !ALL_APPS.get();
    ALL_APPS.set(next);
    next
}

pub(crate) fn search_open() -> bool { SEARCH_OPEN.get() }
pub(crate) fn set_search_open(v: bool) { SEARCH_OPEN.set(v); }
pub(crate) fn toggle_search() -> bool {
    let next = !SEARCH_OPEN.get();
    SEARCH_OPEN.set(next);
    next
}

/// Deep Windows 8 Metro Start surface used whenever the host theme is light.
pub(crate) const METRO_LIGHT_BG: u32 = rgb(0x10, 0x2B, 0x4E);
pub(crate) const METRO_TEXT: u32 = rgb(0xFF, 0xFF, 0xFF);
pub(crate) const METRO_DIM: u32 = rgb(0xC8, 0xD8, 0xEC);

/// Resolved Metro Start surface and accent colours with guaranteed WCAG AA contrast.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct MetroPalette {
    pub(crate) bg: u32,
    pub(crate) card_bg: u32,
    pub(crate) text: u32,
    pub(crate) dim: u32,
    pub(crate) accent: u32,
    pub(crate) accent_hot: u32,
    pub(crate) on_accent: u32,
}

/// WCAG 2.1 relative luminance of a GDI COLORREF (`0x00BBGGRR`), in `0.0..=1.0`.
pub(crate) fn relative_luminance(c: u32) -> f64 {
    let chan = |v: u8| {
        let s = f64::from(v) / 255.0;
        if s <= 0.03928 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
    };
    let r = chan((c & 0xFF) as u8);
    let g = chan(((c >> 8) & 0xFF) as u8);
    let b = chan(((c >> 16) & 0xFF) as u8);
    0.2126 * r + 0.7152 * g + 0.0722 * b
}

/// WCAG 2.1 contrast ratio between two COLORREFs (`1.0..=21.0`).
pub(crate) fn contrast_ratio(a: u32, b: u32) -> f64 {
    let (la, lb) = (relative_luminance(a), relative_luminance(b));
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// Ensures an accent fill paired with white text meets WCAG AA (>= 4.5:1), darkening bright accents such as `#00ADEF`.
pub(crate) fn metro_accent(raw_accent: u32) -> (u32, u32) {
    if contrast_ratio(raw_accent, METRO_TEXT) >= 4.5 {
        return (raw_accent, METRO_TEXT);
    }
    let anchor = rgb(0x04, 0x1E, 0x42);
    for step in 1..=20 {
        let cand = mix(raw_accent, anchor, step as f32 * 0.05);
        if contrast_ratio(cand, METRO_TEXT) >= 4.5 {
            return (cand, METRO_TEXT);
        }
    }
    (rgb(0x09, 0x4A, 0xB2), METRO_TEXT)
}

/// Computes the Metro Start screen palette for any active theme (light themes use deep Metro blue, never bright white).
pub(crate) fn metro_palette(p: &Pal, is_light: bool) -> MetroPalette {
    let bg = if is_light || relative_luminance(p.bg) > 0.10 {
        METRO_LIGHT_BG
    } else {
        mix(p.bg, METRO_LIGHT_BG, 0.28)
    };
    let card_bg = mix(bg, rgb(0, 0, 0), 0.24);
    let (accent, on_accent) = metro_accent(p.accent);
    let lighter = mix(accent, METRO_TEXT, 0.10);
    let accent_hot = if contrast_ratio(lighter, on_accent) >= 4.5 { lighter } else { mix(accent, rgb(0, 0, 0), 0.14) };
    MetroPalette { bg, card_bg, text: METRO_TEXT, dim: METRO_DIM, accent, accent_hot, on_accent }
}

/// Authentic Windows 8 Metro Live Tile 2-stop horizontal gradient pairs `(left, right)` in COLORREF (`0x00BBGGRR`).
pub(crate) const METRO_TILE_GRADIENTS: [(u32, u32); 8] = [
    (rgb(0x00, 0x82, 0x99), rgb(0x00, 0xA0, 0xB1)), // Teal
    (rgb(0x26, 0x72, 0xEC), rgb(0x2E, 0x8D, 0xEF)), // Blue
    (rgb(0x8C, 0x00, 0x95), rgb(0xA7, 0x00, 0xAE)), // Purple
    (rgb(0x51, 0x33, 0xAB), rgb(0x64, 0x3E, 0xBF)), // Dark Purple
    (rgb(0xAC, 0x19, 0x3D), rgb(0xBF, 0x1E, 0x4B)), // Red
    (rgb(0xD2, 0x47, 0x26), rgb(0xDC, 0x57, 0x2E)), // Orange
    (rgb(0x00, 0x8A, 0x00), rgb(0x00, 0xA6, 0x00)), // Green
    (rgb(0x09, 0x4A, 0xB2), rgb(0x0A, 0x5B, 0xC4)), // Sky
];

/// Deterministic 2-stop horizontal tile gradient from `seed` (app path or name), keeping high contrast for white labels.
pub(crate) fn tile_gradient(seed: &str, accent: u32) -> (u32, u32) {
    let mut h: u32 = 2166136261;
    for b in seed.as_bytes() {
        h ^= u32::from(b.to_ascii_lowercase());
        h = h.wrapping_mul(16777619);
    }
    let idx = (h as usize) % (METRO_TILE_GRADIENTS.len() + 1);
    if idx == METRO_TILE_GRADIENTS.len() {
        let (left, _) = metro_accent(mix(accent, rgb(16, 24, 40), 0.25));
        let right = mix(left, METRO_TEXT, 0.10);
        (left, right)
    } else {
        METRO_TILE_GRADIENTS[idx]
    }
}

pub(crate) mod hit;
pub(crate) mod layout;
mod paint;
mod paint_body;

pub(crate) use hit::{metro_activate_sel, metro_item_count, metro_max_scroll, metro_move_sel, metro_pin_count};
pub(in crate::fly) use hit::metro_rects;
pub(crate) use layout::{custom_tile_sizes, power_menu_rows, viewport_bottom, viewport_top};
pub(crate) use paint::paint_start_metro;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tile_gradient_is_deterministic_and_case_insensitive() {
        let a = tile_gradient("C:\\Windows\\notepad.exe", rgb(0x00, 0xAD, 0xEF));
        let b = tile_gradient("c:\\windows\\NOTEPAD.EXE", rgb(0x00, 0xAD, 0xEF));
        assert_eq!(a, b);
        assert_ne!(a.0, a.1);
    }

    #[test]
    fn metro_palette_avoids_bright_white_and_meets_wcag_aa() {
        let win8_light = Pal {
            bg: rgb(0xFF, 0xFF, 0xFF),
            line: rgb(0xD9, 0xD9, 0xD9),
            hover: rgb(0xE5, 0xF3, 0xFB),
            active: rgb(0xCC, 0xE8, 0xFF),
            accent: rgb(0x00, 0xAD, 0xEF),
            text: rgb(0x00, 0x00, 0x00),
            dim: rgb(0x5A, 0x5A, 0x5A),
        };
        let mp = metro_palette(&win8_light, true);
        assert_eq!(mp.bg, METRO_LIGHT_BG);
        assert_eq!(mp.text, METRO_TEXT);
        assert_eq!(mp.dim, METRO_DIM);
        assert!(contrast_ratio(mp.bg, mp.text) >= 4.5);
        assert!(contrast_ratio(mp.bg, mp.dim) >= 4.5);
        assert!(contrast_ratio(mp.card_bg, mp.text) >= 4.5);
        assert!(contrast_ratio(mp.accent, mp.on_accent) >= 4.5);
        assert!(contrast_ratio(mp.accent_hot, mp.on_accent) >= 4.5);

        let dark_pal = Pal {
            bg: rgb(32, 32, 32),
            line: rgb(59, 59, 59),
            hover: rgb(42, 42, 42),
            active: rgb(51, 51, 51),
            accent: rgb(96, 205, 255),
            text: rgb(255, 255, 255),
            dim: rgb(157, 157, 157),
        };
        let mp_dark = metro_palette(&dark_pal, false);
        assert_ne!(mp_dark.bg, rgb(255, 255, 255));
        assert!(contrast_ratio(mp_dark.bg, mp_dark.text) >= 4.5);
        assert!(contrast_ratio(mp_dark.bg, mp_dark.dim) >= 4.5);
        assert!(contrast_ratio(mp_dark.accent, mp_dark.on_accent) >= 4.5);
        assert!(contrast_ratio(mp_dark.accent_hot, mp_dark.on_accent) >= 4.5);
    }

    #[test]
    fn state_toggles_and_resets_cleanly() {
        reset_state();
        assert!(!all_apps());
        assert!(!search_open());
        assert!(toggle_all_apps());
        assert!(all_apps());
        assert!(toggle_search());
        assert!(search_open());
        reset_state();
        assert!(!all_apps());
        assert!(!search_open());
    }
}
