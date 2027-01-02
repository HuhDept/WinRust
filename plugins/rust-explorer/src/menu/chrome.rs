//! Custom chrome trim for rust-explorer's native popup menus.
//!
//! Windows draws its popup frame inside the `#32768` window. On current Windows 11 dark menus that leaves a light rim
//! of three pixels on every side; DWM border attributes are ignored there. Clip the rim with a rounded window region,
//! and reserve the clipped amount as invisible ownerdraw spacer rows at both ends so the visible menu keeps its full
//! original height, padding and row geometry. Only hooks in upstream `menu.rs` call into this module.

use super::*;

/// Pixels trimmed from every side of a popup when the window's own client rect cannot be queried. Two DIP covers
/// thicker frames at high DPI; never fewer than the three physical pixels measured on Windows 11 26H2 at 200%.
pub(super) fn frame_inset() -> i32 { sc(2).max(3) }

/// Recognises the invisible spacer rows created here. Original `Entry` has no custom padding flag: an empty, disabled,
/// glyph-less owner-draw row that is not a separator, submenu or Shell conversion is ours. No user-visible row matches.
pub(super) fn is_pad(e: &Entry) -> bool {
    e.off && !e.sep && !e.sub && !e.shell && e.glyph.is_empty() && e.msaa_len == 0 && e.bitmap.is_null() && e.label.as_slice() == [0]
}

/// Height of one top/bottom spacer row for `(dpi, square, fallback_inset)`.
/// In rounded styles the spacer must clear the corner arc (`ceil(diameter / 2)`) so `SetWindowRgn` never clips into
/// the first or last real item — any clipped item pixels turn white in Windows' menu selection-fade animation.
pub(super) fn pad_height_for(dpi: u32, square: bool, fallback_inset: i32) -> u32 {
    let radius = (corner_diameter(dpi, square) + 1) / 2;
    radius.max(fallback_inset).max(0) as u32
}

/// Height of one spacer row reported to the native menu layout through `WM_MEASUREITEM`.
pub(super) fn pad_height() -> u32 {
    pad_height_for(super::popup_dpi(), winrust_common::style::style().square(), frame_inset())
}

unsafe fn insert_pad(m: HMENU, pos: u32) {
    let mut e = Box::new(Entry {
        msaa_sig: 0xAA0D_F00D, msaa_len: 0, msaa_text: ptr::null(), label: vec![0u16; 1],
        glyph: "", checked: false, shell: false, default: false, bitmap: ptr::null_mut(), icon: None, width: None, checkmarks: [ptr::null_mut(); 2],
        accel: None, sep: false, sub: false, off: true,
    });
    e.msaa_text = e.label.as_ptr();
    let mut mi: MENUITEMINFOW = std::mem::zeroed();
    mi.cbSize = size_of::<MENUITEMINFOW>() as u32;
    mi.fMask = MIIM_FTYPE | MIIM_ID | MIIM_DATA | MIIM_STATE;
    mi.fType = MFT_OWNERDRAW;
    mi.fState = MFS_DISABLED;
    mi.wID = 0;
    mi.dwItemData = &*e as *const Entry as usize;
    InsertMenuItemW(m, pos, 1, &mi);
    ITEMS.with_borrow_mut(|v| v.push(e));
}

/// Wraps every popup (and each of its existing submenus) in a clipped-away spacer row at top and bottom. The system
/// draws its frame inside the window rect; enlarging the menu by the pixels the region cuts leaves the full original
/// height and rows visible. Idempotent: a menu is padded only once.
unsafe fn pad_menu(m: HMENU) {
    if m.is_null() { return; }
    let count = GetMenuItemCount(m);
    if count < 0 { return; }
    for pos in 0..count as u32 {
        let sub = GetSubMenu(m, pos as i32);
        if !sub.is_null() { pad_menu(sub); }
    }
    if count > 0 {
        let mut mi: MENUITEMINFOW = std::mem::zeroed();
        mi.cbSize = size_of::<MENUITEMINFOW>() as u32;
        mi.fMask = MIIM_DATA;
        if GetMenuItemInfoW(m, 0, 1, &mut mi) != 0 && ours(ODT_MENU, mi.dwItemData).is_some_and(is_pad) { return; }
    }
    insert_pad(m, 0);
    insert_pad(m, GetMenuItemCount(m).max(0) as u32);
}

