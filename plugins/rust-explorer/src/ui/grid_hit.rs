//! Hit-testing and pointer handling for thumbnail / icon grid items (`LV_VIEW_ICON`, `LV_VIEW_SMALLICON`,
//! `LV_VIEW_LIST`, and grouped icon views). Native Explorer-themed items highlight their entire `LVIR_BOUNDS`,
//! whereas `SysListView32`'s own `LVM_HITTEST` returns `-1` inside the padding around the picture/label and would
//! clear selection, swallow double-clicks, navigate up, or pass right-clicks through to the folder background menu.
#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use std::cell::Cell;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_MENU, VK_SHIFT};

thread_local! {
    static GRID_RCLICK: Cell<Option<(HWND, usize)>> = const { Cell::new(None) };
}

pub(crate) fn clear_grid_rclick() { GRID_RCLICK.set(None); }

#[inline]
pub(crate) fn pt_in_rect(r: RECT, pt: POINT) -> bool {
    pt.x >= r.left && pt.x < r.right && pt.y >= r.top && pt.y < r.bottom
}

/// Visible painted rectangle of a grid item: This PC drive tiles paint `grid_card_rect`; `LV_VIEW_ICON`
/// thumbnail cards paint `thumb_card_rect` (inset horizontally by half of `grid_gap_x` so the gap between
/// adjacent thumbnails stays open for marquee drag-selection); Small Icons / List use full `LVIR_BOUNDS`.
pub(crate) unsafe fn grid_item_rect(h: HWND, item: RECT) -> RECT {
    if drive_tiles::on(h) {
        grid_card_rect(item)
    } else if SendMessageW(h, LVM_GETVIEW, 0, 0) as u32 == LV_VIEW_ICON {
        thumb_card_rect(item)
    } else {
        item
    }
}

unsafe fn native_hit(h: HWND, pt: POINT) -> isize {
    let mut ht: LVHITTESTINFO = std::mem::zeroed();
    ht.pt = pt;
    SendMessageW(h, LVM_HITTEST, 0, &mut ht as *mut _ as isize)
}

/// Client-coordinate `LVIR_BOUNDS` rectangle of item `i`. Always uses `LVM_GETITEMRECT` rather than
/// `LVM_GETITEMPOSITION`, because on virtual (`LVS_OWNERDATA`) `SysListView32` controls `LVM_GETITEMPOSITION`
/// returns unscrolled view coordinates (and `i32::MAX` for uncached items), breaking hit-testing once scrolled.
unsafe fn item_bounds(h: HWND, i: usize) -> Option<RECT> {
    let mut r = RECT { left: LVIR_BOUNDS as i32, ..std::mem::zeroed() };
    (SendMessageW(h, LVM_GETITEMRECT, i, &mut r as *mut _ as isize) != 0).then_some(r)
}

fn activation_key_flags() -> u32 {
    let mut flags = 0u32;
    unsafe {
        if GetKeyState(VK_MENU as i32) < 0 { flags |= LVKF_ALT; }
        if GetKeyState(VK_CONTROL as i32) < 0 { flags |= LVKF_CONTROL; }
        if GetKeyState(VK_SHIFT as i32) < 0 { flags |= LVKF_SHIFT; }
    }
    flags
}

unsafe fn is_grouped_icons(h: HWND) -> bool {
    ST.with(|c| c.try_borrow().is_ok_and(|s| s.grouped_icons && s.glist == h))
}

/// Exact number of items per grid row (`LV_VIEW_ICON`/`LV_VIEW_SMALLICON`) or column (`LV_VIEW_LIST`)
/// within a contiguous item slice `base..base + count`.
unsafe fn grid_span_in(h: HWND, base: usize, count: usize, cx: i32, cy: i32, cr: RECT, is_list: bool, r0: RECT) -> usize {
    if count <= 1 { return 1; }
    let est = (if is_list { cr.bottom / cy } else { cr.right / cx }).max(1) as usize;
    let tol = (if is_list { cx } else { cy } / 2).max(1);
    let same_line = |k: usize| {
        item_bounds(h, base + k).is_some_and(|r| {
            if is_list { (r.left - r0.left).abs() < tol } else { (r.top - r0.top).abs() < tol }
        })
    };
    let mut lo = 0usize;
    let mut hi = count.min(est.saturating_add(4));
    while hi < count && same_line(hi) {
        lo = hi;
        hi = (hi * 2).min(count);
    }
    while lo + 1 < hi {
        let mid = lo + (hi - lo) / 2;
        if same_line(mid) { lo = mid; } else { hi = mid; }
    }
    (lo + 1).max(1)
}

