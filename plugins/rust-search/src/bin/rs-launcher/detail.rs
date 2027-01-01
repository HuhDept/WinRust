//! The right-hand details pane of the Windows 11-style search card: what the selected result is, its size, date and
//! location, and the clickable Open / Show in folder buttons. Pure layout in logical px plus file system reads for
//! the one selected result.
use crate::*;
use std::time::{SystemTime, UNIX_EPOCH};
use windows_sys::Win32::Foundation::{FILETIME, SYSTEMTIME};
use windows_sys::Win32::Storage::FileSystem::FileTimeToLocalFileTime;
use windows_sys::Win32::System::Time::FileTimeToSystemTime;

/// Width of the details pane. The result list takes the rest of the card (`LIST_W`).
pub(crate) const PANE_W: i32 = W - LIST_W;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PaneAction {
    Open,
    Folder,
}

#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Details {
    pub title: String,
    pub kind: String,
    pub rows: Vec<(String, String)>, // property label, value
    pub has_folder: bool,            // "Show in folder" is offered
}

fn content_top() -> i32 {
    INPUT_H + PAD
}

pub(crate) fn inner_left() -> i32 {
    LIST_W + 18
}

pub(crate) fn inner_right() -> i32 {
    W - 18
}

/// The 56 x 56 icon tile, centred at the top of the pane.
pub(crate) fn tile_rect() -> RECT {
    let x = LIST_W + (PANE_W - 56) / 2;
    let y = content_top() + 14;
    RECT { left: x, top: y, right: x + 56, bottom: y + 56 }
}

pub(crate) fn name_rect() -> RECT {
    let y = content_top() + 76;
    RECT { left: LIST_W + 14, top: y, right: W - 14, bottom: y + 22 }
}

pub(crate) fn kind_rect() -> RECT {
    let y = content_top() + 98;
    RECT { left: LIST_W + 14, top: y, right: W - 14, bottom: y + 18 }
}

fn open_rect() -> RECT {
    let y = content_top() + 130;
    RECT { left: inner_left(), top: y, right: inner_right(), bottom: y + 32 }
}

fn folder_rect() -> RECT {
    let y = content_top() + 168;
    RECT { left: inner_left(), top: y, right: inner_right(), bottom: y + 32 }
}

/// Top of the property rows (logical y): just under the last button.
pub(crate) fn prop_top(has_folder: bool) -> i32 {
    content_top() + if has_folder { 214 } else { 180 }
}

pub(crate) const PROP_ROW: i32 = 22;

/// The buttons of the pane in logical px: Open, and Show in folder when the result has one.
pub(crate) fn buttons(has_folder: bool) -> Vec<(PaneAction, RECT)> {
    let mut v = vec![(PaneAction::Open, open_rect())];
    if has_folder {
        v.push((PaneAction::Folder, folder_rect()));
    }
    v
}

/// A click at device (x, y) on one of the pane's buttons.
pub(crate) fn hit(scale: f32, has_folder: bool, x: i32, y: i32) -> Option<PaneAction> {
    let (lx, ly) = (x as f32 / scale, y as f32 / scale);
    if lx < LIST_W as f32 {
        return None;
    }
    buttons(has_folder).into_iter().find(|(_, r)| lx >= r.left as f32 && lx < r.right as f32 && ly >= r.top as f32 && ly < r.bottom as f32).map(|(a, _)| a)
}

fn parent_of(path: &str) -> String {
    path.rsplit_once('\\').map_or(String::new(), |(dir, _)| dir.to_string())
}

/// Windows' type name of a file when it is a readable one: shell association queries also return registry ProgIDs
/// ("PhotoViewer.FileAssoc.Png") or bare lowercase identifiers ("txtfile"); those are replaced by "PNG File" etc.
fn readable_type(t: &str) -> bool {
    let t = t.trim();
    !t.is_empty() && !t.eq_ignore_ascii_case("file") && !t.contains('.') && t.chars().any(|c| c.is_uppercase())
}

fn file_kind(path: &str, type_name: Option<&str>) -> String {
    if let Some(t) = type_name.map(str::trim).filter(|t| readable_type(t)) {
        return t.to_string();
    }
    match path.rsplit('\\').next().and_then(|n| n.rsplit_once('.')) {
        Some((_, ext)) if !ext.is_empty() && ext.len() <= 12 => format!("{} File", ext.to_ascii_uppercase()),
        _ => winrust_common::tr!("rust_search.file").to_string(),
    }
}

/// Local date and time of a file as `YYYY-MM-DD HH:MM`.
pub(crate) fn time_text(t: SystemTime) -> String {
    let Ok(d) = t.duration_since(UNIX_EPOCH) else { return String::new() };
    let ticks = (d.as_secs() + 11_644_473_600).saturating_mul(10_000_000);
    let ft = FILETIME { dwLowDateTime: ticks as u32, dwHighDateTime: (ticks >> 32) as u32 };
    let (mut local, mut st) = (FILETIME::default(), SYSTEMTIME::default());
    let ok = unsafe { FileTimeToLocalFileTime(&ft, &mut local) != 0 && FileTimeToSystemTime(&local, &mut st) != 0 };
    if !ok {
        return String::new();
    }
    format!("{:04}-{:02}-{:02} {:02}:{:02}", st.wYear, st.wMonth, st.wDay, st.wHour, st.wMinute)
}

