//! Search, navigation, and inline prompt edit-control message handlers for `wndproc`.

use crate::*;
use std::ptr::null;
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};

pub(super) fn should_close_nav_on_killfocus(source: HWND, current: HWND, focused: HWND, text_len: i32) -> bool {
    !source.is_null() && source == current && focused != source && text_len == 0
}

pub(super) unsafe fn on_app_search_change(hwnd: HWND, lp: LPARAM) -> LRESULT {
    unsafe {
        if fields::setting_app_search() {
            return 0;
        }
        let text = edit_text(lp);
        APP.with_borrow_mut(|a| filter_apps(a, &text));
        refresh_page(hwnd);
        0
    }
}

pub(super) unsafe fn on_nav_search_command(hwnd: HWND, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match (wp >> 16) as u32 {
            EN_CHANGE => {
                let text = edit_text(lp);
                if !text.is_empty() && APP.with_borrow(|a| a.nav_query.is_empty()) { topbar_opts::refresh_index(); }
                APP.with_borrow_mut(|a| (a.nav_query, a.nav_scroll, a.nav_hover) = (text, 0, None));
                InvalidateRect(hwnd, null(), 0);
            }
            // left empty: the hint comes back (tag source HWND so stale killfocus cannot close a new search box)
            EN_KILLFOCUS if GetWindowTextLengthW(lp as HWND) == 0 => _ = PostMessageW(hwnd, WM_NAV_KEY, VK_ESCAPE as usize, lp),
            _ => {}
        }
        0
    }
}

pub(super) unsafe fn on_nav_key(hwnd: HWND, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        if lp != 0 {
            let src = lp as HWND;
            let current = GetDlgItem(hwnd, sidebar::NAV_SEARCH);
            let len = if !src.is_null() && src == current { GetWindowTextLengthW(src) } else { 0 };
            if !should_close_nav_on_killfocus(src, current, GetFocus(), len) {
                return 0;
            }
        }
        sidebar::key(hwnd, wp as u16);
        0
    }
}

pub(super) unsafe fn on_ctl_color_edit(wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        let t = theme();
        SetTextColor(wp as HDC, t.fg);
        let bg = if matches!(GetDlgCtrlID(lp as HWND), APP_SEARCH | sidebar::NAV_SEARCH) { t.card } else { t.bg };
        SetBkColor(wp as HDC, bg);
        SetDCBrushColor(wp as HDC, bg);
        GetStockObject(DC_BRUSH) as LRESULT
    }
}

pub(super) unsafe fn on_edit_key(hwnd: HWND, wp: WPARAM) -> LRESULT {
    unsafe {
        if wp == VK_RETURN as usize {
            submit_prompt(hwnd);
        } else {
            close_prompt(hwnd);
            APP.with_borrow_mut(|a| a.msg = None);
            InvalidateRect(hwnd, null(), 0);
        }
        0
    }
}

#[test]
fn empty_nav_killfocus_ignores_stale_or_refocused_edit() {
    let old = 0x100usize as HWND;
    let fresh = 0x200usize as HWND;
    let parent = 0x300usize as HWND;
    assert!(should_close_nav_on_killfocus(old, old, parent, 0));
    assert!(!should_close_nav_on_killfocus(std::ptr::null_mut(), old, parent, 0));
    assert!(!should_close_nav_on_killfocus(old, std::ptr::null_mut(), parent, 0));
    assert!(!should_close_nav_on_killfocus(old, fresh, fresh, 0));
    assert!(!should_close_nav_on_killfocus(old, old, old, 0));
    assert!(!should_close_nav_on_killfocus(old, old, parent, 3));
}