/// Searches the O(1) surrounding grid cells of `pt` inside contiguous range `base..base + count`.
unsafe fn grid_item_in_range(h: HWND, base: usize, count: usize, cx: i32, cy: i32, cr: RECT, is_list: bool, pt: POINT) -> Option<usize> {
    if count == 0 || cx <= 0 || cy <= 0 { return None; }
    let r0 = item_bounds(h, base)?;
    let span = grid_span_in(h, base, count, cx, cy, cr, is_list, r0);
    let col = (pt.x - r0.left).div_euclid(cx);
    let row = (pt.y - r0.top).div_euclid(cy);
    let mut fallback = None;
    let (c_lo, c_hi, r_lo, r_hi) = if is_list {
        ((col - 1).max(0), col + 1, (row - 1).max(0), (row + 1).min(span as i32 - 1))
    } else {
        ((col - 1).max(0), (col + 1).min(span as i32 - 1), (row - 2).max(0), row + 1)
    };
    for rr in r_lo..=r_hi {
        for cc in c_lo..=c_hi {
            let off = if is_list { (cc as usize) * span + (rr as usize) } else { (rr as usize) * span + (cc as usize) };
            if off >= count { continue; }
            let idx = base + off;
            let Some(r) = item_bounds(h, idx) else { continue };
            if !pt_in_rect(grid_item_rect(h, r), pt) { continue; }
            if SendMessageW(h, LVM_GETITEMSTATE, idx, LVIS_SELECTED as isize) != 0 { return Some(idx); }
            if fallback.is_none() { fallback = Some(idx); }
        }
    }
    fallback
}

/// Returns the grid item whose visible painted rectangle contains `pt`, checking `LVM_HITTEST` first
/// and then the O(1) surrounding cells in client coordinates so padding inside `LVIR_BOUNDS` (between
/// thumbnail/label or along selection edges) still resolves to that item even after scrolling.
/// Selected items take priority when expanded.
pub(crate) unsafe fn grid_item_at(h: HWND, cr: RECT, pt: POINT) -> Option<usize> {
    if !pt_in_rect(cr, pt) { return None; }
    if let Ok(i) = usize::try_from(native_hit(h, pt))
        && let Some(r) = item_bounds(h, i) && pt_in_rect(grid_item_rect(h, r), pt) {
            return Some(i);
        }
    let Ok(n) = usize::try_from(SendMessageW(h, LVM_GETITEMCOUNT, 0, 0)) else { return None };
    if n == 0 { return None; }
    let view = SendMessageW(h, LVM_GETVIEW, 0, 0) as u32;
    let small_sp = (view == LV_VIEW_SMALLICON || view == LV_VIEW_LIST) && !showing_drives();
    let sp = SendMessageW(h, LVM_GETITEMSPACING, small_sp as usize, 0) as u32;
    let (cx, cy) = ((sp & 0xFFFF) as i32, ((sp >> 16) & 0xFFFF) as i32);
    grid_item_in_range(h, 0, n, cx, cy, cr, view == LV_VIEW_LIST, pt)
}

/// Returns the grouped-icon item whose visible `LVIR_BOUNDS` contains `pt`, resolving padding hits
/// inside the matching expanded group without misidentifying group headings or empty space.
pub(crate) unsafe fn grouped_icon_item_at(h: HWND, cr: RECT, pt: POINT) -> Option<usize> {
    if !pt_in_rect(cr, pt) || heading_at(h, pt.x, pt.y).is_some() { return None; }
    if let Ok(i) = usize::try_from(native_hit(h, pt))
        && let Some(r) = item_bounds(h, i) && pt_in_rect(grid_item_rect(h, r), pt) {
            return Some(i);
        }
    let Ok(n) = usize::try_from(SendMessageW(h, LVM_GETITEMCOUNT, 0, 0)) else { return None };
    if n == 0 { return None; }
    let small = is_small_native(h);
    let sp = SendMessageW(h, LVM_GETITEMSPACING, small as usize, 0) as u32;
    let (cx, cy) = ((sp & 0xFFFF) as i32, ((sp >> 16) & 0xFFFF) as i32);
    let groups = ST.with(|c| c.try_borrow().map_or(8, |s| s.groups.len().max(8)));
    for b in 0..groups {
        let mut g: LVGROUP = std::mem::zeroed();
        g.cbSize = size_of::<LVGROUP>() as u32;
        g.mask = LVGF_STATE | LVGF_ITEMS;
        g.stateMask = LVGS_COLLAPSED;
        g.iGroupId = b as i32 + 1;
        if SendMessageW(h, LVM_GETGROUPINFO, b + 1, &mut g as *mut _ as isize) < 0 { continue; }
        if g.state & LVGS_COLLAPSED != 0 || g.cItems == 0 || g.iFirstItem < 0 { continue; }
        let mut gr: RECT = std::mem::zeroed();
        gr.top = 0; // LVGGR_GROUP
        if SendMessageW(h, LVM_GETGROUPRECT, b + 1, &mut gr as *mut _ as isize) == 0 { continue; }
        if !pt_in_rect(gr, pt) { continue; }
        let first = g.iFirstItem as usize;
        let count = (g.cItems as usize).min(n.saturating_sub(first));
        if let Some(hit) = grid_item_in_range(h, first, count, cx, cy, cr, false, pt) {
            return Some(hit);
        }
    }
    None
}

