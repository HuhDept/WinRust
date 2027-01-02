#![allow(unsafe_op_in_unsafe_fn)]
use super::*;

// Scale each inset separately. The Size column ends inside the selection,
// even in the frame that the vertical scrollbar appears.
pub(crate) const CELL_LEFT: i32 = 10;
pub(crate) const CELL_RIGHT: i32 = 8;
pub(crate) const HEADER_RIGHT: i32 = 12;
const SIZE_GAP: i32 = 10;

pub(crate) fn size_inset() -> i32 { sc(CARD_X) + sc(SIZE_GAP) }

pub(crate) fn size_cell(pill: RECT, column_width: i32) -> RECT {
    let edge = pill.right - sc(SIZE_GAP);
    let room = (column_width - sc(CELL_LEFT) - size_inset()).max(0);
    rc((edge - room).max(pill.left), pill.top, edge, pill.bottom)
}

unsafe fn cell_width(dc: HDC, value: &str, right_px: i32) -> i32 {
    label_width(dc, value) + sc(CELL_LEFT) + right_px + sc(3)
}

// When a pane is open, let Name shrink before losing the entire Size column.
fn name_floor(avail: i32, size_min: i32) -> i32 {
    (avail - size_min).clamp(sc(86), sc(200))
}

thread_local! {
    pub(crate) static COL_W_DYN: RefCell<Vec<i32>> = const { RefCell::new(Vec::new()) };
    pub(crate) static COL_MIN_DYN: RefCell<Vec<i32>> = const { RefCell::new(Vec::new()) };
}

/// Name column takes what the other three leave, so the list never needs a horizontal scrollbar (Recycle Bin).
pub unsafe fn fit_columns(list: HWND) {
    let mut cr: RECT = std::mem::zeroed();
    GetClientRect(list, &mut cr);
    let rest: i32 = (1..4).map(|k| SendMessageW(list, LVM_GETCOLUMNWIDTH, k, 0) as i32).sum();
    SendMessageW(list, LVM_SETCOLUMNWIDTH, 0, (cr.right - rest).max(sc(200)) as isize);
}

/// The native list already excludes its scrollbar from the client rectangle.
/// Details fill the client area. Only grouped icons keep a separate drag strip.
pub(crate) fn columns_right(client_width: i32) -> i32 { client_width.max(0) }
pub(crate) fn grid_right(client_width: i32) -> i32 { (client_width - sc(LIST_MARGIN)).max(0) }

/// Fits the browser list's columns to its width: Name takes what the other three leave; the other three never get
/// narrower than the header and widest value they must show, and the user can make them wider by dragging.
pub unsafe fn fit_browser_columns(list: HWND) {
    let mut cr: RECT = std::mem::zeroed();
    GetClientRect(list, &mut cr);
    if cr.right > 0 { fit_browser_columns_w(list, cr.right); }
}

pub(crate) unsafe fn fit_browser_columns_w(list: HWND, client_width: i32) {
    fit_browser_columns_opt(list, client_width, false);
}

pub(crate) unsafe fn list_col_count(list: HWND) -> usize {
    let hdr = SendMessageW(list, LVM_GETHEADER, 0, 0) as HWND;
    if hdr.is_null() { return 5; }
    (SendMessageW(hdr, HDM_GETITEMCOUNT, 0, 0) as usize).max(5)
}

pub(crate) unsafe fn fit_browser_columns_opt(list: HWND, client_width: i32, redraw_suppressed: bool) {
    if client_width <= 0 || SendMessageW(list, LVM_GETVIEW, 0, 0) != LV_VIEW_DETAILS as isize { return; }
    let ncols = list_col_count(list);
    let rest_len = ncols.saturating_sub(1);
    let (mut want, mut min) = (
        COL_W_DYN.with_borrow(|c| c.clone()),
        COL_MIN_DYN.with_borrow(|c| c.clone()),
    );
    if want.len() != rest_len || min.len() != rest_len || want.iter().all(|&w| w == 0) {
        want = (1..ncols).map(|k| SendMessageW(list, LVM_GETCOLUMNWIDTH, k, 0) as i32).collect();
        min = want.clone();
    }
    let avail = columns_right(client_width);
    let drives = ST.with_borrow(|st| this_pc(&st.dir)) && !searching();
    let order = column_order_dyn(drives, rest_len);
    let primary_min = order.first().and_then(|&k| min.get(k).copied()).unwrap_or(0);
    let widths = fitted::fit_dyn(list, column_widths_dyn(avail, &want, &min, name_floor(avail, primary_min), &order));
    let cur = widths_now_dyn(list);
    if widths == cur { return; }
    set_widths_dyn_opt(list, &cur, &widths, redraw_suppressed);
    if !redraw_suppressed { InvalidateRect(list, ptr::null(), 0); }
}

