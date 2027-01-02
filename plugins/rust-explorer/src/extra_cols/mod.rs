//! Configurable extra columns in Details view (Windows Explorer-style right-click header picker).
//! Canonical column IDs (`0..=9`) stay stable across sorting and `folders.txt`:
//! 0 = Name, 1 = Date modified, 2 = Type, 3 = Size, 4 = Availability,
//! 5 = Date created, 6 = Length, 7 = Dimensions, 8 = Frame rate, 9 = Total bitrate.
//! All extra columns are disabled by default; users opt in via right-clicking the Details header,
//! persisted in `%APPDATA%\rust-explorer\columns.txt`.

use std::{
    fs,
    path::{Path, PathBuf},
    sync::{Mutex, OnceLock},
};
use winrust_common::tr;

use crate::{media_props, sort_extra};

mod listview;
pub(crate) use listview::{cell_text, show_header_menu, sync_listview_columns};

pub(crate) const COL_NAME: usize = 0;
pub(crate) const COL_MODIFIED: usize = 1;
pub(crate) const COL_TYPE: usize = 2;
pub(crate) const COL_SIZE: usize = 3;
pub(crate) const COL_AVAILABILITY: usize = 4;
pub(crate) const COL_CREATED: usize = sort_extra::CREATED_COL; // 5
pub(crate) const COL_LENGTH: usize = sort_extra::DURATION_COL; // 6
pub(crate) const COL_DIMENSIONS: usize = 7;
pub(crate) const COL_FPS: usize = 8;
pub(crate) const COL_BITRATE: usize = 9;

/// Optional extra columns that can be toggled from the column header context menu.
pub(crate) const EXTRA_IDS: [usize; 5] = [COL_CREATED, COL_LENGTH, COL_DIMENSIONS, COL_FPS, COL_BITRATE];

/// Row fields passed to `cell_text` when formatting a Details column.
pub(crate) struct CellRow<'a> {
    pub(crate) dir: &'a Path,
    pub(crate) row_idx: usize,
    pub(crate) name: &'a str,
    pub(crate) is_dir: bool,
    pub(crate) size: u64,
    pub(crate) time: u64,
    pub(crate) avail: u8,
    pub(crate) duration: Option<u64>,
}

fn config_file() -> PathBuf {
    crate::place_file().with_file_name("columns.txt")
}

fn col_key(id: usize) -> Option<&'static str> {
    match id {
        COL_CREATED => Some("created"),
        COL_LENGTH => Some("length"),
        COL_DIMENSIONS => Some("dimensions"),
        COL_FPS => Some("fps"),
        COL_BITRATE => Some("bitrate"),
        _ => None,
    }
}

fn parse_key(s: &str) -> Option<usize> {
    match s.trim().to_ascii_lowercase().as_str() {
        "created" => Some(COL_CREATED),
        "length" => Some(COL_LENGTH),
        "dimensions" => Some(COL_DIMENSIONS),
        "fps" => Some(COL_FPS),
        "bitrate" => Some(COL_BITRATE),
        _ => None,
    }
}

pub(crate) fn parse_enabled(text: &str) -> Vec<usize> {
    let mut out = Vec::new();
    for line in text.lines() {
        if let Some(id) = parse_key(line)
            && !out.contains(&id) { out.push(id); }
    }
    out.sort_unstable();
    out
}

pub(crate) fn format_enabled(ids: &[usize]) -> String {
    let mut out = String::new();
    for &id in ids {
        if let Some(k) = col_key(id) {
            out.push_str(k);
            out.push('\n');
        }
    }
    out
}

struct ColState {
    enabled: Vec<usize>,
    loaded: bool,
}

static STATE: OnceLock<Mutex<ColState>> = OnceLock::new();

fn state() -> &'static Mutex<ColState> {
    STATE.get_or_init(|| Mutex::new(ColState { enabled: Vec::new(), loaded: false }))
}

fn ensure_loaded(st: &mut ColState) {
    if st.loaded { return; }
    st.loaded = true;
    if cfg!(test) { return; }
    if let Ok(text) = fs::read_to_string(config_file()) {
        st.enabled = parse_enabled(&text);
    }
}

/// Enabled extra column IDs (subset of `EXTRA_IDS`, sorted).
pub(crate) fn enabled_extra() -> Vec<usize> {
    if cfg!(test) { return Vec::new(); }
    let mut g = state().lock().unwrap_or_else(|e| e.into_inner());
    ensure_loaded(&mut g);
    g.enabled.clone()
}