/// The details pane content for the selected result.
pub(crate) fn describe(row: &str, run: bool, type_name: Option<&str>) -> Details {
    if run {
        let (title, _) = run_labels(row, None);
        return Details { title, kind: winrust_common::tr!("rust_search.run_item").to_string(), rows: Vec::new(), has_folder: false };
    }
    let (title, _) = labels(row);
    if quick::split(row).is_some() {
        return Details { title, kind: winrust_common::tr!("rust_search.command_section").to_string(), rows: Vec::new(), has_folder: false };
    }
    if let Some(id) = winrust_common::apps::id_of(row) {
        let mut rows = Vec::new();
        if let Some(prog) = winrust_common::apps::program_path(id) {
            rows.push((winrust_common::tr!("rust_search.location").to_string(), parent_of(&prog)));
        }
        return Details { title, kind: winrust_common::tr!("rust_search.application").to_string(), rows, has_folder: false };
    }
    if is_app(row) {
        let rows = vec![(winrust_common::tr!("rust_search.location").to_string(), parent_of(row))];
        return Details { title, kind: winrust_common::tr!("rust_search.application").to_string(), rows, has_folder: true };
    }
    // a file or folder on disk
    let meta = std::fs::metadata(row).ok();
    let dir = meta.as_ref().is_some_and(|m| m.is_dir());
    let kind = if dir { winrust_common::tr!("rust_search.file_folder").to_string() } else { file_kind(row, type_name) };
    let mut rows = Vec::new();
    if let Some(m) = &meta {
        if !dir {
            rows.push((winrust_common::tr!("rust_search.size").to_string(), size_text(m.len())));
        }
        if let Ok(t) = m.modified() {
            let s = time_text(t);
            if !s.is_empty() {
                rows.push((winrust_common::tr!("rust_search.modified").to_string(), s));
            }
        }
    }
    rows.push((winrust_common::tr!("rust_search.location").to_string(), parent_of(row)));
    Details { title, kind, rows, has_folder: true }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_quick_row_is_a_command_without_a_folder() {
        let row = quick::row("= 4", "Calculator", "\u{E8EF}", "copy:4");
        let d = describe(&row, false, None);
        assert_eq!(d.title, "= 4");
        assert_eq!(d.kind, winrust_common::tr!("rust_search.command_section"));
        assert!(!d.has_folder && d.rows.is_empty());
    }

    #[test]
    fn a_file_gets_kind_size_and_location_from_the_disk() {
        let dir = std::env::temp_dir().join("rs-detail-test-9a1c");
        let _ = std::fs::create_dir_all(&dir);
        let file = dir.join("Report.PDF");
        std::fs::write(&file, b"hello").unwrap();
        let p = file.to_string_lossy().to_string();
        let d = describe(&p, false, Some("PDF File"));
        assert_eq!((d.title.as_str(), d.kind.as_str(), d.has_folder), ("Report.PDF", "PDF File", true));
        let labels: Vec<&str> = d.rows.iter().map(|(l, _)| l.as_str()).collect();
        assert_eq!(labels, [winrust_common::tr!("rust_search.size"), winrust_common::tr!("rust_search.modified"), winrust_common::tr!("rust_search.location")]);
        assert_eq!(d.rows[0].1, "5 B");
        assert_eq!(d.rows[2].1, dir.to_string_lossy());
        // a folder: no size, Windows' own type name
        let fd = describe(&dir.to_string_lossy(), false, None);
        assert_eq!(fd.kind, winrust_common::tr!("rust_search.file_folder"));
        assert!(fd.rows.iter().all(|(l, _)| l != winrust_common::tr!("rust_search.size")));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn a_missing_type_name_falls_back_to_the_extension() {
        assert_eq!(file_kind(r"C:\x\photo.png", None), "PNG File");
        assert_eq!(file_kind(r"C:\x\photo.png", Some("  ")), "PNG File");
        assert_eq!(file_kind(r"C:\x\photo.png", Some("PNG File")), "PNG File");
        assert_eq!(file_kind(r"C:\x\photo.png", Some("PhotoViewer.FileAssoc.Png")), "PNG File", "a registry ProgID is not a type name");
        assert_eq!(file_kind(r"C:\x\notes.txt", Some("txtfile")), "TXT File", "a bare lowercase identifier is not a type name");
        assert_eq!(file_kind(r"C:\x\notes.txt", Some("Text Document")), "Text Document");
        assert_eq!(file_kind(r"C:\x\README", None), winrust_common::tr!("rust_search.file"));
    }

    #[test]
    fn buttons_hit_only_inside_the_pane() {
        for scale in [1.0f32, 1.25, 1.5, 2.0] {
            let r = open_rect();
            let cx = ((r.left + r.right) as f32 / 2.0 * scale) as i32;
            let cy = ((r.top + r.bottom) as f32 / 2.0 * scale) as i32;
            assert_eq!(hit(scale, true, cx, cy), Some(PaneAction::Open), "scale {scale}");
            let f = folder_rect();
            let fx = ((f.left + f.right) as f32 / 2.0 * scale) as i32;
            let fy = ((f.top + f.bottom) as f32 / 2.0 * scale) as i32;
            assert_eq!(hit(scale, true, fx, fy), Some(PaneAction::Folder));
            assert_eq!(hit(scale, false, fx, fy), None, "no folder button without a folder");
            assert_eq!(hit(scale, true, (LIST_W as f32 * scale / 2.0) as i32, cy), None, "left pane is not the pane");
            // the property rows below the buttons are not clickable
            assert_eq!(hit(scale, true, cx, ((prop_top(true) + 6) as f32 * scale) as i32), None);
        }
    }

    #[test]
    fn times_are_printed_as_local_date_and_time() {
        let s = time_text(UNIX_EPOCH + std::time::Duration::from_secs(1_798_754_000));
        assert_eq!(s.len(), 16, "{s}");
        assert_eq!(&s[4..5], "-");
        assert_eq!(&s[13..14], ":");
        assert!(time_text(UNIX_EPOCH - std::time::Duration::from_secs(1)).is_empty());
    }
}