/// All changed widths at once, then one repaint by the caller: a drag or a folder-size arrival never paints a column
/// beside an old layout or leaves an old divider line behind (that looked like ghosting on fast moves).
pub(crate) unsafe fn set_widths_dyn(list: HWND, cur: &[i32], widths: &[i32]) {
    set_widths_dyn_opt(list, cur, widths, false);
}

unsafe fn set_widths_dyn_opt(list: HWND, cur: &[i32], widths: &[i32], redraw_suppressed: bool) {
    if !redraw_suppressed { SendMessageW(list, WM_SETREDRAW, 0, 0); }
    for (k, (&cw, &nw)) in cur.iter().zip(widths.iter()).enumerate() {
        if nw != cw { SendMessageW(list, LVM_SETCOLUMNWIDTH, k, nw as isize); }
    }
    if !redraw_suppressed {
        SendMessageW(list, WM_SETREDRAW, 1, 0);
        let hdr = SendMessageW(list, LVM_GETHEADER, 0, 0) as HWND;
        if !hdr.is_null() { InvalidateRect(hdr, ptr::null(), 0); }
    }
}

/// The list is wide enough for every shown column minimum, so the user can resize the columns.
/// A column the layout already hid (width 0) cannot be dragged: its minimum must not lock the shown ones.
pub(crate) unsafe fn columns_resizable(list: HWND) -> bool {
    let mut cr: RECT = std::mem::zeroed();
    GetClientRect(list, &mut cr);
    let w = widths_now_dyn(list);
    COL_MIN_DYN.with_borrow(|min| {
        let n = min.len().min(w.len().saturating_sub(1));
        let shown: i32 = (0..n).map(|k| if w[k + 1] > 0 { min[k] } else { 0 }).sum();
        min.iter().any(|&v| v > 0) && columns_right(cr.right) >= sc(200) + shown
    })
}

/// The widths the columns have now (dynamic N columns).
pub(crate) unsafe fn widths_now_dyn(list: HWND) -> Vec<i32> {
    let n = list_col_count(list);
    (0..n).map(|k| SendMessageW(list, LVM_GETCOLUMNWIDTH, k, 0) as i32).collect()
}

#[cfg(test)]
pub(crate) unsafe fn widths_now(list: HWND) -> [i32; 5] {
    let w = widths_now_dyn(list);
    [w[0], w[1], w[2], w[3], w[4]]
}

