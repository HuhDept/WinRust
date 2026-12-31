#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use winrust_common::{backbuf::BackBuffer, tr, trf};

/// Repaints the strip left of the list. The main window draws it, with a piece of the header when the list shows details,
/// so a list that changes its view leaves the old piece there.
pub(crate) unsafe fn margin_dirty(list: HWND) {
    let parent = GetParent(list);
    let mut r: RECT = std::mem::zeroed();
    if parent.is_null() || GetClientRect(list, &mut r) == 0 { return; }
    MapWindowPoints(list, parent, &mut r as *mut RECT as *mut POINT, 2);
    InvalidateRect(parent, &rc(r.left - sc(LIST_MARGIN), r.top, r.left, r.bottom), 0);
}

/// Item / selection counts and the sort order, along the bottom edge.
pub unsafe fn paint_status(h: HWND) {
    let mut ps: PAINTSTRUCT = std::mem::zeroed();
    let wdc = BeginPaint(h, &mut ps);
    let mut cr: RECT = std::mem::zeroed();
    GetClientRect(h, &mut cr);
    // off screen first: a running copy repaints this five times a second, and the plain ground was seen before its glow and text
    thread_local!(static FRAME: BackBuffer = const { BackBuffer::new() });
    let dc = FRAME.with(|f| f.get(wdc, cr.right, cr.bottom));
    if dc.is_null() { EndPaint(h, &ps); return; }
    let theme = super::theme_bridge::resolve_theme();
    let kind = super::theme_bridge::status_kind(&theme);
    let status_h = sc(super::theme_bridge::status_h_dip(&theme));
    // The window paints the left margin. The list and its header paint the right one, before the scrollbar.
    let (top, bottom) = (chrome_height(cr.right), cr.bottom - status_h);
    let nav = NAVWND.get() as HWND;
    let mut nw = if cr.right > sc(760) { sc(clamp_nav_w(nav_w_vis().round() as i32, cr.right, SCALE.get())) } else { 0 };
    if !nav.is_null() {
        let mut nr: RECT = std::mem::zeroed();
        if GetWindowRect(nav, &mut nr) != 0 {
            let mut p = POINT { x: nr.right, y: 0 };
            ScreenToClient(h, &mut p);
            nw = p.x.max(0);
        }
    }
    if bottom > top {
        let right = nw + sc(LIST_MARGIN);
        { let r = super::theme_bridge::resolve_theme(); fill(dc, rc(nw, top, right, bottom), super::theme_bridge::listbg_resolved(&r), 0); }
        let list = ST.with(|c| c.try_borrow().ok().map_or(ptr::null_mut(), |s| s.list));
        let hdr: HWND = if list.is_null() { ptr::null_mut() } else { SendMessageW(list, LVM_GETHEADER, 0, 0) as HWND };
        let mut hr: RECT = std::mem::zeroed();
        if !hdr.is_null() && IsWindowVisible(hdr) != 0 && GetClientRect(hdr, &mut hr) != 0 && hr.bottom > 0 {
            let hg = rc(nw, top, right, (top + hr.bottom).min(bottom));
            fill(dc, hg, pal().bg, 0);
            winrust_common::style::backdrop(dc, hg, sc(100) as f32 / 100.0);
        }
        // the drag box of a margin drag also covers the margin strip between the pane and the list
        if let Some(mr) = marquee_rect_for(list) {
            let mut m = mr;
            MapWindowPoints(list, h, &mut m as *mut RECT as *mut POINT, 2);
            draw_marquee(dc, rc(nw, top, right, bottom), m);
        }
        BitBlt(wdc, nw, top, right - nw, bottom - top, dc, nw, top, SRCCOPY);
    }

    let strip = rc(0, cr.bottom - status_h, cr.right, cr.bottom);
    let bg = CreateSolidBrush(pal().bg);
    FillRect(dc, &strip, bg);
    DeleteObject(bg);
    if kind == super::era::EraStatusKind::Win11Minimal {
        winrust_common::style::backdrop(dc, strip, sc(100) as f32 / 100.0);
        fill(dc, rc(0, strip.top, cr.right, strip.top + 1), pal().line, 0); // hairline above the status line
    }
    let snap = ST.with(|c| {
        c.try_borrow().ok().map(|s| {
            // selected count and the total size of the selected files
            let (mut n, mut bytes, mut i) = (0usize, 0u64, -1isize);
            loop {
                i = SendMessageW(s.list, LVM_GETNEXTITEM, i as usize, LVNI_SELECTED as isize);
                let Some(r) = usize::try_from(i).ok().and_then(|i| s.rows.get(i)) else { break };
                if r.hdr { continue; }
                n += 1;
                if r.size != SIZE_UNKNOWN { bytes += r.size; } // folders count once their size is known
            }
            let total = s.rows.iter().filter(|r| !r.hdr).count() + s.hidden.iter().map(Vec::len).sum::<usize>();
            (total, n, bytes, this_pc(&s.dir) && !searching())
        })
    });
    if let Some((n, sel, bytes, drives)) = snap {
        let selected = |s: usize| trf!("rust_explorer.selected", s);
        let left = match (sel, bytes) {
            (0, _) => items_text(n),
            (s, 0) => format!("{}  \u{00B7}  {}", items_text(n), selected(s)),
            (s, b) => format!("{}  \u{00B7}  {}  \u{00B7}  {}", items_text(n), selected(s), size_text(b)),
        };
        let left = crate::jobs::status_text().unwrap_or(left); // a copy, packing or unpacking in progress
        let by = [
            tr!("rust_explorer.name_3"),
            tr!("rust_explorer.date"),
            tr!("rust_explorer.type_3"),
            tr!("rust_explorer.size_3"),
            crate::availability::label(),
            crate::sort_extra::created_label(),
            crate::sort_extra::duration_label(),
            tr!("rust_explorer.path"),
        ][SORT_COL.load(Relaxed).min(listing::PATH_COL)];
        let right = format!("{by} {}", if SORT_ASC.load(Relaxed) { "\u{2191}" } else { "\u{2193}" });
        let (fam, px, w) = super::theme_bridge::caption_font(&theme);
        let f = kept_font(px, w, &fam) as HFONT;
        let of = SelectObject(dc, f);
        SetBkMode(dc, TRANSPARENT as i32);
        if kind == super::era::EraStatusKind::Win11Minimal {
            text(dc, &left, rc(strip.left + sc(14), strip.top, strip.right / 2, strip.bottom), pal().dim, DT_LEFT);
            if !drives {
                text(dc, &right, rc(strip.right / 2, strip.top, strip.right - sc(14), strip.bottom), pal().dim, DT_RIGHT);
            }
        } else {
            let era_snap = super::era::EraStatusSnapshot { left_text: left, right_text: if drives { String::new() } else { right }, enabled: true };
            super::era::paint_status_era(dc, strip, kind, &era_snap, SCALE.get());
        }
        SelectObject(dc, of);
    }
    BitBlt(wdc, 0, strip.top, cr.right, status_h, dc, 0, strip.top, SRCCOPY);
    EndPaint(h, &ps);
}

pub unsafe fn status_dirty(h: HWND) {
    let mut cr: RECT = std::mem::zeroed();
    GetClientRect(h, &mut cr);
    let theme = super::theme_bridge::resolve_theme();
    let status_h = sc(super::theme_bridge::status_h_dip(&theme));
    let strip = rc(0, cr.bottom - status_h, cr.right, cr.bottom);
    InvalidateRect(h, &strip, 0);
    if checks::on() { // the box over the list tells whether all are selected
        let hdr = ST.with(|c| c.try_borrow().map_or(ptr::null_mut(), |st| put(st.list, LVM_GETHEADER, 0, 0) as HWND));
        if !hdr.is_null() { InvalidateRect(hdr, ptr::null(), 0); }
    }
}
