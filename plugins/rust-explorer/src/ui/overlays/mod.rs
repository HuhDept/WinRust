//! rust-explorer: custom-draw guards, painted-item tracking, and item overlays (shortcut arrows & check boxes, #2759).
#![allow(unsafe_op_in_unsafe_fn)]
use super::*;

pub(crate) mod checks;

/// `NMLVCUSTOMDRAW.dwItemType` constants from Win32 `commctrl.h`.
pub(crate) const LVCDI_ITEM: u32 = 0x0000_0000;
pub(crate) const LVCDI_GROUP: u32 = 0x0000_0001;
pub(crate) const LVCDI_ITEMSLIST: u32 = 0x0000_0002;

thread_local! {
    static LAYOUT_DEPTH: RefCell<HashMap<isize, u32>> = RefCell::new(HashMap::new());
    static OVERLAY_ACTIVE: Cell<bool> = const { Cell::new(false) };
    /// Balanced stack of active `(list_hwnd, hdc, painted_items)` frames so nested/reentrant paints never clobber outer frames.
    static PAINTED_FRAMES: RefCell<Vec<(isize, isize, Vec<usize>)>> = const { RefCell::new(Vec::new()) };
    #[cfg(test)]
    static TEST_OVERLAY_STATS: Cell<(usize, usize)> = const { Cell::new((0, 0)) };
}

#[cfg(test)]
pub(crate) fn record_test_overlay_pass(items: usize) {
    let (passes, total) = TEST_OVERLAY_STATS.get();
    TEST_OVERLAY_STATS.set((passes + 1, total + items));
}

#[cfg(test)]
pub(crate) fn take_test_overlay_stats() -> (usize, usize) {
    TEST_OVERLAY_STATS.replace((0, 0))
}

/// True when `r` has positive width and height.
#[inline]
pub(crate) fn non_empty_rect(r: RECT) -> bool { r.right > r.left && r.bottom > r.top }

/// True when two rectangles overlap with non-zero area.
#[inline]
pub(crate) fn rects_intersect(a: RECT, b: RECT) -> bool {
    a.left < b.right && a.right > b.left && a.top < b.bottom && a.bottom > b.top
}

/// Pure predicate for a whole-list custom-draw surface notification (rejects empty-rect layout/measurement passes
/// and per-item/per-group sub-notifications that arrive outside the final double-buffered frame).
#[inline]
pub(crate) fn list_surface_rect(item_type: u32, r: RECT) -> bool {
    item_type == LVCDI_ITEMSLIST && non_empty_rect(r)
}

/// True when `cd` is a genuine whole-list paint pass (`LVCDI_ITEMSLIST` with a non-empty paint rectangle).
#[inline]
pub(crate) fn list_surface(cd: &NMLVCUSTOMDRAW) -> bool {
    list_surface_rect(cd.dwItemType, cd.nmcd.rc)
}

/// Scoped per-HWND layout guard: suppresses custom-draw overlays & group headings while the list's view mode,
/// image lists, spacing, groups, or rows are being mutated.
pub(crate) struct LayoutGuard(isize);

impl Drop for LayoutGuard {
    fn drop(&mut self) {
        if self.0 == 0 { return; }
        LAYOUT_DEPTH.with_borrow_mut(|m| {
            if let Some(d) = m.get_mut(&self.0) {
                *d = d.saturating_sub(1);
                if *d == 0 { m.remove(&self.0); }
            }
        });
    }
}

pub(crate) fn layout_guard(list: HWND) -> LayoutGuard {
    let key = list as isize;
    if key != 0 {
        LAYOUT_DEPTH.with_borrow_mut(|m| *m.entry(key).or_insert(0) += 1);
    }
    LayoutGuard(key)
}

#[inline]
pub(crate) fn in_layout(list: HWND) -> bool {
    let key = list as isize;
    key != 0 && LAYOUT_DEPTH.with_borrow(|m| m.get(&key).copied().unwrap_or(0) > 0)
}

/// Reentrancy guard preventing nested `NM_CUSTOMDRAW` callbacks triggered by item queries from recursing into overlays.
pub(crate) struct OverlayPaintGuard;