/// Measures the header and the widest value of the Details columns beyond Name: those widths are each
/// column's minimum, so a column never shrinks below the text it shows. With `keep` the widths the user dragged
/// stay (a sort, or a reload of the same folder); without it they fit the content again (another folder, another
/// style). Call after a load, a search, a sort, or a style / DPI change.
pub unsafe fn measure_columns(list: HWND, keep: bool) {
    let hdr = SendMessageW(list, LVM_GETHEADER, 0, 0) as HWND;
    if hdr.is_null() { return; }
    let dc = GetDC(list);
    let (f_reg, f_bold) = (list_fonts().1 as HFONT, font(text_size::dip(13), 600, ui_face()) as HFONT); // the detail font is cached
    let search = searching();
    let drives = ST.with_borrow(|st| this_pc(&st.dir)) && !search;
    let active = crate::extra_cols::active_cols(drives);
    let ncols = list_col_count(list).min(active.len());
    let rest_len = ncols.saturating_sub(1);
    let mut min = vec![0i32; rest_len];
    for (k, m) in min.iter_mut().enumerate() {
        let sub = k + 1;
        let is_last = sub + 1 == ncols;
        let mut buf = [0u16; 128];
        let mut it: HDITEMW = std::mem::zeroed();
        it.mask = HDI_TEXT;
        it.pszText = buf.as_mut_ptr();
        it.cchTextMax = 128;
        SendMessageW(hdr, HDM_GETITEMW, sub, &mut it as *mut _ as isize);
        let mut label = wstr(buf.as_ptr());
        // Always reserve bold sort-arrow room on sortable headers so clicking a column header never shifts widths.
        if !drives { label.push_str("  \u{2191}"); }
        let old = SelectObject(dc, if drives { f_reg } else { f_bold } as HGDIOBJ);
        *m = cell_width(dc, &label, if is_last { size_inset() } else { sc(HEADER_RIGHT) });
        SelectObject(dc, old);
    }
    // no availability column on This PC, nor where no row would have anything in it
    let cloud = !drives && ST.with_borrow(|st| crate::availability::any(st.rows.iter().map(|r| r.avail)));
    if !cloud { min[3] = 0; }
    let old = SelectObject(dc, f_reg as HGDIOBJ);
    let mut fit = |k: usize, s: &str| {
        if k >= min.len() { return; }
        let is_last = k + 2 == ncols;
        let width = cell_width(dc, s, if is_last { size_inset() } else { sc(CELL_RIGHT) });
        min[k] = min[k].max(width.min(sc(280)));
    };
    let mut with_bar = 0; // free space with the bar beside it: wanted, and the first thing to go in a narrow list
    let days = days_now(); // one "today" for every row measured
    for k in 4..rest_len {
        let sample = crate::extra_cols::sample_text(active[k + 1]);
        if !sample.is_empty() { fit(k, &sample); }
    }
    let type_samples = ST.with_borrow(|st| {
        // The expensive date/type sampling is bounded. Size can be determined
        // from the format and the largest number, even after 2,000 subfolders.
        if !drives {
            fit(2, "1024 KB");
            if !size_format::on() { for example in ["1024.0 MB", "9999.99 GB"] { fit(2, example); } }
            if cloud { for ex in [crate::availability::ONLINE, crate::availability::LOCAL, crate::availability::ALWAYS] { fit(3, crate::availability::text(ex)); } }
            if let Some(size) = st.rows.iter().filter(|r| !r.hdr && r.size != SIZE_UNKNOWN).map(|r| r.size).max() {
                fit(2, &size_format::details(size));
            }
        }
        let mut has_rows = false;
        let mut type_samples: Vec<(String, bool)> = Vec::new();
        for r in st.rows.iter().filter(|r| !r.hdr).take(2000) {
            has_rows = true;
            if drives {
                let free = drive_text(&r.name, 1);
                fit(0, &free);
                if drive_info(&r.name).is_some_and(|d| d.2.is_some()) { with_bar = with_bar.max(label_width(dc, &free) + sc(32 + USAGE_W)); }
                fit(1, &drive_text(&r.name, 2));
                fit(2, &drive_text(&r.name, 3));
            } else {
                fit(0, &friendly_date_in(date_text(r.shown_time()), &days));
                type_samples.push((r.name.clone(), r.dir));
            }
        }
        // Keep Date modified and Type at readable widths in empty folders and during the Loading placeholder.
        if !drives && !has_rows {
            let sample_time = windows_sys::Win32::Foundation::SYSTEMTIME { wYear: 2026, wMonth: 12, wDay: 28, wHour: 23, wMinute: 59, ..unsafe { std::mem::zeroed() } };
            fit(0, &crate::date_format::current().display(&sample_time));
            type_samples.push((String::new(), true));
        }
        type_samples
    });
    // Resolve type_text outside ST borrow so a cache miss cannot re-enter ST through SHGetFileInfoW.
    for (name, dir) in &type_samples { fit(1, &type_text(name, *dir)); }
    if fitted::of(list) {
        SelectObject(dc, list_fonts().0 as HGDIOBJ);
        fitted::measure(list, dc, drives, keep);
    }
    SelectObject(dc, old);
    ReleaseDC(list, dc);
    DeleteObject(f_bold as HGDIOBJ);
    let mut prev = COL_W_DYN.with_borrow(|c| c.clone());
    if !cloud && prev.len() > 3 { prev[3] = 0; } // a width kept from before must not hold an empty column open
    let mut want = min.clone();
    if !want.is_empty() { want[0] = want[0].max(with_bar); }
    let next_w: Vec<i32> = if keep && prev.len() == want.len() {
        prev.iter().zip(want.iter()).map(|(&p, &w)| p.max(w)).collect()
    } else {
        want
    };
    if min.len() >= 4 {
        COL_MIN.set([min[0], min[1], min[2], min[3]]);
        COL_W.set([next_w[0], next_w[1], next_w[2], next_w[3]]);
    }
    COL_MIN_DYN.set(min);
    COL_W_DYN.set(next_w);
    fit_browser_columns(list);
}