/// Resolves an item hit at client point `pt` for either a plain icon/thumbnail grid or a grouped icon list.
pub(crate) unsafe fn icon_grid_item_at(h: HWND, cr: RECT, pt: POINT) -> Option<usize> {
    if grid_view(h) {
        grid_item_at(h, cr, pt)
    } else if is_grouped_icons(h) {
        grouped_icon_item_at(h, cr, pt)
    } else {
        None
    }
}

/// Handles a right press inside an item's visible `LVIR_BOUNDS` padding where `SysListView32`'s
/// native `LVM_HITTEST` misses: preserves any existing selection that includes the item (or selects
/// it otherwise) instead of letting ComCtl32 clear the selection and open the background menu.
pub(crate) unsafe fn on_rbutton_down(h: HWND, lp: LPARAM) -> bool {
    GRID_RCLICK.set(None);
    if !grid_view(h) && !is_grouped_icons(h) { return false; }
    let pt = POINT { x: lp as i16 as i32, y: ((lp >> 16) & 0xFFFF) as i16 as i32 };
    if native_hit(h, pt) >= 0 { return false; }
    let mut cr: RECT = std::mem::zeroed();
    GetClientRect(h, &mut cr);
    let Some(hit) = icon_grid_item_at(h, cr, pt) else { return false };
    SetFocus(h);
    if SendMessageW(h, LVM_GETITEMSTATE, hit, LVIS_SELECTED as isize) == 0 {
        let ctrl = GetKeyState(VK_CONTROL as i32) < 0;
        let mut it: LVITEMW = std::mem::zeroed();
        if !ctrl {
            it.stateMask = LVIS_SELECTED | LVIS_FOCUSED;
            SendMessageW(h, LVM_SETITEMSTATE, usize::MAX, &it as *const _ as isize);
        }
        it.stateMask = LVIS_SELECTED | LVIS_FOCUSED;
        it.state = LVIS_SELECTED | LVIS_FOCUSED;
        SendMessageW(h, LVM_SETITEMSTATE, hit, &it as *const _ as isize);
        SendMessageW(h, LVM_SETSELECTIONMARK, 0, hit as isize);
    }
    GRID_RCLICK.set(Some((h, hit)));
    true
}

/// Completes a right click started in `on_rbutton_down` by notifying the parent with `NM_RCLICK`
/// at the real release coordinates so the item context menu opens directly under the cursor.
pub(crate) unsafe fn on_rbutton_up(h: HWND, lp: LPARAM) -> bool {
    let Some((owner, hit)) = GRID_RCLICK.take() else { return false };
    if owner != h { return false; }
    let pt = POINT { x: lp as i16 as i32, y: ((lp >> 16) & 0xFFFF) as i16 as i32 };
    let id_from = GetDlgCtrlID(h) as u32 as usize;
    let mut nm: NMITEMACTIVATE = std::mem::zeroed();
    nm.hdr = NMHDR { hwndFrom: h, idFrom: id_from, code: NM_RCLICK };
    nm.iItem = hit as i32;
    nm.ptAction = pt;
    SendMessageW(GetParent(h), WM_NOTIFY, id_from, &mut nm as *mut _ as isize);
    true
}

