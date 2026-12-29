//! Windows 8.1 Metro-style Start menu: flat square tiles, sharp 0 px geometry, header search/power,
//! and an All Apps alphabetical toggle view.

use super::*;
use crate::mac::draw_icon;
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

/// Classic Windows 8.1 Metro solid tile palette (COLORREF 0x00BBGGRR).
const METRO_PALETTE: [u32; 8] = [
    rgb(0, 120, 215),   // Metro blue
    rgb(0, 130, 153),   // Teal
    rgb(0, 138, 0),     // Emerald green
    rgb(210, 71, 38),   // Orange
    rgb(81, 51, 171),   // Deep purple
    rgb(172, 25, 61),   // Magenta
    rgb(38, 114, 236),  // Cobalt
    rgb(9, 74, 178),    // Navy
];

/// Deterministic solid tile color from `seed` (app path or name), keeping high contrast for white labels.
pub(crate) fn tile_color(seed: &str, accent: u32) -> u32 {
    let mut h: u32 = 2166136261;
    for b in seed.as_bytes() {
        h ^= u32::from(b.to_ascii_lowercase());
        h = h.wrapping_mul(16777619);
    }
    let idx = (h as usize) % (METRO_PALETTE.len() + 1);
    if idx == METRO_PALETTE.len() {
        // Blend user accent slightly towards dark so white text always stays legible.
        mix(accent, rgb(16, 24, 40), 0.25)
    } else {
        METRO_PALETTE[idx]
    }
}

pub(crate) mod hit;
pub(crate) mod layout;
mod paint;
mod paint_body;

pub(crate) use hit::{metro_activate_sel, metro_item_count, metro_max_scroll, metro_move_sel, metro_pin_count};
pub(in crate::fly) use hit::metro_rects;
pub(crate) use layout::{power_menu_rows, viewport_bottom, viewport_top};
pub(crate) use paint::paint_start_metro;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn tile_color_is_deterministic_and_case_insensitive() {
        let a = tile_color("C:\\Windows\\notepad.exe", rgb(0, 120, 215));
        let b = tile_color("c:\\windows\\NOTEPAD.EXE", rgb(0, 120, 215));
        assert_eq!(a, b);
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