/// A folder size arrived from the background walk: widen the Size column (and its minimum) when the new value
/// needs more room than any value before it, so folder sizes are never cut off.
pub unsafe fn folder_size_fits(list: HWND, size: u64) {
    if list.is_null() { return; }
    let mut min = COL_MIN_DYN.with_borrow(|c| c.clone());
    if min.len() < 4 || min[2] == 0 { return; }
    let dc = GetDC(list);
    let f = list_fonts().1 as HFONT; // the cached detail font: one of these arrives per folder
    let old = SelectObject(dc, f as HGDIOBJ);
    let is_last = min.len() == 4 && min[3] == 0;
    let width = cell_width(dc, &size_format::details(size), if is_last { size_inset() } else { sc(CELL_RIGHT) }).min(sc(280));
    SelectObject(dc, old);
    ReleaseDC(list, dc);
    if width <= min[2] { return; }
    min[2] = width;
    let mut want = COL_W_DYN.with_borrow(|c| c.clone());
    if want.len() == min.len() { want[2] = want[2].max(width); }
    COL_MIN.set([min[0], min[1], min[2], min[3]]);
    if want.len() >= 4 { COL_W.set([want[0], want[1], want[2], want[3]]); }
    COL_MIN_DYN.set(min);
    COL_W_DYN.set(want);
    fit_browser_columns(list);
}

pub(crate) fn free_label() -> &'static str { tr!("rust_explorer.free_space") }