/// Active column IDs in ListView subitem order: `[0, 1, 2, 3, 4]` on This PC, plus enabled extra columns in folders.
pub(crate) fn active_cols(drives: bool) -> Vec<usize> {
    let mut cols = vec![COL_NAME, COL_MODIFIED, COL_TYPE, COL_SIZE, COL_AVAILABILITY];
    if !drives {
        cols.extend(enabled_extra());
    }
    cols
}

/// Canonical column ID for ListView subitem `sub`.
pub(crate) fn id_at(sub: usize, drives: bool) -> usize {
    active_cols(drives).get(sub).copied().unwrap_or(sub)
}

/// True when `col_id` is right-aligned in Details view.
pub(crate) fn right_aligned(col_id: usize) -> bool {
    matches!(col_id, COL_SIZE | COL_LENGTH | COL_FPS | COL_BITRATE)
}

/// Localized header title for any column ID `0..=9`.
pub(crate) fn title(col_id: usize) -> &'static str {
    match col_id {
        COL_NAME => tr!("rust_explorer.name_3"),
        COL_MODIFIED => tr!("rust_explorer.date_modified_4"),
        COL_TYPE => tr!("rust_explorer.type_3"),
        COL_SIZE => tr!("rust_explorer.size_3"),
        COL_AVAILABILITY => crate::availability::label(),
        COL_CREATED => sort_extra::created_label(),
        COL_LENGTH => sort_extra::duration_label(),
        COL_DIMENSIONS => tr!("rust_explorer.col_dimensions"),
        COL_FPS => tr!("rust_explorer.col_frame_rate"),
        COL_BITRATE => tr!("rust_explorer.col_total_bitrate"),
        _ => "",
    }
}

/// Short status-bar sort label for column ID `0..=9`.
pub(crate) fn status_label(col_id: usize) -> &'static str {
    match col_id {
        COL_NAME => tr!("rust_explorer.name_3"),
        COL_MODIFIED => tr!("rust_explorer.date"),
        COL_TYPE => tr!("rust_explorer.type_3"),
        COL_SIZE => tr!("rust_explorer.size_3"),
        _ => title(col_id),
    }
}

/// Default initial width (in logical DIP) for an extra column.
pub(crate) fn default_width_dip(col_id: usize) -> i32 {
    match col_id {
        COL_CREATED => 148,
        COL_LENGTH => 84,
        COL_DIMENSIONS => 104,
        COL_FPS => 88,
        COL_BITRATE => 104,
        _ => 100,
    }
}

/// Representative localized width sample string so columns are wide enough even before async metadata loads.
pub(crate) fn sample_text(col_id: usize) -> String {
    match col_id {
        COL_CREATED => "2026-12-28 23:59".to_string(),
        COL_LENGTH => "00:00:00".to_string(),
        COL_DIMENSIONS => media_props::format_dims(3840, 2160),
        COL_FPS => media_props::format_fps(60_000),
        COL_BITRATE => media_props::format_bitrate(99_999_000),
        _ => String::new(),
    }
}

/// Toggles extra column `col_id` and persists the selection to `%APPDATA%\rust-explorer\columns.txt`.
pub(crate) fn toggle(col_id: usize) -> bool {
    if !EXTRA_IDS.contains(&col_id) { return false; }
    let enabled = {
        let mut g = state().lock().unwrap_or_else(|e| e.into_inner());
        ensure_loaded(&mut g);
        if let Some(pos) = g.enabled.iter().position(|&c| c == col_id) {
            g.enabled.remove(pos);
        } else {
            g.enabled.push(col_id);
            g.enabled.sort_unstable();
        }
        g.enabled.clone()
    };
    let f = config_file();
    if let Some(p) = f.parent() { let _ = fs::create_dir_all(p); }
    let _ = fs::write(&f, format_enabled(&enabled));
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_and_formats_extra_columns_canonically() {
        let parsed = parse_enabled("fps\ncreated\njunk\nFPS\nbitrate\n");
        assert_eq!(parsed, vec![COL_CREATED, COL_FPS, COL_BITRATE]);
        assert_eq!(format_enabled(&parsed), "created\nfps\nbitrate\n");
    }

    #[test]
    fn alignment_and_titles_cover_all_columns() {
        assert!(right_aligned(COL_SIZE) && right_aligned(COL_LENGTH) && right_aligned(COL_FPS) && right_aligned(COL_BITRATE));
        assert!(!right_aligned(COL_NAME) && !right_aligned(COL_MODIFIED) && !right_aligned(COL_AVAILABILITY) && !right_aligned(COL_CREATED) && !right_aligned(COL_DIMENSIONS));
        for id in 0..=9 {
            assert!(!title(id).is_empty(), "col {id} missing title");
            assert!(!status_label(id).is_empty(), "col {id} missing status label");
        }
    }
}
