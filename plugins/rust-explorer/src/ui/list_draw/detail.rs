#![allow(unsafe_op_in_unsafe_fn)]
use super::*;

pub(super) unsafe fn paint_viewport(list: HWND, dc: HDC, cr: RECT, header: i32, offset: i64, draw_row: impl Fn(usize, RECT) -> LRESULT) -> bool {
    let count = SendMessageW(list, LVM_GETITEMCOUNT, 0, 0);
    let native = SendMessageW(list, LVM_GETTOPINDEX, 0, 0);
    let mut r = RECT { left: LVIR_BOUNDS as i32, ..RECT::default() };
    if native < 0 || native >= count || SendMessageW(list, LVM_GETITEMRECT, native as usize, &mut r as *mut _ as isize) == 0 { return false; }
    let pitch = r.bottom - r.top;
    if pitch <= 0 || cr.bottom <= header { return false; }
    let saved = SaveDC(dc);
    if saved == 0 { return false; }
    IntersectClipRect(dc, 0, header, cr.right, cr.bottom);
    let mut i = (offset / pitch as i64) as usize;
    r.top -= (offset % pitch as i64) as i32;
    while i < count as usize && r.top < cr.bottom {
        r.bottom = r.top + pitch;
        if draw_row(i, r) == CDRF_DODEFAULT as isize {
            paint::fill_flat(dc, rc(0, r.top, cr.right, r.bottom), listbg(), 0);
        }
        r.top = r.bottom;
        i += 1;
    }
    if r.top < cr.bottom { paint::fill_flat(dc, rc(0, r.top, cr.right, cr.bottom), listbg(), 0); }
    RestoreDC(dc, saved);
    true
}

pub(super) unsafe fn finish(list: HWND, dc: HDC, cr: RECT, cw: &[i32]) -> LRESULT {
    let items = overlays::take_painted_items(list, dc);
    let Some(_guard) = overlays::try_enter_overlay_paint() else { return CDRF_DODEFAULT as isize };
    let hdr = SendMessageW(list, LVM_GETHEADER, 0, 0) as HWND;
    let mut hr: RECT = std::mem::zeroed();
    let mut top = 0;
    if !hdr.is_null() { GetClientRect(hdr, &mut hr); top = hr.bottom; }
    let n = SendMessageW(list, LVM_GETITEMCOUNT, 0, 0);
    clear_below_rows(list, dc, cr, n);
    // The Explorer list theme draws column lines in the body, but the rows painted above cover them. Draw the
    // dividers over the whole body so they pass over the rows too, aligned with the header separators.
    let mut x = 0;
    for w in cw {
        x += w;
        if x > 1 && x < cr.right { fill(dc, rc(x - 1, top, x, cr.bottom), pal().line, 0); }
    }
    if n == 0 {
        // an empty folder says so instead of showing a blank list
        let (f_big, f_txt) = (kept_font(40, 400, winrust_common::style::icon_face()) as HFONT, kept_font(14, 400, ui_face()) as HFONT);
        SetBkMode(dc, TRANSPARENT as i32);
        let mid = cr.bottom / 3;
        let of = SelectObject(dc, f_big);
        text(dc, "\u{E8B7}", rc(0, mid - sc(40), cr.right, mid + sc(10)), mix(listbg(), pal().dim, 0.5), DT_CENTER);
        SelectObject(dc, f_txt);
        let msg = if crate::listing::loading() {
            tr!("rust_explorer.loading_3")
        } else if SEARCHING.with_borrow(|s| s.is_some()) {
            if crate::finding::search_live() {
                tr!("rust_explorer.searching")
            } else {
                tr!("rust_explorer.nothing_found")
            }
        } else if ST.with(|c| c.try_borrow().is_ok_and(|s| crate::is_network(&s.dir))) {
            tr!("rust_explorer.no_computers_found_network_discovery_may")
        } else {
            tr!("rust_explorer.this_folder_is_empty")
        };
        text(dc, msg, rc(0, mid + sc(14), cr.right, mid + sc(40)), pal().dim, DT_CENTER);
        SelectObject(dc, of);
    }
    let clip = overlays::clip_rect(dc, cr);
    #[cfg(test)]
    overlays::record_test_overlay_pass(items.len());
    overlays::draw_link_arrows_for(list, dc, cr, clip, true, &items);
    if let Some(mr) = marquee_rect_for(list) {
        draw_marquee(dc, rc(0, top, cr.right, cr.bottom), mr); // the drag box sits above the margins and the rows
    }
    CDRF_DODEFAULT as isize
}