/// This PC shows free and total space where a folder shows date and size; also syncs configured extra columns.
pub fn drive_columns(list: HWND, drives: bool) {
    let date = tr!("rust_explorer.date_modified_4");
    let size = tr!("rust_explorer.size_3");
    let cap = tr!("rust_explorer.capacity");
    for (i, txt) in [(1, if drives { free_label() } else if recent() { opened_label() } else { date }), (3, if drives { cap } else { size }), (4, crate::availability::header(drives))] {
        let mut text = w(txt);
        let col = LVCOLUMNW { mask: LVCF_TEXT, pszText: text.as_mut_ptr(), ..Default::default() };
        put(list, LVM_SETCOLUMNW, i, &col as *const _ as isize);
    }
    unsafe { crate::extra_cols::sync_listview_columns(list, drives); }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn details_end_at_the_scrollbar_with_no_trailing_column() {
        for dpi in [96, 120, 144, 168, 192, 216, 240] {
            set_dpi(dpi);
            for scrollbar in [0, sc(17)] {
                let client = sc(675) - scrollbar;
                let side = [sc(118), sc(96), sc(100), sc(160)];
                let widths = column_widths(columns_right(client), side, side, sc(200), column_order(false));
                assert_eq!(widths.into_iter().sum::<i32>(), client);
                let area = rc(0, 0, client, sc(32));
                let card = card_rect(area, columns_right(client));
                let size = size_cell(RECT { right: (client - widths[4]).min(card.right), ..card }, widths[3]);
                assert_eq!(client - card.right, sc(CARD_X));
                assert_eq!(size.right, (client - widths[4]).min(card.right) - sc(SIZE_GAP));
                assert_eq!(client - grid_right(client), sc(LIST_MARGIN));
            }
        }
        set_dpi(96);
    }

    #[test]
    fn size_measurement_covers_both_rounded_insets_and_units() {
        unsafe {
            let dc = CreateCompatibleDC(ptr::null_mut());
            assert!(!dc.is_null());
            for dpi in [96, 120, 144, 168, 192, 216, 240] {
                set_dpi(dpi);
                let font = font(13, 400, ui_face()) as HFONT;
                let old = SelectObject(dc, font);
                let width = ["1024 KB", "1024.0 MB", "9999.99 GB"].map(|s| cell_width(dc, s, size_inset())).into_iter().max().unwrap();
                for s in ["750 KB", "7.2 MB", "7.4 MB", "101.0 MB", "999.9 MB", "1023.99 GB", "1.25 TB", "1024.00 TB"] {
                    for scrollbar in [0, sc(17)] {
                        let pill = rc(sc(CARD_X), 0, columns_right(sc(800) - scrollbar) - sc(CARD_X), sc(28));
                        let cell = size_cell(pill, width);
                        assert_eq!(pill.right - cell.right, sc(SIZE_GAP));
                        assert!(cell.right - cell.left >= label_width(dc, s), "{s} at {dpi}");
                    }
                }
                let avail = sc(220);
                let sides = [sc(140), sc(80), width, 0];
                let cols = column_widths(avail, sides, sides, name_floor(avail, width), column_order(false));
                assert_eq!(cols[3], width);
                assert_eq!(cols[4], 0);
                assert_eq!(cols.into_iter().sum::<i32>(), avail);
                SelectObject(dc, old);
                DeleteObject(font);
            }
            DeleteDC(dc);
            set_dpi(96);
        }
    }

    #[test]
    fn empty_folder_keeps_readable_date_and_type_widths() {
        let _list_lock = crate::wm::LISTING_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        unsafe {
            InitCommonControlsEx(&INITCOMMONCONTROLSEX { dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32, dwICC: ICC_LISTVIEW_CLASSES });
            set_dpi(96);
            let host = CreateWindowExW(0, w("STATIC").as_ptr(), ptr::null(), WS_POPUP, 0, 0, 900, 300, ptr::null_mut(), ptr::null_mut(), ptr::null_mut(), ptr::null());
            let list = CreateWindowExW(0, w("SysListView32").as_ptr(), ptr::null(), WS_CHILD | LVS_REPORT | LVS_OWNERDATA, 0, 0, 880, 260, host, ptr::null_mut(), ptr::null_mut(), ptr::null());
            for (i, title) in [(0, "Name"), (1, "Date"), (2, "Type"), (3, "Size"), (4, "Status")] {
                crate::col(list, i, title, sc(60));
            }
            let prev = ST.with_borrow_mut(|st| {
                let old = (st.dir.clone(), std::mem::take(&mut st.rows), st.list, st.main_list, st.thumbs);
                st.dir = PathBuf::from(r"C:\EmptyFolder");
                st.list = list;
                st.main_list = list;
                st.thumbs = false;
                old
            });
            let old_col_w = COL_W.get();
            let old_col_min = COL_MIN.get();
            measure_columns(list, false);
            let dc = GetDC(list);
            let f_reg = list_fonts().1 as HFONT;
            let of = SelectObject(dc, f_reg as HGDIOBJ);
            let sample_time = windows_sys::Win32::Foundation::SYSTEMTIME { wYear: 2026, wMonth: 12, wDay: 28, wHour: 23, wMinute: 59, ..std::mem::zeroed() };
            let want_date = cell_width(dc, &crate::date_format::current().display(&sample_time), sc(CELL_RIGHT));
            let want_type = cell_width(dc, &type_text("", true), sc(CELL_RIGHT));
            SelectObject(dc, of);
            ReleaseDC(list, dc);
            let got = COL_W.get();
            assert!(got[0] >= want_date, "empty Date modified width {} < sample {}", got[0], want_date);
            assert!(got[1] >= want_type, "empty Type width {} < sample {}", got[1], want_type);
            COL_W.set(old_col_w);
            COL_MIN.set(old_col_min);
            ST.with_borrow_mut(|st| {
                st.dir = prev.0; st.rows = prev.1; st.list = prev.2; st.main_list = prev.3; st.thumbs = prev.4;
            });
            DestroyWindow(host);
        }
    }
}