/// Called before a menu is shown: reserves the pixels `trim` removes. Works for our own and themed Shell menus.
pub(super) unsafe fn prepare(m: HMENU) { pad_menu(m); }

/// Corner diameter for the popup trim: 0 in square styles (Terminal, Win98, Corners::Square), else 16 DIP.
pub(super) fn corner_diameter(dpi: u32, square: bool) -> i32 {
    winrust_common::style::menu_metrics_for(dpi, square).corner_diameter
}

/// Window-relative bounds to keep when trimming the native `#32768` non-client border.
/// Prefers the window's exact client rect so `SetWindowRgn` never clips inside owner-drawn items at any DPI (e.g.
/// 200% DPI where `sc(2) == 4` exceeds the 3 px physical border); falls back to `fallback_inset` when unavailable.
pub(super) fn trim_bounds(w: i32, h: i32, client: Option<RECT>, fallback_inset: i32) -> RECT {
    if let Some(c) = client
        && c.left > 0 && c.top > 0 && c.right > c.left && c.bottom > c.top && c.right < w && c.bottom < h
    {
        return c;
    }
    RECT { left: fallback_inset, top: fallback_inset, right: w - fallback_inset, bottom: h - fallback_inset }
}

unsafe fn client_in_window(hwnd: HWND) -> Option<RECT> {
    let mut wr = RECT::default();
    let mut cr = RECT::default();
    let mut origin = POINT { x: 0, y: 0 };
    if GetWindowRect(hwnd, &mut wr) == 0 || GetClientRect(hwnd, &mut cr) == 0 || ClientToScreen(hwnd, &mut origin) == 0 {
        return None;
    }
    let left = origin.x - wr.left;
    let top = origin.y - wr.top;
    Some(RECT { left, top, right: left + cr.right, bottom: top + cr.bottom })
}

/// Creates the popup clipping region for window-relative `bounds` and corner diameter `d`.
/// `CreateRoundRectRgn` excludes one extra pixel on the right and bottom compared to `CreateRectRgn`, so rounded
/// regions pass `right + 1` and `bottom + 1` to cover the full client width without exposing a 1 px white edge
/// during Windows' selection-fade animation.
unsafe fn build_trim_rgn(bounds: RECT, d: i32) -> HRGN {
    if d <= 0 {
        CreateRectRgn(bounds.left, bounds.top, bounds.right, bounds.bottom)
    } else {
        CreateRoundRectRgn(bounds.left, bounds.top, bounds.right + 1, bounds.bottom + 1, d, d)
    }
}

