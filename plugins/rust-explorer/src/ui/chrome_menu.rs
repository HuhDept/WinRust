#![allow(unsafe_op_in_unsafe_fn)]
//! Right-click context menus for tabs and the address bar pill / breadcrumbs.
use super::*;
use crate::{menu, wm::WM_UI};
use winrust_common::tr;

/// Handles `WM_RBUTTONUP` on the chrome bar: tab context menu, address-bar/breadcrumb menu,
/// or the folder background menu on empty toolbar space.
pub(super) unsafe fn handle_rclick(h: HWND, l: &Layout, x: i32, y: i32) {
    let k = hit(l, x, y);
    let root = GetParent(h);
    if (TAB..CRUMB).contains(&k) {
        let idx = if k >= CLOSE { (k - CLOSE) as usize } else { (k - TAB) as usize };
        let count = l.tabs.len();
        let mut at = POINT { x, y };
        windows_sys::Win32::Graphics::Gdi::MapWindowPoints(h, std::ptr::null_mut(), &mut at, 1); // a mirrored window
        let m = CreatePopupMenu();
        menu::item(m, 1, "\u{E8C8}", tr!("rust_explorer.duplicate_tab"), false);
        if count > 1 {
            menu::item(m, 2, "\u{E8A7}", tr!("rust_explorer.move_tab_to_new_window"), false);
            menu::sep(m);
            menu::item(m, 3, "\u{E711}", tr!("rust_explorer.close_tab_ctrl_w"), false);
            menu::item(m, 4, "\u{E894}", tr!("rust_explorer.close_other_tabs"), false);
            if idx + 1 < count {
                menu::item(m, 5, "\u{E72A}", tr!("rust_explorer.close_tabs_to_the_right"), false);
            }
        }
        if crate::has_closed_tabs() {
            menu::sep(m);
            menu::item(m, 6, "\u{E7A7}", tr!("rust_explorer.reopen_closed_tab_ctrl_shift_t"), false);
        }
        match menu::track_at(root, m, Some(at)) {
            1 => { PostMessageW(root, WM_UI, 31, idx as isize); }
            2 => { PostMessageW(root, WM_UI, 28, idx as isize); }
            3 => { PostMessageW(root, WM_UI, 2, idx as isize); }
            4 => { PostMessageW(root, WM_UI, 32, idx as isize); }
            5 => { PostMessageW(root, WM_UI, 33, idx as isize); }
            6 => { PostMessageW(root, WM_UI, 34, 0); }
            _ => {}
        }
        return;
    }
    if inside(&l.pill, x, y) && !searching() {
        let target = crumb_at(x, y).and_then(crumb_path).unwrap_or_else(crate::cur_dir);
        let mut at = POINT { x, y };
        windows_sys::Win32::Graphics::Gdi::MapWindowPoints(h, std::ptr::null_mut(), &mut at, 1); // a mirrored window
        let m = CreatePopupMenu();
        let addr = crate::address_text(&target);
        if !addr.is_empty() {
            menu::item(m, 1, "\u{E8C8}", tr!("rust_explorer.copy_address"), false);
        }
        menu::item(m, 2, "\u{E70F}", tr!("rust_explorer.edit_address"), false);
        if !target.as_os_str().is_empty() {
            menu::sep(m);
            menu::item(m, 3, "\u{E8A9}", tr!("rust_explorer.open_in_new_tab_2"), false);
        }
        match menu::track_at(root, m, Some(at)) {
            1 => { let _ = crate::sh::clip_text(root, &addr); }
            2 => { crate::edits::address_focus(); }
            3 => { crate::tab_open(target); }
            _ => {}
        }
        return;
    }
    if y >= sc(40) && k == NONE && !inside(&l.pill, x, y) {
        PostMessageW(root, WM_UI, 23, 0);
    }
}
