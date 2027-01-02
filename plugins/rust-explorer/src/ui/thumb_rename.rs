#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use std::cell::{Cell};

pub const ROW_H: i32 = 36;
pub const DETAILS_ROW_H: i32 = 40; // details row pitch: the row card plus its top and bottom margins
pub(crate) const CARD_X: i32 = 6; // right inset of a details row card from the last column
pub(crate) const CARD_LEFT: i32 = 22; // left gutter of a details row card for effortless marquee drag
pub(crate) const CARD_TOP: i32 = 6; // margin above each details row card, also under the header
pub(crate) const CARD_BOTTOM: i32 = 2; // margin below each details row card (8 px between two cards)
pub(crate) const GRID_GAP_X: i32 = 12; // extra margin between thumbnail grid cells
pub(crate) const GRID_GAP_Y: i32 = 6; // extra margin between thumbnail grid rows
pub(crate) const GRID_CARD_X: i32 = 6; // margin between a grid item card and its cell side
pub(crate) const GRID_CARD_TOP: i32 = 2; // margin above a grid item card
pub(crate) const GRID_CARD_BOTTOM: i32 = 2; // margin below a grid item card

/// Details rows get the current details row pitch (`compact::cur().details_row_h`) tall through an empty 1 px wide state
/// image list (a row is as tall as its tallest image).
/// The thumbnail view instead gets icon cells sized by `thumb_spacing`, which always leaves room for two lines.
pub fn row_height(list: HWND, on: bool) {
    unsafe {
        let il = if on { ImageList_Create(1, sc(compact::cur().details_row_h), ILC_COLOR32, 1, 1) as isize } else { 0 };
        let old = SendMessageW(list, LVM_SETIMAGELIST, LVSIL_STATE as usize, il);
        if old != 0 { ImageList_Destroy(old as _); }
        if !on && !desk() && !viewmode::list() { thumb_spacing(list); }
    }
}

/// Room per thumbnail across: the picture plus a bounded margin so high-DPI icon cells stay proportionate.
pub(crate) fn thumb_cell_w() -> i32 { (thumb() + sc(18).min(48)).max(sc(72).min(152)) }

/// Thumbnail cells of the grouped icon view: thumb() px for the picture plus `GROUP_HEAD_PAD` blank pixels above it
/// for the date heading, and room for two lines of the list's current font, at any DPI.
/// Only mutates `LVM_SETICONSPACING` when the list's native view is `LV_VIEW_ICON` (Small icons and List use column
/// width instead) and preserves cached labels while wrap width and font metrics are unchanged.
pub(crate) unsafe fn thumb_spacing(list: HWND) {
    if SendMessageW(list, LVM_GETVIEW, 0, 0) as u32 != LV_VIEW_ICON { return; }
    let _g = overlays::layout_guard(list);
    // the plain thumbnail grid gets a gap between its cells; labels keep their own wrap width
    let grid = ST.with(|c| c.try_borrow().is_ok_and(|st| st.thumbs && st.main_list == list && st.glist != list));
    let spacing = compact::cur();
    let cx = thumb_cell_w() + if grid { sc(spacing.grid_gap_x) } else { 0 };
    let dc = GetDC(list);
    let old = SelectObject(dc, SendMessageW(list, WM_GETFONT, 0, 0) as HGDIOBJ);
    let mut tm: TEXTMETRICW = std::mem::zeroed();
    GetTextMetricsW(dc, &mut tm);
    SelectObject(dc, old);
    ReleaseDC(list, dc);
    let line_h = (tm.tmHeight + tm.tmExternalLeading).max(1);
    if drive_tiles::on(list) { return drive_tiles::lay_out(list, line_h); }
    let label_key = (thumb_cell_w(), line_h);
    if LABEL_KEY.replace(label_key) != label_key {
        ST.with(|c| if let Ok(mut st) = c.try_borrow_mut() { st.labels.clear(); });
    }
    // the grouped icon view's pictures carry extra top padding for its date heading rows
    let pad = if ST.with(|c| c.try_borrow().is_ok_and(|st| st.glist == list)) { sc(GROUP_HEAD_PAD) } else { 0 };
    let cy = thumb() + pad + line_h * 2 + sc(spacing.label_gap) + if grid { sc(spacing.grid_gap_y) } else { 0 };
    let want = ((cy as isize) << 16) | cx as isize;
    if put(list, LVM_GETITEMSPACING, 0, 0) != want {
        put(list, LVM_SETICONSPACING, 0, want);
        invalidate_heading_cache();
    }
}