impl Drop for OverlayPaintGuard {
    fn drop(&mut self) { OVERLAY_ACTIVE.set(false); }
}

pub(crate) fn try_enter_overlay_paint() -> Option<OverlayPaintGuard> {
    if OVERLAY_ACTIVE.replace(true) { None } else { Some(OverlayPaintGuard) }
}

/// Pushes a balanced painted-item frame for `(list, dc)` during a valid `CDDS_PREPAINT`.
/// Always pushes a fresh frame (never overwrites top) so even same-DC reentrant paints stay balanced.
pub(crate) fn begin_paint_frame(list: HWND, dc: HDC) {
    let key = (list as isize, dc as isize);
    PAINTED_FRAMES.with_borrow_mut(|stack| {
        if stack.len() >= 16 { stack.remove(0); }
        stack.push((key.0, key.1, Vec::with_capacity(64)));
    });
}

/// Records `item` as painted during the active `CDDS_PREPAINT`..`CDDS_POSTPAINT` frame of `(list, dc)`.
pub(crate) fn record_painted_item(list: HWND, dc: HDC, item: usize) {
    let key = (list as isize, dc as isize);
    PAINTED_FRAMES.with_borrow_mut(|stack| {
        if let Some(frame) = stack.iter_mut().rev().find(|f| (f.0, f.1) == key) {
            frame.2.push(item);
        }
    });
}

/// Consumes and deduplicates the item indices painted in the matching `(list, dc)` frame without disturbing outer frames.
pub(crate) fn take_painted_items(list: HWND, dc: HDC) -> Vec<usize> {
    let key = (list as isize, dc as isize);
    let mut items = PAINTED_FRAMES.with_borrow_mut(|stack| {
        stack.iter().rposition(|f| (f.0, f.1) == key).map_or_else(Vec::new, |idx| stack.remove(idx).2)
    });
    if items.len() > 1 {
        items.sort_unstable();
        items.dedup();
    }
    items
}

/// Dirty clip rectangle of `dc` intersected with `cr`.
pub(crate) unsafe fn clip_rect(dc: HDC, cr: RECT) -> RECT {
    let mut cb: RECT = std::mem::zeroed();
    if GetClipBox(dc, &mut cb) != 0 && non_empty_rect(cb) {
        rc(cb.left.max(cr.left), cb.top.max(cr.top), cb.right.min(cr.right), cb.bottom.min(cr.bottom))
    } else {
        cr
    }
}

/// Selects the ListView image list slot (`LVSIL_SMALL` vs `LVSIL_NORMAL`) for a native `LV_VIEW_*` mode.
fn image_list_for_view(view: u32) -> u32 {
    if view == LV_VIEW_SMALLICON || view == LV_VIEW_LIST { LVSIL_SMALL } else { LVSIL_NORMAL }
}

/// Centers the active image-list icon square inside `LVIR_ICON` `r`.
/// ComCtl32 centers the `(iw, ih)` bitmap inside a wider or taller `LVIR_ICON`, and grouped views pad `ghiml` with
/// transparent rows above the actual `iw x iw` picture, so the square sits at the bottom of that centered bitmap.
fn icon_square(r: RECT, icon_size: Option<(i32, i32)>) -> Option<RECT> {
    let (w, h) = (r.right.saturating_sub(r.left), r.bottom.saturating_sub(r.top));
    if w <= 0 || h <= 0 { return None; }
    let (left, top, px) = match icon_size {
        Some((iw, ih)) if iw > 0 && ih > 0 => {
            let (iw_eff, ih_eff) = (iw.min(w), ih.min(h));
            let px = iw_eff.min(ih_eff);
            let left = r.left + (w - px) / 2;
            let top = r.top + (h - ih_eff) / 2 + (ih_eff - px);
            (left, top, px)
        }
        _ => {
            let px = w.min(h);
            let left = r.left + (w - px) / 2;
            let top = if h.saturating_sub(w) > 2 { r.bottom - px } else { r.top + (h - px) / 2 };
            (left, top, px)
        }
    };
    Some(rc(left, top, left + px, top + px))
}

