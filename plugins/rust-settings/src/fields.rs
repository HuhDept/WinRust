//! The text fields of the window: the search on the Apps page, and the key handling every field shares.

use super::*;

// Keep the search box in the fixed title area when the list scrolls.
pub(super) fn search_rect(cw: i32, dpi: i32) -> (RECT, RECT) {
    let p = |n: i32| n * dpi / 96;
    let (l, right) = col(cw, dpi);
    let width = ((right - l) / 2).min(p(320));
    let r = RECT { left: right - width, top: p(52), right, bottom: p(84) };
    (r, RECT { left: r.left + p(34), top: p(58), right: right - p(8), bottom: p(79) })
}

/// The Win32 `EDIT` rect inside the bottom prompt's rounded field.
/// Matches `sidebar::field`'s top inset (`6` DIP) to center `14.5` DIP text while keeping `20` DIP height so descenders are not clipped.
pub(super) fn prompt_field(cw: i32, ch: i32, dpi: i32) -> RECT {
    let (_, e) = bar(cw, ch, dpi);
    let p = |n: i32| n * dpi / 96;
    let left = e.left + p(6);
    let right = (e.right - p(6)).max(left);
    let top = e.top + p(6);
    RECT { left, top, right, bottom: (e.bottom - p(4)).max(top) }
}

pub(super) unsafe fn open_app_search(hwnd: HWND) {
    unsafe {
        let mut rc: RECT = std::mem::zeroed();
        GetClientRect(hwnd, &mut rc);
        let (dpi, font) = APP.with_borrow(|a| (a.dpi, a.fonts[0]));
        let (_, e) = search_rect(rc.right, dpi);
        let style = WS_CHILD | WS_VISIBLE | ES_AUTOHSCROLL as u32;
        let ed = CreateWindowExW(0, wide("EDIT").as_ptr(), null(), style, e.left, e.top, e.right - e.left, e.bottom - e.top, hwnd, APP_SEARCH as HMENU, GetModuleHandleW(null()), null());
        if ed.is_null() { return; }
        SendMessageW(ed, WM_SETFONT, font as usize, 0);
        SendMessageW(ed, EM_LIMITTEXT, 256, 0);
        EDIT_PROC.store(SetWindowLongPtrW(ed, GWLP_WNDPROC, edit_proc as *const () as isize), std::sync::atomic::Ordering::Relaxed);
        SetFocus(ed);
    }
}

pub(super) static EDIT_PROC: std::sync::atomic::AtomicIsize = std::sync::atomic::AtomicIsize::new(0);

thread_local! {
    static SETTING_APP_SEARCH: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

struct SearchGuard(bool);
impl Drop for SearchGuard {
    fn drop(&mut self) { SETTING_APP_SEARCH.set(self.0); }
}

pub(crate) fn setting_app_search() -> bool { SETTING_APP_SEARCH.get() }

/// Updates the Apps search box text without triggering a user-edit `EN_CHANGE` cycle.
pub(crate) unsafe fn set_app_search_text(hwnd: HWND, text: &str) {
    unsafe {
        let ed = GetDlgItem(hwnd, APP_SEARCH);
        if ed.is_null() { return; }
        let _guard = SearchGuard(SETTING_APP_SEARCH.replace(true));
        SetWindowTextW(ed, wide(text).as_ptr());
        let n = text.encode_utf16().count();
        SendMessageW(ed, EM_SETSEL, n, n as isize);
    }
}

/// Pre-fills the Installed apps search box from a CLI or reopen request and refreshes the page.
pub(crate) unsafe fn apply_app_query(hwnd: HWND, query: &str) {
    let q = normalize_app_query(query);
    if q.is_empty() { return; }
    APP.with_borrow_mut(|a| {
        filter_apps(a, &q);
        a.app_query_auto = true;
    });
    unsafe {
        set_app_search_text(hwnd, &q);
        refresh_page(hwnd);
    }
}

/// Ctrl without Alt: AltGr is Ctrl+Alt and types letters.
fn ctrl() -> bool { unsafe { GetKeyState(VK_CONTROL as i32) < 0 && GetKeyState(VK_MENU as i32) >= 0 } }

unsafe fn nav_key(h: HWND, vk: u16) -> bool {
    unsafe {
        if vk == VK_TAB {
            SetFocus(GetParent(h));
            PostMessageW(GetParent(h), WM_KEYDOWN, VK_TAB as usize, 0); // on to the page
        } else {
            PostMessageW(GetParent(h), WM_NAV_KEY, vk as usize, 0);
        }
    }
    true
}

unsafe fn app_search_key(h: HWND, vk: u16) -> bool {
    unsafe {
        match vk {
            VK_ESCAPE if GetWindowTextLengthW(h) > 0 => { SetWindowTextW(h, wide("").as_ptr()); }
            VK_RETURN => { SetFocus(GetParent(h)); }
            VK_TAB => { SetFocus(GetParent(h)); PostMessageW(GetParent(h), WM_KEYDOWN, VK_TAB as usize, 0); }
            _ => { PostMessageW(GetParent(h), WM_KEYDOWN, vk as usize, 0); }
        }
    }
    true
}

unsafe fn prompt_key(h: HWND, vk: u16) -> bool {
    unsafe { PostMessageW(GetParent(h), WM_EDIT_KEY, vk as usize, 0); } // posted: the field is destroyed there
    true
}

/// The field's own procedure, delegating Enter/Esc/Tab beep silencing, Ctrl+A, and Ctrl+Backspace to `winrust_common::edits`.
pub(super) unsafe extern "system" fn edit_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    use winrust_common::edits::{EditFlags, handle_msg};
    unsafe {
        let id = GetDlgCtrlID(h);
        if id == sidebar::NAV_SEARCH || id == APP_SEARCH {
            let flags = EditFlags::FORWARD_ENTER_ESC | EditFlags::FORWARD_TAB | EditFlags::CTRL_A | EditFlags::CTRL_BACKSPACE;
            let on_key = if id == sidebar::NAV_SEARCH { nav_key } else { app_search_key };
            if let Some(r) = handle_msg(h, msg, wp, lp, flags, Some(on_key)) { return r; }
            match (msg, wp as u16) {
                (WM_KEYDOWN, VK_UP | VK_DOWN) if id == sidebar::NAV_SEARCH => { PostMessageW(GetParent(h), WM_NAV_KEY, wp, 0); return 0; }
                (WM_KEYDOWN, VK_UP | VK_DOWN) => { PostMessageW(GetParent(h), msg, wp, lp); return 0; }
                (WM_KEYDOWN, VK_K) if ctrl() && id == APP_SEARCH => { PostMessageW(GetParent(h), msg, wp, lp); return 0; }
                (WM_KEYDOWN, VK_K | VK_F) if ctrl() => { SendMessageW(h, EM_SETSEL, 0, -1); return 0; }
                (WM_CHAR, 6 | 11) => return 0, // Ctrl+F / Ctrl+K
                _ => {}
            }
        } else {
            let flags = EditFlags::FORWARD_ENTER_ESC | EditFlags::CTRL_A | EditFlags::CTRL_BACKSPACE;
            if let Some(r) = handle_msg(h, msg, wp, lp, flags, Some(prompt_key)) { return r; }
        }
        match msg {
            WM_SYSKEYDOWN if wp == VK_LEFT as usize => { PostMessageW(GetParent(h), msg, wp, lp); 0 } // back
            _ => CallWindowProcW(std::mem::transmute::<isize, WNDPROC>(EDIT_PROC.load(std::sync::atomic::Ordering::Relaxed)), h, msg, wp, lp),
        }
    }
}