/// Label under a thumbnail: `name` wrapped to at most two lines of the list font, with a trailing ellipsis when it
/// does not fit. Called for visible items only.
pub(crate) unsafe fn thumb_label(list: HWND, name: &str) -> String {
    let cx = thumb_cell_w();
    let dc = GetDC(list);
    let old = SelectObject(dc, SendMessageW(list, WM_GETFONT, 0, 0) as HGDIOBJ);
    let mut tm: TEXTMETRICW = std::mem::zeroed();
    GetTextMetricsW(dc, &mut tm);
    let line_h = (tm.tmHeight + tm.tmExternalLeading).max(1);
    let (label, _) = fit_label(dc, name, cx - 4, line_h);
    SelectObject(dc, old);
    ReleaseDC(list, dc);
    label
}

/// Rows `s` takes at `width`, wrapped by the list's own rule (DrawText with DT_WORDBREAK). DrawText does not split a
/// word with no break in it: `label_width` tells whether such a line overflows the cell.
pub(crate) unsafe fn label_lines(dc: HDC, s: &str, width: i32, line_h: i32) -> i32 {
    let mut r = RECT { left: 0, top: 0, right: width.max(1), bottom: 0 };
    DrawTextW(dc, w(s).as_ptr(), -1, &mut r, DT_CALCRECT | DT_WORDBREAK | DT_NOPREFIX);
    ((r.bottom - r.top + line_h / 2) / line_h).max(1)
}

/// Width `s` takes on a single line.
pub(crate) unsafe fn label_width(dc: HDC, s: &str) -> i32 {
    let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    DrawTextW(dc, w(s).as_ptr(), -1, &mut r, DT_CALCRECT | DT_SINGLELINE | DT_NOPREFIX);
    r.right - r.left
}

/// Longest prefix of `chars` whose width fits `width` (binary search: a prefix is never wider than a longer one).
pub(crate) unsafe fn fit_prefix(dc: HDC, chars: &[char], width: i32, ellipsis: bool) -> usize {
    let build = |k: usize| { let mut t: String = chars[..k].iter().collect(); if ellipsis { t.push('…'); } t };
    let (mut lo, mut hi) = (0usize, chars.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        if label_width(dc, &build(mid)) <= width { lo = mid; } else { hi = mid - 1; }
    }
    lo
}

/// `(label under the thumbnail, takes two lines)`: `s` itself while it wraps into at most two lines, else its longest
/// prefix that still fits with a trailing ellipsis. A single word wider than the cell is split over two lines with a
/// hard line break (the list breaks only at spaces), with an ellipsis when even two lines are not enough.
pub(crate) unsafe fn fit_label(dc: HDC, s: &str, width: i32, line_h: i32) -> (String, bool) {
    let n = label_lines(dc, s, width, line_h);
    if n == 1 {
        if label_width(dc, s) <= width { return (s.to_string(), false); }
        let chars: Vec<char> = s.chars().collect();
        let k = fit_prefix(dc, &chars, width, false);
        let rest = &chars[k..];
        let mut t: String = chars[..k].iter().collect();
        t.push('\n');
        if label_width(dc, &rest.iter().collect::<String>()) <= width {
            t.extend(rest);
        } else {
            let k2 = fit_prefix(dc, rest, width, true);
            t.extend(&rest[..k2]);
            t.push('…');
        }
        return (t, true);
    }
    if n <= 2 { return (s.to_string(), true); }
    let chars: Vec<char> = s.chars().collect();
    let (mut lo, mut hi) = (0usize, chars.len());
    while lo < hi {
        let mid = (lo + hi).div_ceil(2);
        let mut t: String = chars[..mid].iter().collect();
        t.push('…');
        if label_lines(dc, &t, width, line_h) <= 2 { lo = mid; } else { hi = mid - 1; }
    }
    let mut t: String = chars[..lo].iter().collect();
    t.push('…');
    (t, true)
}

#[derive(Clone, Copy)]
struct ThumbRenameAnchor {
    list: HWND,
    cx: i32,
    top: i32,
    left_anchor: i32,
    min_w: i32,
    max_w: i32,
    multiline: bool,
}

