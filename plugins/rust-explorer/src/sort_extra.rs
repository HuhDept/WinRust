//! rust-explorer: extra sort-by options beyond the base Details columns (#4993).
//!
//! Date created (`CREATED_COL = 5`) comes from directory-listing metadata; video/audio duration
//! (`DURATION_COL = 6`) delegates to the shared `media_props` cache and HDD-aware worker pool so
//! Length sorting, the Length column, and the Details pane share one reader and one extension list.

use std::path::Path;

use winrust_common::tr;

use crate::{exact, media_props};

pub(crate) const CREATED_COL: usize = 5;
pub(crate) const DURATION_COL: usize = 6;

/// Localized label for the "Date created" sort option.
pub(crate) fn created_label() -> &'static str {
    tr!("rust_explorer.date_created")
}

/// Localized label for the "Length" (video/audio duration) sort option.
pub(crate) fn duration_label() -> &'static str {
    tr!("rust_explorer.length")
}

/// True for common video and audio extensions whose Windows Shell property store can expose duration.
pub(crate) fn is_media_file(name: &str) -> bool {
    media_props::is_duration_media(Path::new(name))
}

/// Fills any already-cached durations from `media_props` onto `rows` in place.
pub(crate) fn fill_cached(dir: &Path, rows: &mut [crate::Row]) {
    for r in rows.iter_mut() {
        if r.hdr || r.dir || r.duration.is_some() || r.size == crate::SIZE_UNKNOWN || !is_media_file(&r.name) {
            continue;
        }
        let path = exact::row_path(dir, &r.name);
        if let Some(d) = media_props::get_cached(&path, r.size, r.shown_time()).and_then(|m| m.duration_100ns) {
            r.duration = Some(d);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn recognizes_common_media_extensions_case_insensitively() {
        assert!(is_media_file("clip.mp4"));
        assert!(is_media_file(r"C:\Videos\MOVIE.MKV"));
        assert!(is_media_file("disc.vob"));
        assert!(is_media_file("song.flac"));
        assert!(!is_media_file("notes.txt"));
        assert!(!is_media_file("noext"));
        assert!(!is_media_file("video."));
    }

    #[test]
    fn labels_are_non_empty() {
        assert!(!created_label().is_empty());
        assert!(!duration_label().is_empty());
    }
}
