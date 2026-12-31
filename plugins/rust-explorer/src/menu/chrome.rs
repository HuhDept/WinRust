//! Custom chrome trim for rust-explorer's native popup menus.
//!
//! Windows draws its popup frame inside the `#32768` window. On current Windows 11 dark menus that leaves a light rim
//! of three pixels on every side; DWM border attributes are ignored there. Clip the rim with a rounded window region,
//! and reserve the clipped amount as invisible ownerdraw spacer rows at both ends so the visible menu keeps its full
//! original height, padding and row geometry. Only hooks in upstream `menu.rs` call into this module.

use super::*;

/// Pixels trimmed from every side of a popup. Two DIP covers thicker frames at high DPI; never fewer than the three
/// physical pixels measured on Windows 11 26H2 at 200%.
pub(super) fn frame_inset() -> i32 { sc(2).max(3) }

/// Recognises the invisible spacer rows created here. Original `Entry` has no custom padding flag: an empty, disabled,
/// glyph-less owner-draw row that is not a separator, submenu or Shell conversion is ours. No user-visible row matches.
pub(super) fn is_pad(e: &Entry) -> bool {
    e.off && !e.sep && !e.sub && !e.shell && e.glyph.is_empty() && e.msaa_len == 0 && e.bitmap.is_null() && e.label.as_slice() == [0]
}

/// Height of one spacer row reported to the native menu layout through `WM_MEASUREITEM`.
pub(super) fn pad_height() -> u32 { frame_inset() as u32 }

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

// The first popup can acquire a shadow before its first WM_DRAWITEM.
// Observe only this UI thread, only while its native menu loop is running.
pub(crate) fn with_popup_frame<T>(track: impl FnOnce() -> T) -> T {
    use windows_sys::Win32::System::Threading::GetCurrentThreadId;
    struct Guard(HHOOK);
    impl Drop for Guard {
        fn drop(&mut self) {
            if !self.0.is_null() { unsafe { UnhookWindowsHookEx(self.0); } }
        }
    }
    let _scope = super::shadow::Scope::enter();
    let _guard = Guard(unsafe {
        SetWindowsHookExW(WH_CALLWNDPROC, Some(before_popup), ptr::null_mut(), GetCurrentThreadId())
    });
    track()
}

unsafe extern "system" fn before_popup(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if code >= 0 && lp != 0 {
        let msg = &*(lp as *const CWPSTRUCT);
        super::shadow::on_message(msg);
        if msg.message == WM_CREATE || (msg.message == WM_SHOWWINDOW && msg.wParam != 0) {
            let mut class = [0u16; 8];
            if GetClassNameW(msg.hwnd, class.as_mut_ptr(), 8) == 6 && class[..6] == super::draw::MENU_CLASS {
                disable_frame(msg.hwnd);
            }
        }
    }
    CallNextHookEx(ptr::null_mut(), code, wp, lp)
}

unsafe fn disable_frame(hwnd: HWND) {
    // Disable the separate compositor frame on this popup only. On mixed
    // monitor layouts it can appear displaced from the owner-drawn rows.
    use windows_sys::Win32::Graphics::Dwm::{
        DwmSetWindowAttribute, DWMWA_NCRENDERING_POLICY, DWMWA_TRANSITIONS_FORCEDISABLED, DWMNCRP_DISABLED,
    };
    let policy = DWMNCRP_DISABLED;
    DwmSetWindowAttribute(hwnd, DWMWA_TRANSITIONS_FORCEDISABLED as u32, &TRUE as *const _ as _, 4);
    DwmSetWindowAttribute(hwnd, DWMWA_NCRENDERING_POLICY as u32, &policy as *const _ as _, 4);
}

/// Called after a popup has its final window size: trims the native light frame and rounds its corners when styled rounded.
pub(super) unsafe fn trim(hwnd: HWND, w: i32, h: i32) {
    disable_frame(hwnd); // fallback if early setup was unavailable
    let inset = frame_inset();
    let d = corner_diameter(super::popup_dpi(), winrust_common::style::style().square());
    let rgn = if d <= 0 {
        CreateRectRgn(inset, inset, w - inset, h - inset)
    } else {
        CreateRoundRectRgn(inset, inset, w - inset, h - inset, d, d)
    };
    // Already in WM_DRAWITEM. Avoid starting a second paint from inside it.
    if !rgn.is_null() && SetWindowRgn(hwnd, rgn, FALSE) == 0 { DeleteObject(rgn); }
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