thread_local! {
    pub(crate) static ROWHOT: Cell<isize> = const { Cell::new(-1) }; // list row under the pointer
    pub(crate) static HDRHOT: Cell<isize> = const { Cell::new(-1) }; // date heading under the pointer in the grouped icon view
    pub(crate) static HDR_H: Cell<i32> = const { Cell::new(0) }; // height of a system group heading band, learned from the layout
    pub(crate) static LABEL_KEY: Cell<(i32, i32)> = const { Cell::new((0, 0)) }; // (thumb_cell_w, line_h) of cached labels
    pub(crate) static FONTS: Cell<(isize, isize)> = const { Cell::new((0, 0)) }; // (name, details) fonts of the list rows
    pub(crate) static FONT_NAME_UL: Cell<isize> = const { Cell::new(0) }; // underlined name font for single-click hover/link mode
    pub(crate) static EDIT_ROW: Cell<isize> = const { Cell::new(-1) }; // row currently being renamed inline
    pub(crate) static EDIT_RECT: Cell<RECT> = const { Cell::new(RECT { left: 0, top: 0, right: 0, bottom: 0 }) }; // clamped rect for the rename EDIT control
    static THUMB_RENAME: Cell<Option<ThumbRenameAnchor>> = const { Cell::new(None) }; // active icon/thumbnail inline rename anchor
}

/// Clears shared row and group-heading hover state when rows or views change.
pub(crate) fn reset_hover() {
    ROWHOT.set(-1);
    HDRHOT.set(-1);
}

/// UTF-16 code-unit length of the stem to pre-select on rename (keeps file extensions unselected).
pub(crate) fn stem_utf16_len(name: &str, is_dir: bool) -> usize {
    let name = name.rsplit('\\').next().unwrap_or(name); // a search hit's row holds the whole path, the box only the name
    if is_dir { return name.encode_utf16().count(); }
    match name.rfind('.') {
        Some(dot) if dot > 0 => name[..dot].encode_utf16().count(),
        _ => name.encode_utf16().count(),
    }
}

/// The name to rename `from` to: a shortcut's `.lnk` / `.url` / `.pif` is never shown by Windows, so a typed name
/// without it keeps it; the Shell's rename drops it otherwise and the shortcut no longer opens (#986).
pub(crate) fn keep_link_ext(from: &std::path::Path, new: String) -> String {
    let Some(ext) = from.extension().and_then(|e| e.to_str()).filter(|e| ["lnk", "url", "pif"].iter().any(|x| e.eq_ignore_ascii_case(x))) else { return new };
    if std::path::Path::new(&new).extension().is_some_and(|e| e.eq_ignore_ascii_case(ext)) { new } else { format!("{new}.{ext}") }
}

/// True when `name` cannot be a file name: \ / : * ? " < > | or a control character (a rename to it is refused with an explanation, #683).
pub(crate) fn has_invalid_name_chars(name: &str) -> bool {
    name.chars().any(|c| c.is_control() || matches!(c, '\\' | '/' | ':' | '*' | '?' | '"' | '<' | '>' | '|'))
}

/// Pure: the complete real name and UTF-16 stem length to put in a rename box. Hidden extensions stay display-only:
/// the edit control always carries the real extension and selects only the stem (#4257).
pub(crate) fn rename_box(name: &str, is_dir: bool) -> (String, usize) {
    let full = crate::hide_ext::rename_label(name);
    let stem = stem_utf16_len(&full, is_dir);
    (full, stem)
}

/// Computes the expanded inline-rename rectangle for icon/thumbnail view so the entire wrapped filename
/// is visible and highlighted without 2-line clipping, clamped cleanly within the list client viewport.
/// Returns `(rect, needs_vscroll)`.
pub(crate) fn compute_thumb_rename_rect(
    cx: i32,
    top: i32,
    box_w: i32,
    lines: i32,
    line_h: i32,
    client_w: i32,
    client_h: i32,
    pad_y: i32,
    margin: i32,
) -> (RECT, bool) {
    let w = box_w.clamp(sc(64).max(32), (client_w - margin * 2).max(sc(64).max(32)));
    let want_h = (lines.max(1) * line_h.max(12) + pad_y * 2).max(line_h.max(12) + pad_y * 2);
    let max_h = (client_h - margin * 2).max(line_h.max(12) + pad_y * 2);
    let needs_vscroll = want_h > max_h;
    let h = want_h.min(max_h);
    let max_left = (client_w - w - margin).max(margin);
    let left = (cx - w / 2).clamp(margin, max_left);
    let max_top = (client_h - h - margin).max(margin);
    let y = top.clamp(margin, max_top);
    (rc(left, y, left + w, y + h), needs_vscroll)
}