/// Called after a popup has its final window size: trims the native light frame and rounds its corners when styled rounded.
pub(super) unsafe fn trim(hwnd: HWND, w: i32, h: i32) {
    let bounds = trim_bounds(w, h, client_in_window(hwnd), frame_inset());
    let d = corner_diameter(super::popup_dpi(), winrust_common::style::style().square());
    let rgn = build_trim_rgn(bounds, d);
    if !rgn.is_null() { SetWindowRgn(hwnd, rgn, TRUE); } // the window owns the region on success, so it is not deleted
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn corner_diameter_follows_square_style_rule() {
        assert_eq!(corner_diameter(96, true), 0);
        assert_eq!(corner_diameter(144, true), 0);
        assert_eq!(corner_diameter(192, true), 0);
        assert_eq!(corner_diameter(96, false), 16);
        assert_eq!(corner_diameter(144, false), 24);
        assert_eq!(corner_diameter(192, false), 32);
    }

    #[test]
    fn trim_bounds_prefers_exact_client_rect_over_fallback_inset() {
        // 200% DPI on Win11 26H2: native frame is 3 px while fallback sc(2).max(3) is 4 px.
        let client = RECT { left: 3, top: 3, right: 427, bottom: 897 };
        let b = trim_bounds(430, 900, Some(client), 4);
        assert_eq!((b.left, b.top, b.right, b.bottom), (3, 3, 427, 897));

        // Missing or degenerate client rects fall back cleanly to the inset.
        for bad in [
            None,
            Some(RECT { left: 0, top: 0, right: 221, bottom: 457 }),
            Some(RECT { left: 3, top: 3, right: 3, bottom: 454 }),
            Some(RECT { left: 3, top: 3, right: 221, bottom: 454 }),
        ] {
            let b = trim_bounds(221, 457, bad, 3);
            assert_eq!((b.left, b.top, b.right, b.bottom), (3, 3, 218, 454));
        }
    }

    #[test]
    fn trim_region_covers_every_pixel_of_real_menu_rows_without_fade_clipping() {
        for dpi in [96u32, 120, 144, 192] {
            for square in [false, true] {
                let d = corner_diameter(dpi, square);
                let fallback = ((2.0 * dpi as f32 / 96.0).round() as i32).max(3);
                let pad = pad_height_for(dpi, square, fallback) as i32;
                let bounds = RECT { left: 3, top: 3, right: 218, bottom: 454 };
                unsafe {
                    let rgn = build_trim_rgn(bounds, d);
                    assert!(!rgn.is_null());
                    let mut box_rc = RECT::default();
                    GetRgnBox(rgn, &mut box_rc);
                    // Region bounding box must match the full client rect (no 1 px right/bottom off-by-one).
                    assert_eq!((box_rc.left, box_rc.top, box_rc.right, box_rc.bottom), (bounds.left, bounds.top, bounds.right, bounds.bottom), "dpi={dpi} square={square}");
                    // Every corner of the first, middle, and last real menu rows (inset by `pad`) must be inside the region.
                    let first_top = bounds.top + pad;
                    let last_bot = bounds.bottom - pad - 1;
                    let mid_y = (bounds.top + bounds.bottom) / 2;
                    for y in [first_top, first_top + 1, mid_y, last_bot - 1, last_bot] {
                        for x in [bounds.left, bounds.left + 1, bounds.right - 2, bounds.right - 1] {
                            assert_ne!(PtInRegion(rgn, x, y), 0, "clipped pixel ({x},{y}) at dpi={dpi} square={square} d={d} pad={pad}");
                        }
                    }
                    DeleteObject(rgn as _);
                }
            }
        }
    }

    #[test]
    fn clipped_pixel_padding_wraps_each_menu_and_submenu_once() {
        unsafe {
            crate::ui::set_dpi(192);
            let m = CreatePopupMenu();
            let sub = CreatePopupMenu();
            item(m, 7, "", "Paste", false);
            sep(m);
            item(m, 8, "", "Refresh", false);
            submenu(m, "", "More", sub);
            item(sub, 9, "", "Icons", false);
            sep(sub);
            item(sub, 10, "", "List", false);
            pad_menu(m);
            pad_menu(m); // tracking must not stack a second pair of spacers
            assert_eq!(GetMenuItemCount(m), 6);
            assert_eq!(GetMenuItemCount(sub), 5);
            for menu in [m, sub] {
                for pos in [0, GetMenuItemCount(menu) - 1] {
                    let mut mi: MENUITEMINFOW = std::mem::zeroed();
                    mi.cbSize = size_of::<MENUITEMINFOW>() as u32;
                    mi.fMask = MIIM_FTYPE | MIIM_STATE | MIIM_DATA;
                    assert_ne!(GetMenuItemInfoW(menu, pos as u32, 1, &mut mi), 0);
                    assert_eq!(mi.fType, MFT_OWNERDRAW);
                    assert_ne!(mi.fState & MFS_DISABLED, 0);
                    let e = ours(ODT_MENU, mi.dwItemData).unwrap();
                    assert!(is_pad(e) && e.off && !e.sep);
                    let mut measure: MEASUREITEMSTRUCT = std::mem::zeroed();
                    measure.CtlType = ODT_MENU;
                    measure.itemData = mi.dwItemData;
                    assert!(message(ptr::null_mut(), WM_MEASUREITEM, &mut measure as *mut _ as LPARAM));
                    assert_eq!(measure.itemHeight, pad_height());
                }
            }
            // real rows and commands keep their order and IDs behind the leading spacer
            assert_eq!(GetMenuItemID(m, 1), 7);
            assert_eq!(GetMenuItemID(m, 3), 8);
            assert_eq!(GetSubMenu(m, 4), sub);
            assert_eq!(GetMenuItemID(sub, 1), 9);
            assert_eq!(GetMenuItemID(sub, 3), 10);
            DestroyMenu(m);
            ITEMS.with_borrow_mut(Vec::clear);
        }
    }
}