pub(super) unsafe fn list_icon_size(list: HWND) -> Option<(i32, i32)> {
    let kind = image_list_for_view(SendMessageW(list, LVM_GETVIEW, 0, 0) as u32);
    let himl = SendMessageW(list, LVM_GETIMAGELIST, kind as usize, 0);
    if himl == 0 { return None; }
    let (mut iw, mut ih) = (0, 0);
    (ImageList_GetIconSize(himl as _, &mut iw, &mut ih) != 0 && iw > 0 && ih > 0).then_some((iw, ih))
}

/// The square of item `i`'s picture in the icon views, while a part of it shows inside `cr`.
/// Callers pass `icon_size` fetched once per paint pass via `list_icon_size(list)`.
pub(super) unsafe fn picture(list: HWND, i: usize, cr: RECT, icon_size: Option<(i32, i32)>) -> Option<RECT> {
    let mut r = RECT { left: LVIR_ICON as i32, ..std::mem::zeroed() };
    if SendMessageW(list, LVM_GETITEMRECT, i, &mut r as *mut _ as isize) == 0 { return None; }
    if !rects_intersect(r, cr) { return None; }
    icon_square(r, icon_size).filter(|&sq| rects_intersect(sq, cr))
}

/// Where a details row's icon starts, from the row's left edge: after its check box, if there are any.
pub(crate) fn icon_x() -> i32 { sc(if checks::on() { 38 } else { 16 }) }

/// Draws the shortcut arrow over painted .lnk/.url rows and registered shell icon overlays over other rows.
pub(crate) unsafe fn draw_link_arrows_for(list: HWND, dc: HDC, cr: RECT, clip: RECT, details: bool, items: &[usize]) {
    if items.is_empty() || !non_empty_rect(clip) { return; }
    let (mut iw, mut ih) = (0, 0);
    let icon_size = if details {
        let himl = SendMessageW(list, LVM_GETIMAGELIST, LVSIL_SMALL as usize, 0);
        if himl != 0 { ImageList_GetIconSize(himl as _, &mut iw, &mut ih); }
        if iw <= 0 || ih <= 0 { return; }
        None
    } else {
        list_icon_size(list)
    };
    let spacing = compact::cur();
    for &i in items {
        let Some((dir, name, link, path, has_picture)) = ST.with(|c| c.try_borrow().ok().and_then(|st| {
            let r = st.rows.get(i)?;
            if r.hdr || (this_pc(&st.dir) && !searching()) { return None; }
            let thumbs = st.thumbs && !viewmode::compact_icon() && !icons_only::on();
            Some((st.dir.clone(), r.name.clone(), crate::desk_arrow::is_shortcut_name(&r.name), crate::exact::row_path(&st.dir, &r.name), thumbs && r.thumb >= 0))
        })) else { continue; };
        let at = if details {
            let mut r = RECT { left: LVIR_BOUNDS as i32, ..std::mem::zeroed() };
            if SendMessageW(list, LVM_GETITEMRECT, i, &mut r as *mut _ as isize) != 0 && rects_intersect(r, clip) {
                let (pt, pb) = (r.top + sc(spacing.card_top), r.bottom - sc(spacing.card_bottom));
                let px = iw.min(ih);
                Some((r.left + icon_x(), (pt + pb - ih) / 2 + (ih - px), px))
            } else {
                None
            }
        } else if let Some(r) = picture(list, i, cr, icon_size) && rects_intersect(r, clip) {
            Some((r.left, r.top, r.right - r.left))
        } else {
            None
        };
        let Some((x, y, px)) = at else { continue; };
        let shell_drawn = if !has_picture && crate::clipcue::state(&path) != crate::clipcue::CUT {
            let target = crate::shell_badges::Target { dir: &dir, i, name: &name, path: &path };
            crate::shell_badges::draw_for(GetParent(list), dc, &target, x, y, px)
        } else {
            false
        };
        if needs_arrow_fallback(link, shell_drawn) {
            crate::desk_arrow::draw_overlay(dc, x, y, px);
        }
    }
}

/// A shortcut without a successfully drawn shell-composited icon keeps its own arrow. Shell thumbnails do not
/// include shortcut arrows, so pictures need this fallback just like plain icons; a successful composite includes it.
fn needs_arrow_fallback(link: bool, shell_drawn: bool) -> bool {
    link && !shell_drawn
}

