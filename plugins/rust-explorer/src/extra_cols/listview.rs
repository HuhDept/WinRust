//! ListView subitem text formatting, column sync, and header picker menu for `extra_cols`.

use windows_sys::Win32::{
    Foundation::{HWND, POINT},
    UI::{Controls::*, WindowsAndMessaging::*},
};

use super::{
    COL_BITRATE, COL_CREATED, COL_DIMENSIONS, COL_FPS, COL_LENGTH, CellRow, EXTRA_IDS,
    active_cols, default_width_dip, enabled_extra, right_aligned, title, toggle,
};
use crate::{ST, exact, media_props, menu, put, ui, w};

/// Formats the cell text for extra column `col_id` (`5..=9`). Uses `Row.duration` first for Length
/// and queues async metadata loading if not cached yet.
pub(crate) fn cell_text(main_hwnd: isize, row: &CellRow<'_>, col_id: usize, days: Option<&ui::Days>) -> String {
    let full = exact::row_path(row.dir, row.name);
    if col_id == COL_CREATED {
        let ct = media_props::created_of(&full, false);
        if ct == 0 { return String::new(); }
        let s = crate::date_text(ct);
        return match days {
            Some(d) => ui::friendly_date_in(s, d),
            None => ui::friendly_date(ct),
        };
    }
    if row.is_dir || row.size == crate::SIZE_UNKNOWN { return String::new(); }
    if col_id == COL_LENGTH
        && let Some(dur) = row.duration.filter(|&d| d > 0) {
        return media_props::format_duration(dur);
    }
    if let Some(meta) = media_props::get_cached(&full, row.size, row.time) {
        return match col_id {
            COL_DIMENSIONS => meta.dims().map_or_else(String::new, |(w, h)| media_props::format_dims(w, h)),
            COL_LENGTH => meta.duration_100ns.filter(|&d| d > 0).map_or_else(String::new, media_props::format_duration),
            COL_FPS => meta.fps_milli.filter(|&f| f > 0).map_or_else(String::new, media_props::format_fps),
            COL_BITRATE => meta.effective_total_bitrate().map_or_else(String::new, media_props::format_bitrate),
            _ => String::new(),
        };
    }
    if main_hwnd != 0
        && row.avail != crate::availability::ONLINE
        && media_props::is_media_file(&full)
        && crate::zipx::split_zip(row.dir).is_none()
        && !crate::sh::is_portable(&row.dir.to_path_buf())
        && !row.dir.to_string_lossy().starts_with(r"\\")
    {
        media_props::request_async(main_hwnd, row.row_idx, full, row.size, row.time);
    }
    String::new()
}

/// Synchronizes `SysListView32` columns beyond the base 5 (`0..5`) to match `active_cols(drives)`.
pub(crate) unsafe fn sync_listview_columns(list: HWND, drives: bool) {
    if list.is_null() { return; }
    let hdr = put(list, LVM_GETHEADER, 0, 0) as HWND;
    if hdr.is_null() { return; }
    let cur_count = put(hdr, HDM_GETITEMCOUNT, 0, 0).max(0) as usize;
    let want = active_cols(drives);
    for idx in (want.len()..cur_count).rev() {
        put(list, LVM_DELETECOLUMN, idx, 0);
    }
    for (idx, &cid) in want.iter().enumerate().skip(5) {
        let mut text = w(title(cid));
        let col = LVCOLUMNW {
            mask: LVCF_TEXT | LVCF_WIDTH | LVCF_FMT,
            fmt: if right_aligned(cid) { LVCFMT_RIGHT } else { LVCFMT_LEFT },
            cx: ui::sc(default_width_dip(cid)),
            pszText: text.as_mut_ptr(),
            ..Default::default()
        };
        if idx < cur_count {
            put(list, LVM_SETCOLUMNW, idx, &col as *const _ as isize);
        } else {
            put(list, LVM_INSERTCOLUMNW, idx, &col as *const _ as isize);
        }
    }
}

/// Shows the Windows Explorer-style column picker popup when right-clicking the Details header.
pub(crate) unsafe fn show_header_menu(hdr: HWND, screen_pt: POINT) {
    let list = unsafe { GetParent(hdr) };
    let main = unsafe { GetParent(list) };
    if list.is_null() || main.is_null() { return; }
    let drives = ST.with_borrow(|st| crate::this_pc(&st.dir)) && !ui::searching();
    if drives { return; }
    let enabled = enabled_extra();
    let picked = unsafe {
        let m = CreatePopupMenu();
        for (i, &cid) in EXTRA_IDS.iter().enumerate() {
            menu::item(m, i + 1, "", title(cid), enabled.contains(&cid));
        }
        menu::track_at(main, m, Some(screen_pt)) as usize
    };
    if let Some(&cid) = picked.checked_sub(1).and_then(|i| EXTRA_IDS.get(i))
        && toggle(cid) {
        unsafe {
            sync_listview_columns(list, false);
            ui::measure_columns(list, false);
            windows_sys::Win32::Graphics::Gdi::InvalidateRect(list, std::ptr::null(), 0);
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use super::*;

    #[test]
    fn cell_text_uses_row_duration_before_cache_and_does_not_reborrow_st() {
        ST.with_borrow_mut(|_guard| {
            let row = CellRow {
                dir: Path::new(r"C:\Videos"),
                row_idx: 0,
                name: "clip.mp4",
                is_dir: false,
                size: 12_345,
                time: 99,
                avail: 0,
                duration: Some(90 * 10_000_000),
            };
            assert_eq!(cell_text(0, &row, COL_LENGTH, None), "00:01:30");

            let mtp_row = CellRow {
                dir: Path::new(r"Portable devices\Phone\Music"),
                row_idx: 0,
                name: "song.flac",
                is_dir: false,
                size: 12_345,
                time: 99,
                avail: 0,
                duration: None,
            };
            assert_eq!(cell_text(1, &mtp_row, COL_LENGTH, None), "");

            let zip_row = CellRow {
                dir: Path::new(r"C:\archive.zip\sub"),
                row_idx: 0,
                name: "clip.mp4",
                is_dir: false,
                size: 12_345,
                time: 99,
                avail: 0,
                duration: None,
            };
            assert_eq!(cell_text(1, &zip_row, COL_FPS, None), "");
        });
    }
}