/// Resizes an active icon/thumbnail view inline rename `EDIT` control to fit its full current text
/// (multi-line height in thumbnail/icon view; expanded width in Small Icons / List view).
pub unsafe fn sync_thumb_rename_rect(edit: HWND) {
    let Some(a) = THUMB_RENAME.get() else { return };
    if edit.is_null() || a.list.is_null() { return; }
    let mut cr: RECT = std::mem::zeroed();
    if GetClientRect(a.list, &mut cr) == 0 || cr.right <= 0 || cr.bottom <= 0 { return; }
    let dc = GetDC(edit);
    let f = SendMessageW(edit, WM_GETFONT, 0, 0) as HGDIOBJ;
    let old = if !f.is_null() { SelectObject(dc, f) } else { ptr::null_mut() };
    let mut tm: TEXTMETRICW = std::mem::zeroed();
    GetTextMetricsW(dc, &mut tm);
    let line_h = (tm.tmHeight + tm.tmExternalLeading).max(sc(14).max(12));
    let len = GetWindowTextLengthW(edit).max(0) as usize;
    let mut buf = vec![0u16; len + 1];
    let got = if len > 0 { GetWindowTextW(edit, buf.as_mut_ptr(), buf.len() as i32).max(0) as usize } else { 0 };
    let text = String::from_utf16_lossy(&buf[..got]);
    let margin = sc(4).max(4);
    let pad_y = sc(4).max(3);
    let (er, vscroll) = if a.multiline {
        let single_w = label_width(dc, &text) + sc(16);
        let box_w = single_w.clamp(a.min_w, a.max_w).min((cr.right - margin * 2).max(a.min_w));
        let inner_w = (box_w - sc(12)).max(sc(40));
        let mut mr = RECT { left: 0, top: 0, right: inner_w, bottom: 0 };
        if got > 0 {
            DrawTextW(dc, buf.as_ptr(), got as i32, &mut mr, DT_CALCRECT | DT_WORDBREAK | DT_EDITCONTROL | DT_NOPREFIX);
        }
        let est_lines = ((mr.bottom - mr.top + line_h - 1) / line_h).max(1);
        // Set width first so the EDIT control lays out exact line wraps, then verify with EM_GETLINECOUNT.
        let (pre_r, _) = compute_thumb_rename_rect(a.cx, a.top, box_w, est_lines, line_h, cr.right, cr.bottom, pad_y, margin);
        EDIT_RECT.set(pre_r);
        SetWindowPos(edit, ptr::null_mut(), pre_r.left, pre_r.top, pre_r.right - pre_r.left, pre_r.bottom - pre_r.top, SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
        let actual_lines = (SendMessageW(edit, 0x00BA /* EM_GETLINECOUNT */, 0, 0) as i32).max(est_lines);
        let lines = actual_lines.max(1);
        let (mut r, need_vs) = compute_thumb_rename_rect(a.cx, a.top, box_w, lines, line_h, cr.right, cr.bottom, pad_y, margin);
        if need_vs {
            // Re-measure with scrollbar room when a very long name exceeds the viewport height.
            let sb_w = GetSystemMetrics(SM_CXVSCROLL).max(sc(16));
            let (r2, vs2) = compute_thumb_rename_rect(a.cx, a.top, (box_w + sb_w).min(cr.right - margin * 2), lines, line_h, cr.right, cr.bottom, pad_y, margin);
            r = r2;
            (r, vs2)
        } else {
            (r, false)
        }
    } else {
        let single_w = (label_width(dc, &text) + sc(22)).clamp(a.min_w, (cr.right - a.left_anchor - margin).max(a.min_w));
        let h = (line_h + pad_y * 2).max(sc(22));
        let top = a.top.clamp(margin, (cr.bottom - h - margin).max(margin));
        let left = a.left_anchor.clamp(margin, (cr.right - single_w - margin).max(margin));
        (rc(left, top, left + single_w, top + h), false)
    };
    if !old.is_null() { SelectObject(dc, old); }
    ReleaseDC(edit, dc);
    EDIT_RECT.set(er);
    let _ = ShowScrollBar(edit, SB_VERT, i32::from(vscroll));
    SetWindowPos(edit, ptr::null_mut(), er.left, er.top, er.right - er.left, er.bottom - er.top, SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
    InvalidateRect(edit, ptr::null(), 1);
}

/// Scrolls a clamped multiline thumbnail rename EDIT control vertically on mouse wheel.
pub unsafe fn scroll_thumb_rename(edit: HWND, wheel_delta: i16) -> bool {
    if !THUMB_RENAME.get().is_some_and(|a| a.multiline) { return false; }
    let lines = if wheel_delta > 0 { -2isize } else { 2isize };
    SendMessageW(edit, 0x00B6 /* EM_LINESCROLL */, 0, lines);
    true
}

/// Aligns and styles the native SysListView32 rename EDIT control to match list_draw's custom row layout.
pub unsafe fn begin_rename(list: HWND, edit: HWND, item: usize, is_dir: bool, name: &str) {
    let (drives, thumbs) = ST.with(|c| c.try_borrow().map_or((false, true), |s| (this_pc(&s.dir) && !searching(), s.thumbs)));
    // The list fills the box from display_label (which may hide the extension) after LVN_BEGINLABELEDIT returns:
    // in every view, including Details, replace that text with the real name and select only its stem.
    let (full, stem) = rename_box(name, is_dir);
    if thumbs && !drives {
        let mut cr: RECT = std::mem::zeroed();
        GetClientRect(list, &mut cr);
        let mut lbl = RECT { left: LVIR_LABEL as i32, ..std::mem::zeroed() };
        let mut bnd = RECT { left: LVIR_BOUNDS as i32, ..std::mem::zeroed() };
        let has_lbl = SendMessageW(list, LVM_GETITEMRECT, item, &mut lbl as *mut _ as isize) != 0 && lbl.right > lbl.left;
        let has_bnd = SendMessageW(list, LVM_GETITEMRECT, item, &mut bnd as *mut _ as isize) != 0 && bnd.right > bnd.left;
        let style = GetWindowLongPtrW(edit, GWL_STYLE) as u32;
        let multiline = (style & ES_MULTILINE as u32) != 0 && !viewmode::compact_icon();
        let (cx, top, left_anchor, min_w, max_w) = if multiline {
            let cx = if has_bnd { (bnd.left + bnd.right) / 2 } else if has_lbl { (lbl.left + lbl.right) / 2 } else { cr.right / 2 };
            let top = if has_lbl { lbl.top - sc(2) } else if has_bnd { bnd.bottom - sc(36) } else { sc(8) };
            let base_w = thumb_cell_w().max(if has_lbl { lbl.right - lbl.left } else { sc(96) });
            let max_w = (base_w + sc(60)).min((cr.right - sc(8)).max(base_w));
            (cx, top, lbl.left, base_w, max_w)
        } else {
            let left = if has_lbl { lbl.left } else { sc(8) };
            let top = if has_lbl { lbl.top - sc(2) } else { sc(8) };
            let min_w = (if has_lbl { lbl.right - lbl.left } else { sc(120) }).max(sc(100));
            let max_w = (cr.right - left - sc(8)).max(min_w);
            (left + min_w / 2, top, left, min_w, max_w)
        };
        EDIT_ROW.set(item as isize);
        THUMB_RENAME.set(Some(ThumbRenameAnchor { list, cx, top, left_anchor, min_w, max_w, multiline }));
        if multiline {
            let pad = sc(4).max(3) & 0xFFFF;
            SendMessageW(edit, 0x00D3 /* EM_SETMARGINS */, 0x0003, (pad | (pad << 16)) as isize);
        }
        let _ = crate::wm::LABEL_FULL.post(edit as isize, (w(&full), stem));
        return;
    }
    THUMB_RENAME.set(None);
    let _ = crate::wm::LABEL_FULL.post(edit as isize, (w(&full), stem));
    let mut r = RECT { left: LVIR_BOUNDS as i32, ..std::mem::zeroed() };
    if SendMessageW(list, LVM_GETITEMRECT, item, &mut r as *mut _ as isize) == 0 { return; }
    let cw0 = SendMessageW(list, LVM_GETCOLUMNWIDTH, 0, 0) as i32;
    let himl = SendMessageW(list, LVM_GETIMAGELIST, LVSIL_SMALL as usize, 0);
    let (mut iw, mut ih) = (0, 0);
    ImageList_GetIconSize(himl as _, &mut iw, &mut ih);
    let left = r.left + icon_x() + iw + sc(12);
    let right = (r.left + cw0 - sc(12)).max(left + sc(48));
    let eh = sc(text_size::edit_height()).min((r.bottom - r.top - sc(8)).max(sc(16)));
    let top = (r.top + r.bottom - eh) / 2;
    let er = rc(left, top, right, top + eh);
    EDIT_ROW.set(item as isize);
    EDIT_RECT.set(er);
    SendMessageW(edit, WM_SETFONT, list_fonts().0 as usize, 1);
    let style = GetWindowLongPtrW(edit, GWL_STYLE);
    SetWindowLongPtrW(edit, GWL_STYLE, style & !(WS_BORDER as isize));
    SetWindowPos(edit, ptr::null_mut(), er.left, er.top, er.right - er.left, er.bottom - er.top, SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
    redraw_row(list, item as isize);
}

/// Prevents SysListView32 from shrinking or shifting the rename EDIT control while typing.
pub unsafe fn clamp_rename_pos(lp: LPARAM) {
    if EDIT_ROW.get() < 0 { return; }
    let wp = &mut *(lp as *mut WINDOWPOS);
    if (wp.flags & SWP_HIDEWINDOW) != 0 { return; }
    let r = EDIT_RECT.get();
    if r.right <= r.left || r.bottom <= r.top { return; }
    wp.x = r.left;
    wp.y = r.top;
    wp.cx = r.right - r.left;
    wp.cy = r.bottom - r.top;
}

/// Clears inline rename state and repaints the row when editing ends or cancels.
pub unsafe fn end_rename(list: HWND) {
    THUMB_RENAME.set(None);
    EDIT_RECT.set(rc(0, 0, 0, 0));
    let prev = EDIT_ROW.replace(-1);
    if prev >= 0 && !list.is_null() { redraw_row(list, prev); }
}

/// Clears icon-view rename anchor if the edit HWND is destroyed without LVN_ENDLABELEDITW.
pub fn clear_thumb_rename() {
    THUMB_RENAME.set(None);
    EDIT_RECT.set(rc(0, 0, 0, 0));
    EDIT_ROW.set(-1);
}

pub(crate) fn list_fonts() -> (isize, isize) {
    if FONTS.get().0 == 0 { FONTS.set((font(text_size::dip(14), 400, ui_face()), font(text_size::dip(13), 400, ui_face()))); }
    FONTS.get()
}

pub(crate) fn list_name_font(f_name: isize, hot: bool) -> isize {
    if !crate::actions::underline_label(hot) { return f_name; }
    if FONT_NAME_UL.get() == 0 { FONT_NAME_UL.set(font_ul(text_size::dip(14), 400, ui_face())); }
    let ul = FONT_NAME_UL.get();
    if ul != 0 { ul } else { f_name }
}

#[cfg(test)]
mod rename_rect_tests {
    use super::*;

    #[test]
    fn thumb_rename_rect_expands_for_multiline_names_and_clamps_to_viewport() {
        set_dpi(96);
        let (r2, vs2) = compute_thumb_rename_rect(200, 120, 140, 2, 18, 800, 600, 4, 4);
        let (r5, vs5) = compute_thumb_rename_rect(200, 120, 140, 5, 18, 800, 600, 4, 4);
        assert!(!vs2 && !vs5);
        assert!(r5.bottom - r5.top > r2.bottom - r2.top, "5-line filename must grow taller than 2-line box");
        assert_eq!(r5.bottom - r5.top, 5 * 18 + 8);
        assert_eq!((r5.left + r5.right) / 2, 200);

        // Near bottom edge: shifts upward to stay visible inside the list viewport.
        let (rb, vsb) = compute_thumb_rename_rect(200, 550, 140, 5, 18, 800, 600, 4, 4);
        assert!(!vsb);
        assert!(rb.bottom <= 596 && rb.top >= 4);

        // Extreme filename taller than the viewport enables vertical scroll without clipping off-screen.
        let (rx, vsx) = compute_thumb_rename_rect(200, 50, 140, 40, 18, 800, 300, 4, 4);
        assert!(vsx);
        assert_eq!((rx.top, rx.bottom), (4, 296));
    }
}