/// Moves the edit fields (the prompt's field, the Apps search and the sidebar search) to where the layout at `dpi` draws them.
pub(crate) unsafe fn place_edits(hwnd: HWND, dpi: i32) {
    unsafe {
        let ed = APP.with_borrow(|a| a.edit);
        let search = GetDlgItem(hwnd, APP_SEARCH);
        let nav = GetDlgItem(hwnd, sidebar::NAV_SEARCH);
        if ed != 0 || !search.is_null() || !nav.is_null() {
            let mut rc: RECT = std::mem::zeroed();
            GetClientRect(hwnd, &mut rc);
            if ed != 0 {
                let e = prompt_field(rc.right, rc.bottom, dpi);
                MoveWindow(ed as HWND, e.left, e.top, e.right - e.left, e.bottom - e.top, 1);
            }
            if !search.is_null() {
                let e = search_rect(rc.right, dpi).1;
                MoveWindow(search, e.left, e.top, e.right - e.left, e.bottom - e.top, 1);
            }
            if !nav.is_null() {
                let e = sidebar::field(dpi);
                MoveWindow(nav, e.left, e.top, e.right - e.left, e.bottom - e.top, 1);
            }
        }
    }
}

#[test]
fn ctrl_a_selects_the_custom_dns_text() {
    unsafe {
        open_prompt(HWND_MESSAGE, Prompt::Dns("192.0.2.1, 192.0.2.2".into()));
        let h = APP.with_borrow(|a| a.edit as HWND);
        assert!(!h.is_null());
        SendMessageW(h, EM_SETSEL, 4, 4); // move the caret off the initial selection
        SendMessageW(h, WM_CHAR, 1, 1); // Ctrl+A
        SendMessageW(h, WM_CHAR, b'9' as usize, 1);
        let text = edit_text(h as isize);
        close_prompt(HWND_MESSAGE);
        assert_eq!(text, "9");
    }
}

#[test]
fn prompt_field_is_vertically_centered_inside_the_prompt_box_at_every_dpi() {
    for dpi in [96, 120, 144, 192] {
        let p = |n: i32| n * dpi / 96;
        let (cw, ch) = (1010 * dpi / 96, 720 * dpi / 96);
        let (_, outer) = bar(cw, ch, dpi);
        let inner = prompt_field(cw, ch, dpi);
        let sidebar_top_inset = sidebar::field(dpi).top - p(sidebar::SEARCH.0);
        assert_eq!(inner.top - outer.top, sidebar_top_inset);
        assert_eq!(inner.left - outer.left, p(6));
        assert_eq!(outer.right - inner.right, p(6));
        assert!(inner.bottom - inner.top >= p(20));
        assert!(inner.bottom < outer.bottom);
        for (narrow_w, narrow_h) in [(0, 0), (20, 20)] {
            let clamped = prompt_field(narrow_w, narrow_h, dpi);
            assert!(clamped.right >= clamped.left && clamped.bottom >= clamped.top);
        }
    }
}