/// Handles left clicks / double clicks in `LVIR_BOUNDS` padding where `LVM_HITTEST` misses so
/// clicking inside a thumbnail's visible selection box selects or activates it instead of clearing it.
pub(crate) unsafe fn on_lbutton_padding(h: HWND, m: u32, lp: LPARAM) -> bool {
    if !grid_view(h) && !is_grouped_icons(h) { return false; }
    if m == WM_LBUTTONDOWN && GetKeyState(VK_SHIFT as i32) < 0 { return false; }
    let pt = POINT { x: lp as i16 as i32, y: ((lp >> 16) & 0xFFFF) as i16 as i32 };
    if native_hit(h, pt) >= 0 { return false; }
    let mut cr: RECT = std::mem::zeroed();
    GetClientRect(h, &mut cr);
    let Some(hit) = icon_grid_item_at(h, cr, pt) else { return false };
    SetFocus(h);
    if m == WM_LBUTTONDBLCLK {
        // Cancel any pending slow-click inline-rename timer started by a preceding native click on the label.
        SendMessageW(h, WM_CANCELMODE, 0, 0);
        let key_flags = activation_key_flags();
        if SendMessageW(h, LVM_GETITEMSTATE, hit, LVIS_SELECTED as isize) == 0 && key_flags & (LVKF_CONTROL | LVKF_SHIFT) == 0 {
            let mut it: LVITEMW = std::mem::zeroed();
            it.stateMask = LVIS_SELECTED | LVIS_FOCUSED;
            SendMessageW(h, LVM_SETITEMSTATE, usize::MAX, &it as *const _ as isize);
            it.state = LVIS_SELECTED | LVIS_FOCUSED;
            SendMessageW(h, LVM_SETITEMSTATE, hit, &it as *const _ as isize);
            SendMessageW(h, LVM_SETSELECTIONMARK, 0, hit as isize);
        }
        let id_from = GetDlgCtrlID(h) as u32 as usize;
        let mut nm: NMITEMACTIVATE = std::mem::zeroed();
        nm.hdr = NMHDR { hwndFrom: h, idFrom: id_from, code: LVN_ITEMACTIVATE };
        nm.iItem = hit as i32;
        nm.uKeyFlags = key_flags;
        nm.ptAction = pt;
        SendMessageW(GetParent(h), WM_NOTIFY, id_from, &mut nm as *mut _ as isize);
        return true;
    }
    let ctrl = GetKeyState(VK_CONTROL as i32) < 0;
    let mut it: LVITEMW = std::mem::zeroed();
    if ctrl {
        let was = SendMessageW(h, LVM_GETITEMSTATE, hit, LVIS_SELECTED as isize) != 0;
        it.stateMask = LVIS_SELECTED | LVIS_FOCUSED;
        it.state = if was { LVIS_FOCUSED } else { LVIS_SELECTED | LVIS_FOCUSED };
        SendMessageW(h, LVM_SETITEMSTATE, hit, &it as *const _ as isize);
    } else {
        it.stateMask = LVIS_SELECTED | LVIS_FOCUSED;
        SendMessageW(h, LVM_SETITEMSTATE, usize::MAX, &it as *const _ as isize);
        it.state = LVIS_SELECTED | LVIS_FOCUSED;
        SendMessageW(h, LVM_SETITEMSTATE, hit, &it as *const _ as isize);
    }
    SendMessageW(h, LVM_SETSELECTIONMARK, 0, hit as isize);
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicI32, AtomicUsize, Ordering};

    #[test]
    fn right_click_anywhere_inside_thumbnail_bounds_preserves_selection_and_hits_item() {
        static RCLICK_COUNT: AtomicUsize = AtomicUsize::new(0);
        static RCLICK_ITEM: AtomicI32 = AtomicI32::new(-2);

        unsafe extern "system" fn host_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
            if m == WM_NOTIFY {
                let nm = &*(lp as *const NMHDR);
                if nm.code == NM_RCLICK {
                    let act = &*(lp as *const NMITEMACTIVATE);
                    RCLICK_COUNT.fetch_add(1, Ordering::Relaxed);
                    RCLICK_ITEM.store(act.iItem, Ordering::Relaxed);
                    return 1;
                }
            }
            DefWindowProcW(h, m, wp, lp)
        }

        let _spacing = compact::TESTING.lock().unwrap_or_else(|e| e.into_inner());
        unsafe {
            set_dpi(96);
            InitCommonControlsEx(&INITCOMMONCONTROLSEX { dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32, dwICC: ICC_LISTVIEW_CLASSES });
            let inst = GetModuleHandleW(ptr::null());
            let cls = w("RustExplorerGridHitTest");
            let mut wc: WNDCLASSW = std::mem::zeroed();
            wc.lpfnWndProc = Some(host_proc);
            wc.hInstance = inst;
            wc.lpszClassName = cls.as_ptr();
            RegisterClassW(&wc);

            let host = CreateWindowExW(0, cls.as_ptr(), ptr::null(), WS_POPUP, 0, 0, 640, 480, ptr::null_mut(), ptr::null_mut(), inst, ptr::null());
            let list = CreateWindowExW(0, w("SysListView32").as_ptr(), ptr::null(), WS_CHILD | WS_VISIBLE | LVS_ICON | LVS_SHOWSELALWAYS | LVS_SHAREIMAGELISTS, 0, 0, 600, 440, host, 101 as _, inst, ptr::null());
            let il = ImageList_Create(96, 96, ILC_COLOR32, 4, 4);
            SendMessageW(list, LVM_SETIMAGELIST, LVSIL_NORMAL as usize, il as isize);
            SendMessageW(list, LVM_SETICONSPACING, 0, ((160isize) << 16) | 150isize);
            SetWindowSubclass(list, Some(list_sub), 1, 0);

            for (i, label) in ["Magius3_Capture_Long_Filename_01.png", "Magius3_Capture_Long_Filename_02.png", "c.png"].iter().enumerate() {
                let mut txt = w(label);
                let mut it: LVITEMW = std::mem::zeroed();
                it.mask = LVIF_TEXT;
                it.iItem = i as i32;
                it.pszText = txt.as_mut_ptr();
                SendMessageW(list, LVM_INSERTITEMW, 0, &it as *const _ as isize);
            }
            ST.with_borrow_mut(|s| {
                s.main_list = list;
                s.list = list;
                s.thumbs = true;
                s.grouped_icons = false;
                s.dir = PathBuf::from(r"C:\test");
            });

            // Select items 0 and 1.
            let mut sel: LVITEMW = std::mem::zeroed();
            sel.stateMask = LVIS_SELECTED | LVIS_FOCUSED;
            sel.state = LVIS_SELECTED | LVIS_FOCUSED;
            SendMessageW(list, LVM_SETITEMSTATE, 0, &sel as *const _ as isize);
            SendMessageW(list, LVM_SETITEMSTATE, 1, &sel as *const _ as isize);

            let mut cr: RECT = std::mem::zeroed();
            GetClientRect(list, &mut cr);
            let mut bounds = RECT { left: LVIR_BOUNDS as i32, ..std::mem::zeroed() };
            let mut icon = RECT { left: LVIR_ICON as i32, ..std::mem::zeroed() };
            assert_ne!(SendMessageW(list, LVM_GETITEMRECT, 1, &mut bounds as *mut _ as isize), 0);
            assert_ne!(SendMessageW(list, LVM_GETITEMRECT, 1, &mut icon as *mut _ as isize), 0);

            // 1. Edge pixel inside the visible card (`grid_item_rect`) hits item 1, while the horizontal marquee
            // gutter outside the card (`bounds.left + 1`) passes through as HTTRANSPARENT so drag-selection starts easily.
            let card = grid_item_rect(list, bounds);
            assert!(card.left > bounds.left, "thumbnail card must leave a horizontal marquee gutter");
            let gutter = POINT { x: bounds.left + 1, y: (icon.top + icon.bottom) / 2 };
            assert_eq!(grid_item_at(list, cr, gutter), None);
            let mut gscr = gutter;
            ClientToScreen(list, &mut gscr);
            let gnc = SendMessageW(list, WM_NCHITTEST, 0, ((gscr.y as u16 as isize) << 16) | (gscr.x as u16 as isize));
            assert_eq!(gnc, HTTRANSPARENT as isize, "gap between adjacent thumbnail cards must pass through for marquee drag");

            let edge = POINT { x: card.left + 1, y: (icon.top + icon.bottom) / 2 };
            assert_eq!(grid_item_at(list, cr, edge), Some(1));
            let mut scr = edge;
            ClientToScreen(list, &mut scr);
            let nc = SendMessageW(list, WM_NCHITTEST, 0, ((scr.y as u16 as isize) << 16) | (scr.x as u16 as isize));
            assert_eq!(nc, HTCLIENT as isize, "edge of visible card must not fall through to parent bg_menu");

            // 2. Find an interior padding pixel inside the visible card where native LVM_HITTEST returns -1
            // (e.g. beside the icon or between icon and label).
            let mut pad_pt = None;
            for y in card.top..card.bottom {
                for x in card.left..card.right {
                    let p = POINT { x, y };
                    if native_hit(list, p) < 0 {
                        pad_pt = Some(p);
                        break;
                    }
                }
                if pad_pt.is_some() { break; }
            }
            let pad = pad_pt.expect("expected padding inside LVIR_BOUNDS where native LVM_HITTEST misses");
            assert_eq!(grid_item_at(list, cr, pad), Some(1));

            // Right-clicking that padding must keep BOTH items 0 and 1 selected and fire NM_RCLICK for item 1.
            RCLICK_COUNT.store(0, Ordering::Relaxed);
            RCLICK_ITEM.store(-2, Ordering::Relaxed);
            let lp = ((pad.y as u16 as isize) << 16) | (pad.x as u16 as isize);
            SendMessageW(list, WM_RBUTTONDOWN, 2, lp);
            SendMessageW(list, WM_RBUTTONUP, 0, lp);
            assert_eq!(RCLICK_COUNT.load(Ordering::Relaxed), 1);
            assert_eq!(RCLICK_ITEM.load(Ordering::Relaxed), 1);
            let still_sel: Vec<usize> = (0..3).filter(|&i| SendMessageW(list, LVM_GETITEMSTATE, i, LVIS_SELECTED as isize) != 0).collect();
            assert_eq!(still_sel, vec![0, 1], "multi-selection must remain intact on right-click");

            // 3. Genuine empty background below all cards still returns None / HTTRANSPARENT.
            let empty = POINT { x: cr.right - 10, y: cr.bottom - 10 };
            assert_eq!(grid_item_at(list, cr, empty), None);
            let mut escr = empty;
            ClientToScreen(list, &mut escr);
            let enc = SendMessageW(list, WM_NCHITTEST, 0, ((escr.y as u16 as isize) << 16) | (escr.x as u16 as isize));
            assert_eq!(enc, HTTRANSPARENT as isize);

            ST.with_borrow_mut(|s| { s.main_list = ptr::null_mut(); s.list = ptr::null_mut(); s.thumbs = false; });
            DestroyWindow(host);
            ImageList_Destroy(il);
            init_scale();
        }
    }

    #[test]
    fn scrolled_virtual_icon_grid_double_click_in_padding_activates_item() {
        static ACT_COUNT: AtomicUsize = AtomicUsize::new(0);
        static ACT_ITEM: AtomicI32 = AtomicI32::new(-2);

        unsafe extern "system" fn host_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
            if m == WM_NOTIFY {
                let nm = &*(lp as *const NMHDR);
                if nm.code == LVN_GETDISPINFOW {
                    let it = &mut (*(lp as *mut NMLVDISPINFOW)).item;
                    if it.mask & LVIF_TEXT != 0 && it.cchTextMax > 0 {
                        let s = w("installer\nand tools");
                        let n = s.len().min(it.cchTextMax as usize);
                        ptr::copy_nonoverlapping(s.as_ptr(), it.pszText, n);
                        *it.pszText.add(n - 1) = 0;
                    }
                    if it.mask & LVIF_IMAGE != 0 { it.iImage = 0; }
                    return 0;
                }
                if nm.code == LVN_ITEMACTIVATE {
                    let act = &*(lp as *const NMITEMACTIVATE);
                    ACT_COUNT.fetch_add(1, Ordering::Relaxed);
                    ACT_ITEM.store(act.iItem, Ordering::Relaxed);
                    return 0;
                }
            }
            DefWindowProcW(h, m, wp, lp)
        }

        let _spacing = compact::TESTING.lock().unwrap_or_else(|e| e.into_inner());
        unsafe {
            set_dpi(96);
            InitCommonControlsEx(&INITCOMMONCONTROLSEX { dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32, dwICC: ICC_LISTVIEW_CLASSES });
            let inst = GetModuleHandleW(ptr::null());
            let cls = w("RustExplorerScrolledGridDblClkTest");
            let mut wc: WNDCLASSW = std::mem::zeroed();
            wc.lpfnWndProc = Some(host_proc);
            wc.hInstance = inst;
            wc.lpszClassName = cls.as_ptr();
            RegisterClassW(&wc);

            let host = CreateWindowExW(0, cls.as_ptr(), ptr::null(), WS_POPUP, 0, 0, 900, 600, ptr::null_mut(), ptr::null_mut(), inst, ptr::null());
            let list = CreateWindowExW(0, w("SysListView32").as_ptr(), ptr::null(),
                WS_CHILD | WS_VISIBLE | LVS_REPORT | LVS_OWNERDATA | LVS_EDITLABELS | LVS_SHOWSELALWAYS | LVS_SHAREIMAGELISTS,
                0, 0, 860, 560, host, 102 as _, inst, ptr::null());
            SendMessageW(list, LVM_SETEXTENDEDLISTVIEWSTYLE, 0, (LVS_EX_FULLROWSELECT | LVS_EX_DOUBLEBUFFER) as isize);
            SetWindowTheme(list, w("Explorer").as_ptr(), ptr::null());
            let il = ImageList_Create(144, 144, ILC_COLOR32, 4, 4);
            let bmp = crate::desk_icons::pixels_to_hbitmap(&[0xFFFF_AA00; 144 * 144], 144);
            ImageList_Add(il, bmp as _, ptr::null_mut());
            DeleteObject(bmp as _);
            SendMessageW(list, LVM_SETIMAGELIST, LVSIL_NORMAL as usize, il as isize);
            SendMessageW(list, LVM_SETVIEW, LV_VIEW_ICON as usize, 0);
            SendMessageW(list, LVM_SETICONSPACING, 0, ((230isize) << 16) | 200isize);
            SetWindowPos(list, ptr::null_mut(), 0, 0, 860, 560, SWP_NOMOVE | SWP_NOZORDER);
            SetWindowSubclass(list, Some(list_sub), 1, 0);
            SendMessageW(list, LVM_SETITEMCOUNT, 80, 0);
            ST.with_borrow_mut(|s| {
                s.main_list = list;
                s.list = list;
                s.thumbs = true;
                s.grouped_icons = false;
                s.dir = PathBuf::from(r"D:\");
            });

            // Scroll far down so item 0's client rect is deeply negative.
            SendMessageW(list, LVM_ENSUREVISIBLE, 55, 0);
            let r0 = item_bounds(list, 0).expect("item 0 bounds");
            assert!(r0.top < -500, "list must be scrolled down, got r0.top={}", r0.top);

            let mut cr: RECT = std::mem::zeroed();
            GetClientRect(list, &mut cr);
            let target = (0..80).find(|&i| {
                item_bounds(list, i).is_some_and(|r| r.top > 40 && r.bottom < cr.bottom - 40)
            }).expect("visible scrolled item");
            let rb = item_bounds(list, target).unwrap();
            let mut ri = RECT { left: LVIR_ICON as i32, ..std::mem::zeroed() };
            let mut rl = RECT { left: LVIR_LABEL as i32, ..std::mem::zeroed() };
            assert_ne!(SendMessageW(list, LVM_GETITEMRECT, target, &mut ri as *mut _ as isize), 0);
            assert_ne!(SendMessageW(list, LVM_GETITEMRECT, target, &mut rl as *mut _ as isize), 0);

            let card = grid_item_rect(list, rb);
            let mut pad_pt = None;
            for y in card.top..card.bottom {
                for x in card.left..card.right {
                    let p = POINT { x, y };
                    if native_hit(list, p) < 0 {
                        pad_pt = Some(p);
                        break;
                    }
                }
                if pad_pt.is_some() { break; }
            }
            let pad = pad_pt.expect("expected LVIR_BOUNDS padding where native LVM_HITTEST misses");
            assert_eq!(grid_item_at(list, cr, pad), Some(target), "scrolled grid_item_at must hit target");

            let mut scr = pad;
            ClientToScreen(list, &mut scr);
            let nc = SendMessageW(list, WM_NCHITTEST, 0, ((scr.y as u16 as isize) << 16) | (scr.x as u16 as isize));
            assert_eq!(nc, HTCLIENT as isize, "scrolled padding inside LVIR_BOUNDS must return HTCLIENT");

            let icon_c = POINT { x: (ri.left + ri.right) / 2, y: (ri.top + ri.bottom) / 2 };
            let label_c = POINT { x: (rl.left + rl.right) / 2, y: (rl.top + rl.bottom) / 2 };
            for (kind, p1, p2) in [
                ("pad->pad", pad, pad),
                ("icon->pad", icon_c, pad),
                ("pad->icon", pad, icon_c),
                ("label->pad", label_c, pad),
                ("pad->label", pad, label_c),
            ] {
                ACT_COUNT.store(0, Ordering::Relaxed);
                ACT_ITEM.store(-2, Ordering::Relaxed);
                let lp1 = ((p1.y as u16 as isize) << 16) | (p1.x as u16 as isize);
                let lp2 = ((p2.y as u16 as isize) << 16) | (p2.x as u16 as isize);
                PostMessageW(list, WM_LBUTTONUP, 0, lp1);
                SendMessageW(list, WM_LBUTTONDOWN, 1, lp1);
                SendMessageW(list, WM_LBUTTONUP, 0, lp1);
                PostMessageW(list, WM_LBUTTONUP, 0, lp2);
                SendMessageW(list, WM_LBUTTONDBLCLK, 1, lp2);
                SendMessageW(list, WM_LBUTTONUP, 0, lp2);
                assert_eq!(ACT_COUNT.load(Ordering::Relaxed), 1, "scrolled double-click [{kind}] must activate once");
                assert_eq!(ACT_ITEM.load(Ordering::Relaxed), target as i32, "scrolled double-click [{kind}] must activate target");
            }

            ST.with_borrow_mut(|s| { s.main_list = ptr::null_mut(); s.list = ptr::null_mut(); s.thumbs = false; });
            DestroyWindow(host);
            ImageList_Destroy(il);
            init_scale();
        }
    }

    #[test]
    fn grouped_icon_padding_double_click_activates_item_instead_of_going_up() {
        static ACT_ITEM: AtomicI32 = AtomicI32::new(-2);
        static NAV_UPS: AtomicUsize = AtomicUsize::new(0);

        unsafe extern "system" fn host_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
            if m == crate::WM_NAV && wp == 4 {
                NAV_UPS.fetch_add(1, Ordering::Relaxed);
                return 0;
            }
            if m == WM_NOTIFY {
                let nm = &*(lp as *const NMHDR);
                if nm.code == LVN_ITEMACTIVATE {
                    let act = &*(lp as *const NMITEMACTIVATE);
                    ACT_ITEM.store(act.iItem, Ordering::Relaxed);
                    return 0;
                }
            }
            DefWindowProcW(h, m, wp, lp)
        }

        let _spacing = compact::TESTING.lock().unwrap_or_else(|e| e.into_inner());
        unsafe {
            set_dpi(96);
            InitCommonControlsEx(&INITCOMMONCONTROLSEX { dwSize: size_of::<INITCOMMONCONTROLSEX>() as u32, dwICC: ICC_LISTVIEW_CLASSES });
            let inst = GetModuleHandleW(ptr::null());
            let cls = w("RustExplorerGroupedPaddingDblClkTest");
            let mut wc: WNDCLASSW = std::mem::zeroed();
            wc.lpfnWndProc = Some(host_proc);
            wc.hInstance = inst;
            wc.lpszClassName = cls.as_ptr();
            RegisterClassW(&wc);

            let host = CreateWindowExW(0, cls.as_ptr(), ptr::null(), WS_POPUP, 0, 0, 900, 600, ptr::null_mut(), ptr::null_mut(), inst, ptr::null());
            let list = CreateWindowExW(0, w("SysListView32").as_ptr(), ptr::null(), WS_CHILD | WS_VISIBLE | LVS_ICON | LVS_SHOWSELALWAYS | LVS_SHAREIMAGELISTS, 0, 0, 860, 560, host, 103 as _, inst, ptr::null());
            SetWindowTheme(list, w("Explorer").as_ptr(), ptr::null());
            let pad_h = sc(GROUP_HEAD_PAD);
            let il = ImageList_Create(96, 96 + pad_h, ILC_COLOR32, 4, 4);
            let bmp = crate::desk_icons::pixels_to_hbitmap(&[0xFFFF_AA00; 96 * 96], 96);
            let padded = crate::sh::pad_group(bmp as _);
            DeleteObject(bmp as _);
            ImageList_Add(il, padded as _, ptr::null_mut());
            DeleteObject(padded as _);
            SendMessageW(list, LVM_SETIMAGELIST, LVSIL_NORMAL as usize, il as isize);
            SendMessageW(list, LVM_SETICONSPACING, 0, (((180 + pad_h) as isize) << 16) | 160isize);
            SetWindowSubclass(list, Some(list_sub), 1, 0);

            let mut title = w("Folders");
            let mut g: LVGROUP = std::mem::zeroed();
            g.cbSize = size_of::<LVGROUP>() as u32;
            g.mask = LVGF_HEADER | LVGF_GROUPID | LVGF_STATE;
            g.pszHeader = title.as_mut_ptr();
            g.cchHeader = 7;
            g.iGroupId = 1;
            g.stateMask = LVGS_COLLAPSIBLE;
            g.state = LVGS_COLLAPSIBLE;
            SendMessageW(list, LVM_INSERTGROUP, usize::MAX, &g as *const _ as isize);
            for i in 0..3 {
                let mut label = w("installer\nand tools");
                let mut it: LVITEMW = std::mem::zeroed();
                it.mask = LVIF_TEXT | LVIF_GROUPID | LVIF_IMAGE;
                it.iItem = i;
                it.pszText = label.as_mut_ptr();
                it.iGroupId = 1;
                it.iImage = 0;
                SendMessageW(list, LVM_INSERTITEMW, 0, &it as *const _ as isize);
            }
            SendMessageW(list, LVM_ENABLEGROUPVIEW, 1, 0);
            fit_group_metrics(list);
            ST.with_borrow_mut(|s| {
                s.glist = list;
                s.list = list;
                s.thumbs = true;
                s.grouped_icons = true;
                s.groups = vec!["Folders".into()];
                s.dir = PathBuf::from(r"D:\");
            });

            let mut cr: RECT = std::mem::zeroed();
            GetClientRect(list, &mut cr);
            let rb = item_bounds(list, 1).expect("grouped item 1 bounds");
            let card = grid_item_rect(list, rb);
            let mut pad_pt = None;
            for y in card.top..card.bottom {
                for x in card.left..card.right {
                    let p = POINT { x, y };
                    if native_hit(list, p) < 0 && heading_at(list, p.x, p.y).is_none() {
                        pad_pt = Some(p);
                        break;
                    }
                }
                if pad_pt.is_some() { break; }
            }
            let pad = pad_pt.expect("expected padding below heading inside grouped item LVIR_BOUNDS");
            assert_eq!(grouped_icon_item_at(list, cr, pad), Some(1));

            ACT_ITEM.store(-2, Ordering::Relaxed);
            NAV_UPS.store(0, Ordering::Relaxed);
            let lp = ((pad.y as u16 as isize) << 16) | (pad.x as u16 as isize);
            SendMessageW(list, WM_LBUTTONDOWN, 1, lp);
            SendMessageW(list, WM_LBUTTONUP, 0, lp);
            SendMessageW(list, WM_LBUTTONDBLCLK, 1, lp);
            SendMessageW(list, WM_LBUTTONUP, 0, lp);
            let mut msg: MSG = std::mem::zeroed();
            while PeekMessageW(&mut msg, host, crate::WM_NAV, crate::WM_NAV, PM_REMOVE) != 0 {
                DispatchMessageW(&msg);
            }
            assert_eq!(ACT_ITEM.load(Ordering::Relaxed), 1, "grouped icon padding double-click must activate item 1");
            assert_eq!(NAV_UPS.load(Ordering::Relaxed), 0, "grouped icon padding double-click must not navigate up");

            ST.with_borrow_mut(|s| { s.glist = ptr::null_mut(); s.list = ptr::null_mut(); s.thumbs = false; s.grouped_icons = false; s.groups.clear(); });
            DestroyWindow(host);
            ImageList_Destroy(il);
            init_scale();
        }
    }
}