/// In Explorer-themed icon views, ComCtl32 paints an expanded selected item on top of lower rows using a
/// translucent `LVP_LISTITEM` fill, letting the thumbnail and text underneath bleed through. Filling the
/// item's full bounding rectangle with opaque `listbg()` (white in light mode, dark in dark mode) right
/// before ComCtl32 draws the selected item keeps expanded long filenames crisp and completely opaque.
pub(crate) unsafe fn opaque_selected_backing(list: HWND, cd: &NMLVCUSTOMDRAW) {
    if desk() || cd.dwItemType != LVCDI_ITEM { return; }
    let i = cd.nmcd.dwItemSpec;
    let selected = (cd.nmcd.uItemState & CDIS_SELECTED) != 0
        || (SendMessageW(list, LVM_GETITEMSTATE, i, LVIS_SELECTED as isize) as u32 & LVIS_SELECTED) != 0;
    if !selected { return; }
    let mut r = RECT { left: LVIR_BOUNDS as i32, ..std::mem::zeroed() };
    if SendMessageW(list, LVM_GETITEMRECT, i, &mut r as *mut _ as isize) != 0 && non_empty_rect(r) {
        fill_rect_solid(cd.nmcd.hdc, &r, listbg());
    }
}

/// The NTFS mark's colour of item `i` — compressed blue, encrypted green — selected or not, and `None`
/// when the row carries no mark, is a heading, or the View menu switch is off.
pub(crate) unsafe fn ntfs_mark_ink(i: usize) -> Option<u32> {
    let mark = ST.with(|c| {
        let Ok(s) = c.try_borrow() else { return ntfs_marks::NONE };
        s.rows.get(i).filter(|r| !r.hdr).map_or(ntfs_marks::NONE, |r| r.ntfs)
    });
    ntfs_marks::shown_ink(mark, winrust_common::style::style().light())
}

/// The name colour of item `i` for the icon views' `clrText`: the NTFS mark's colour and `None` when the
/// row keeps the usual text: no mark, a heading, or selected. Callers set it as `clrText` before the native
/// paint draws the label. A selected label is left to `mark_selected_labels`: the Explorer theme draws
/// selected labels from its own highlight palette and ignores `clrText` (#4358).
pub(crate) unsafe fn ntfs_row_ink(list: HWND, i: usize) -> Option<u32> {
    let sel = (SendMessageW(list, LVM_GETITEMSTATE, i, (LVIS_SELECTED | LVIS_DROPHILITED) as isize) as u32) & (LVIS_SELECTED | LVIS_DROPHILITED) != 0; // or a drag is over it
    if sel { return None; }
    ntfs_mark_ink(i)
}

/// Recolours the labels of selected compressed and encrypted items in the icon views: the theme paints a
/// selected label from its highlight palette and ignores `clrText`, so the mark's ink goes over the
/// already-painted label — the sampled selection fill stands in for the native text first (no white
/// bleeding through), then the name is drawn in the ink with the bounded label's flags. A label a group
/// heading clips is left to `draw_bounded_label`, which recolours it itself.
pub(crate) unsafe fn mark_selected_labels(list: HWND, dc: HDC, clip: RECT, items: &[usize]) {
    if desk() || items.is_empty() { return; }
    for &i in items {
        let sel = (SendMessageW(list, LVM_GETITEMSTATE, i, (LVIS_SELECTED | LVIS_DROPHILITED) as isize) as u32) & (LVIS_SELECTED | LVIS_DROPHILITED) != 0;
        if !sel { continue; }
        let Some(ink) = ntfs_mark_ink(i) else { continue };
        let mut lr = RECT { left: LVIR_LABEL as i32, ..std::mem::zeroed() };
        if SendMessageW(list, LVM_GETITEMRECT, i, &mut lr as *mut _ as isize) == 0 || !rects_intersect(lr, clip) { continue; }
        if super::groups::label_under_heading(list, i) { continue; }
        let Some(bg) = painted_background(dc, lr) else { continue };
        let mut name = [0u16; 260];
        let mut item: LVITEMW = std::mem::zeroed();
        item.pszText = name.as_mut_ptr();
        item.cchTextMax = name.len() as i32;
        let len = SendMessageW(list, LVM_GETITEMTEXTW, i, &mut item as *mut _ as isize);
        if len <= 0 { continue; }
        let saved = SaveDC(dc);
        if saved == 0 { continue; }
        fill_rect_solid(dc, &lr, bg);
        SelectObject(dc, SendMessageW(list, WM_GETFONT, 0, 0) as _);
        SetTextColor(dc, ink);
        SetBkMode(dc, TRANSPARENT as i32);
        let mut tr = lr;
        DrawTextW(dc, name.as_ptr(), len as i32, &mut tr, DT_NOPREFIX | DT_CENTER | DT_WORDBREAK | DT_EDITCONTROL | DT_END_ELLIPSIS);
        RestoreDC(dc, saved);
    }
}

