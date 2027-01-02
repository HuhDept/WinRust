//! The details header and the cells to the right of Name share the same column edges.
use super::*;

pub(super) unsafe fn header_text(hdr: HWND, id: usize) -> String {
    let mut buf = [0u16; 128];
    let mut it = HDITEMW { mask: HDI_TEXT, pszText: buf.as_mut_ptr(), cchTextMax: buf.len() as i32, ..Default::default() };
    SendMessageW(hdr, HDM_GETITEMW, id, &mut it as *mut _ as isize);
    wstr(buf.as_ptr())
}

pub(in crate::ui) unsafe fn draw_header(h: HWND, hdr: HWND, nm: &NMCUSTOMDRAW) -> LRESULT {
    match nm.dwDrawStage {
        CDDS_PREPAINT => {
            fill_rect_solid(nm.hdc, &nm.rc, pal().bg); // the bar behind the columns too
            (CDRF_NOTIFYITEMDRAW | CDRF_NOTIFYPOSTPAINT) as isize
        }
        CDDS_POSTPAINT => { // the theme has painted its own colour right of the last column
            let mut r: RECT = std::mem::zeroed();
            GetClientRect(hdr, &mut r);
            r.left = widths_now(h).iter().sum();
            fill_rect_solid(nm.hdc, &r, pal().bg);
            CDRF_DODEFAULT as isize
        }
        CDDS_ITEMPREPAINT => {
            let (dc, r, i) = (nm.hdc, nm.rc, nm.dwItemSpec);
            fill_rect_solid(dc, &r, pal().bg);
            let mut client = RECT::default();
            GetClientRect(h, &mut client);
            if r.right < client.right && r.right > r.left {
                fill(dc, rc(r.right - 1, r.top + sc(8), r.right, r.bottom - sc(8)), pal().line, 0);
            }
            let drives = ST.with(|s| s.try_borrow().is_ok_and(|s| this_pc(&s.dir))) && !searching();
            let sorted = !drives && SORT_COL.load(Relaxed) == sort_id(i);
            let arrow = if !sorted { "" } else if SORT_ASC.load(Relaxed) { "  \u{2191}" } else { "  \u{2193}" };
            let f = kept_font(text_size::dip(13), if sorted { 600 } else { 400 }, ui_face()) as HFONT;
            let of = SelectObject(dc, f);
            SetBkMode(dc, TRANSPARENT as i32);
            let all = if i == 0 { checks::all_box(r) } else { None };
            if let Some(b) = all { checks::draw(dc, b, checks::all_marked(h)); }
            let left = all.map_or(r.left + sc(CELL_LEFT), |b| b.right + sc(8));
            text(dc, &format!("{}{arrow}", header_text(hdr, i)), rc(left, r.top, r.right - if i == 3 { size_inset() } else { sc(HEADER_RIGHT) }, r.bottom), if sorted { pal().text } else { pal().dim }, if i == 3 { DT_RIGHT } else { DT_LEFT });
            SelectObject(dc, of);
            CDRF_SKIPDEFAULT as isize
        }
        _ => 0,
    }
}

pub(in crate::ui) unsafe fn draw_details(dc: HDC, pill: RECT, name_end: i32, widths: Widths, row: &Row, drives: bool, (dim, card): (u32, u32)) {
    let [_, path_w, date_w, type_w, size_w, status_w] = widths;
    let date = name_end + path_w;
    let kind_x = date + date_w;
    let status = kind_x + type_w + size_w;
    if path_w > 0 {
        let cell = rc(name_end + sc(CELL_LEFT), pill.top, date - sc(CELL_RIGHT), pill.bottom);
        text(dc, listing::hit_parent(&row.name), cell, dim, DT_LEFT | DT_PATH_ELLIPSIS);
    }
    if date_w > 0 {
        let details = if drives { drive_text(&row.name, 1) } else { friendly_date(row.shown_time()) };
        text(dc, &details, rc(date + sc(CELL_LEFT), pill.top, kind_x - sc(CELL_RIGHT), pill.bottom), dim, DT_LEFT);
        if drives && let Some(cap) = drive_info(&row.name).and_then(|d| d.2) {
            // how full the drive is, right of its free space; a column too narrow for both keeps the number
            let (right, mid) = (kind_x - sc(10), (pill.top + pill.bottom) / 2);
            if date + sc(20) + label_width(dc, &details) <= right - sc(USAGE_W) {
                usage_bar(dc, rc(right - sc(USAGE_W), mid - sc(3), right, mid - sc(3) + sc(7)), card, cap);
            }
        }
    }
    if type_w > 0 {
        let kind = if drives { drive_text(&row.name, 2) } else { type_text(&row.name, row.dir) };
        text(dc, &kind, rc(kind_x + sc(CELL_LEFT), pill.top, kind_x + type_w - sc(CELL_RIGHT), pill.bottom), dim, DT_LEFT | DT_END_ELLIPSIS);
    }
    if size_w > 0 {
        let value = if drives { Some(drive_text(&row.name, 3)) } else if row.size != SIZE_UNKNOWN {
            Some(size_format::details(row.size))
        } else if row.dir { smart::preview_column(&row.name) } else { None };
        if let Some(value) = value { text(dc, &value, size_cell(RECT { right: status.min(pill.right), ..pill }, size_w), dim, DT_RIGHT); }
    }
    if status_w > 0 {
        let av = crate::availability::text(row.avail);
        if !av.is_empty() { text(dc, av, rc(status + sc(CELL_LEFT), pill.top, status + status_w - sc(CELL_RIGHT), pill.bottom), dim, DT_LEFT | DT_END_ELLIPSIS); }
    }
}