/// The dominant colour of `r`'s painted label area. A grid strictly inside `r` (which is already inset from
/// `LVIR_LABEL`) stays within the selection fill, and the majority keeps glyphs or stray edge pixels from
/// hijacking the wash colour, whatever the theme picked for selected text.
unsafe fn painted_background(dc: HDC, r: RECT) -> Option<u32> {
    let (w, h) = (r.right - r.left, r.bottom - r.top);
    let (ix, iy) = (w * 15 / 100, h * 20 / 100);
    let (x0, x1) = (r.left + ix, r.right - 1 - ix);
    let (y0, y1) = (r.top + iy, r.bottom - 1 - iy);
    if x0 >= x1 || y0 >= y1 { return None; }
    let mut samples = Vec::with_capacity(15);
    for gy in 0..3 {
        let y = y0 + (y1 - y0) * gy / 2;
        for gx in 0..5 {
            let x = x0 + (x1 - x0) * gx / 4;
            let c = GetPixel(dc, x, y);
            if c != CLR_INVALID { samples.push(c & 0xFF_FFFF); }
        }
    }
    crate::clipcue::background_mode(&samples)
}

/// Washes `r` with `bg` at `CUT_WASH_ALPHA`, fading whatever ComCtl32 painted toward `bg` without erasing it.
unsafe fn wash(dc: HDC, r: RECT, bg: u32) {
    let mdc = CreateCompatibleDC(dc);
    let bmp = CreateCompatibleBitmap(dc, 1, 1);
    let old = SelectObject(mdc, bmp);
    SetPixel(mdc, 0, 0, bg);
    let bf = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: crate::clipcue::CUT_WASH_ALPHA, AlphaFormat: 0 };
    AlphaBlend(dc, r.left, r.top, r.right - r.left, r.bottom - r.top, mdc, 0, 0, 1, 1, bf);
    SelectObject(mdc, old);
    DeleteObject(bmp);
    DeleteDC(mdc);
}

/// `LVIS_CUT` only fades the icon in the native list. The Explorer theme draws selected labels from its
/// highlight colours and ignores `clrText`, so fade the already-painted labels of cut items toward the
/// actual selection fill on POSTPAINT, leaving selection, focus rectangle and accelerator drawing in place (#4358).
pub(crate) unsafe fn fade_cut_labels(list: HWND, dc: HDC, clip: RECT, items: &[usize]) {
    if !crate::clipcue::any() || items.is_empty() { return; }
    for &i in items {
        let cut = ST.with(|c| c.try_borrow().ok().and_then(|st| {
            let r = st.rows.get(i).filter(|r| !r.hdr)?;
            Some(crate::clipcue::state(&crate::exact::row_path(&st.dir, &r.name)) == crate::clipcue::CUT)
        })).unwrap_or(false);
        if !cut { continue; }
        let mut lr = RECT { left: LVIR_LABEL as i32, ..std::mem::zeroed() };
        if SendMessageW(list, LVM_GETITEMRECT, i, &mut lr as *mut _ as isize) == 0 || !rects_intersect(lr, clip) { continue; }
        // Keep the selection border and ComCtl32's focus rectangle outside the wash.
        let pad = sc(2);
        let inner = rc(lr.left + pad, lr.top + pad, lr.right - pad, lr.bottom - pad);
        if !non_empty_rect(inner) { continue; }
        if let Some(bg) = painted_background(dc, inner) { wash(dc, inner, bg); }
    }
}

/// Custom-draw handler for the ungrouped icon/thumbnail/list view: ignores layout/measurement notifications and
/// active transitions, collects genuinely painted items, and paints overlays once on completed surface POSTPAINT.
pub(crate) unsafe fn icon_list_draw(cd: &mut NMLVCUSTOMDRAW) -> LRESULT {
    let list = cd.nmcd.hdr.hwndFrom;
    if in_layout(list) { return CDRF_DODEFAULT as isize; }
    match cd.nmcd.dwDrawStage {
        CDDS_PREPAINT => {
            if !list_surface(cd) { return CDRF_DODEFAULT as isize; }
            begin_paint_frame(list, cd.nmcd.hdc);
            (CDRF_NOTIFYITEMDRAW | CDRF_NOTIFYPOSTPAINT) as isize
        }
        CDDS_ITEMPREPAINT => {
            if cd.dwItemType == LVCDI_ITEM {
                record_painted_item(list, cd.nmcd.hdc, cd.nmcd.dwItemSpec);
                opaque_selected_backing(list, cd);
                // compressed and encrypted names take Explorer's colours in the icon views too
                if let Some(ink) = ntfs_row_ink(list, cd.nmcd.dwItemSpec) { cd.clrText = ink; }
            }
            CDRF_DODEFAULT as isize
        }
        CDDS_POSTPAINT => {
            if !list_surface(cd) { return CDRF_DODEFAULT as isize; }
            let items = take_painted_items(list, cd.nmcd.hdc);
            let Some(_guard) = try_enter_overlay_paint() else { return CDRF_DODEFAULT as isize };
            let mut cr: RECT = std::mem::zeroed();
            GetClientRect(list, &mut cr);
            let clip = clip_rect(cd.nmcd.hdc, cr);
            #[cfg(test)]
            record_test_overlay_pass(items.len());
            mark_selected_labels(list, cd.nmcd.hdc, clip, &items);
            fade_cut_labels(list, cd.nmcd.hdc, clip, &items);
            draw_link_arrows_for(list, cd.nmcd.hdc, cr, clip, false, &items);
            if !desk() && type_badges::on() { type_badges::draw_for(list, cd.nmcd.hdc, cr, clip, &items); }
            checks::draw_for(list, cd.nmcd.hdc, cr, clip, &items);
            if let Some(mr) = marquee_rect_for(list) { draw_marquee(cd.nmcd.hdc, cr, mr); }
            CDRF_DODEFAULT as isize
        }
        _ => CDRF_DODEFAULT as isize,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn list_surface_accepts_only_nonempty_itemslist_notifications() {
        let full = rc(0, 0, 800, 600);
        let empty = rc(0, 0, 0, 0);
        assert!(list_surface_rect(LVCDI_ITEMSLIST, full));
        assert!(!list_surface_rect(LVCDI_ITEMSLIST, empty));
        assert!(!list_surface_rect(LVCDI_ITEMSLIST, rc(10, 10, 10, 50)));
        assert!(!list_surface_rect(LVCDI_ITEM, full));
        assert!(!list_surface_rect(LVCDI_ITEM, empty));
        assert!(!list_surface_rect(LVCDI_GROUP, full));
    }

    #[test]
    fn layout_guard_nests_per_hwnd_and_overlay_guard_blocks_reentrancy() {
        let a = 0x1001 as HWND;
        let b = 0x1002 as HWND;
        assert!(!in_layout(a) && !in_layout(b));
        {
            let _g1 = layout_guard(a);
            assert!(in_layout(a) && !in_layout(b));
            {
                let _g2 = layout_guard(a);
                let _gb = layout_guard(b);
                assert!(in_layout(a) && in_layout(b));
            }
            assert!(in_layout(a) && !in_layout(b));
        }
        assert!(!in_layout(a) && !in_layout(b));

        let og = try_enter_overlay_paint().expect("outer overlay pass enters");
        assert!(try_enter_overlay_paint().is_none(), "nested overlay pass is blocked");
        drop(og);
        assert!(try_enter_overlay_paint().is_some(), "re-enters cleanly after drop");
    }

    #[test]
    fn painted_frames_stay_balanced_across_nested_reentrant_paints() {
        let a = 0x2001 as HWND;
        let b = 0x2002 as HWND;
        let dc1 = 0x3001 as HDC;
        let dc2 = 0x3002 as HDC;
        begin_paint_frame(a, dc1);
        record_painted_item(a, dc1, 5);
        // Nested paint on a different DC must not clobber the outer frame.
        begin_paint_frame(a, dc2);
        record_painted_item(a, dc2, 99);
        record_painted_item(b, dc2, 77);
        assert_eq!(take_painted_items(a, dc2), [99]);
        // Nested paint on the EXACT SAME (HWND, HDC) must ALSO stay balanced without clearing the outer frame!
        begin_paint_frame(a, dc1);
        record_painted_item(a, dc1, 42);
        assert_eq!(take_painted_items(a, dc1), [42]);
        record_painted_item(a, dc1, 2);
        record_painted_item(a, dc1, 5);
        assert!(take_painted_items(b, dc1).is_empty());
        assert_eq!(take_painted_items(a, dc1), [2, 5]);
        assert!(take_painted_items(a, dc1).is_empty());
    }

    #[test]
    fn shortcut_arrow_fills_in_when_no_shell_composite_was_drawn() {
        assert!(needs_arrow_fallback(true, false), "shortcut without a successful shell composite keeps its arrow");
        assert!(!needs_arrow_fallback(true, true), "composited shell badge already includes the arrow");
        assert!(!needs_arrow_fallback(false, false), "regular files never receive a shortcut arrow");
    }

    fn rect_eq(a: Option<RECT>, b: Option<RECT>) -> bool {
        match (a, b) {
            (Some(x), Some(y)) => (x.left, x.top, x.right, x.bottom) == (y.left, y.top, y.right, y.bottom),
            (None, None) => true,
            _ => false,
        }
    }

    #[test]
    fn image_list_slot_matches_native_view_mode() {
        assert_eq!(image_list_for_view(LV_VIEW_SMALLICON), LVSIL_SMALL);
        assert_eq!(image_list_for_view(LV_VIEW_LIST), LVSIL_SMALL);
        assert_eq!(image_list_for_view(LV_VIEW_ICON), LVSIL_NORMAL);
    }

    #[test]
    fn icon_square_centers_square_icon_inside_wide_and_tall_lvir_icon() {
        assert!(rect_eq(icon_square(rc(100, 20, 184, 72), Some((48, 48))), Some(rc(118, 22, 166, 70))));
        assert!(rect_eq(icon_square(rc(10, 50, 26, 66), Some((16, 16))), Some(rc(10, 50, 26, 66))));
        assert!(rect_eq(icon_square(rc(10, 50, 30, 70), Some((16, 16))), Some(rc(12, 52, 28, 68))));
    }

    #[test]
    fn icon_square_places_grouped_padded_icon_at_bottom_of_centered_bitmap() {
        assert!(rect_eq(icon_square(rc(100, 20, 184, 92), Some((48, 68))), Some(rc(118, 42, 166, 90))));
        assert!(rect_eq(icon_square(rc(100, 20, 148, 88), Some((48, 68))), Some(rc(100, 40, 148, 88))));
    }

    #[test]
    fn icon_square_handles_fallback_clamping_and_empty_rects() {
        assert!(rect_eq(icon_square(rc(100, 20, 184, 68), None), Some(rc(118, 20, 166, 68))));
        assert!(rect_eq(icon_square(rc(100, 20, 148, 88), None), Some(rc(100, 40, 148, 88))));
        assert!(rect_eq(icon_square(rc(10, 20, 58, 68), Some((96, 96))), Some(rc(10, 20, 58, 68))));
        assert!(rect_eq(icon_square(rc(100, 20, 184, 68), Some((0, 48))), Some(rc(118, 20, 166, 68))));
        assert!(rect_eq(icon_square(rc(10, 10, 10, 50), Some((48, 48))), None));
        assert!(rect_eq(icon_square(rc(20, 10, 10, 50), None), None));
    }
}
