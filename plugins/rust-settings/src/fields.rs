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

/// Ctrl without Alt: AltGr is Ctrl+Alt and types letters.
fn ctrl() -> bool { unsafe { GetKeyState(VK_CONTROL as i32) < 0 && GetKeyState(VK_MENU as i32) >= 0 } }

/// The field's own procedure, which keeps Enter and Esc (a single-line edit only beeps at them) for the window.
pub(super) unsafe extern "system" fn edit_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        if GetDlgCtrlID(h) == sidebar::NAV_SEARCH {
            match (msg, wp as u16) {
                (WM_KEYDOWN, VK_RETURN | VK_ESCAPE | VK_UP | VK_DOWN) => { PostMessageW(GetParent(h), WM_NAV_KEY, wp, 0); return 0; }
                (WM_KEYDOWN, VK_K | VK_F) if ctrl() => { SendMessageW(h, EM_SETSEL, 0, -1); return 0; }
                (WM_KEYDOWN, VK_TAB) => { SetFocus(GetParent(h)); PostMessageW(GetParent(h), msg, wp, lp); return 0; } // on to the page
                (WM_CHAR, 6 | 9 | 11 | 13 | 27) => return 0, // what those keys would type (or beep at)
                _ => {}
            }
        }
        if msg == WM_KEYDOWN && GetDlgCtrlID(h) == APP_SEARCH {
            match wp as u16 {
                VK_ESCAPE if GetWindowTextLengthW(h) > 0 => { SetWindowTextW(h, wide("").as_ptr()); return 0; }
                VK_RETURN => { SetFocus(GetParent(h)); return 0; }
                VK_TAB => { SetFocus(GetParent(h)); PostMessageW(GetParent(h), msg, wp, lp); return 0; }
                VK_ESCAPE | VK_UP | VK_DOWN => { PostMessageW(GetParent(h), msg, wp, lp); return 0; }
                VK_K if ctrl() => { PostMessageW(GetParent(h), msg, wp, lp); return 0; }
                VK_F if ctrl() => { SendMessageW(h, EM_SETSEL, 0, -1); return 0; }
                _ => {}
            }
        }
        match msg {
            WM_KEYDOWN if wp == VK_A as usize && ctrl() => { SendMessageW(h, EM_SETSEL, 0, -1); 0 }
            WM_SYSKEYDOWN if wp == VK_LEFT as usize => { PostMessageW(GetParent(h), msg, wp, lp); 0 } // back
            WM_KEYDOWN if wp == VK_RETURN as usize || wp == VK_ESCAPE as usize => {
                PostMessageW(GetParent(h), WM_EDIT_KEY, wp, 0); // posted: the field is destroyed there
                0
            }
            WM_CHAR if matches!(wp, 1 | 13 | 27) || (matches!(wp, 6 | 9 | 11) && GetDlgCtrlID(h) == APP_SEARCH) => 0,
            WM_CHAR if wp == winrust_common::edits::CTRL_BACKSPACE => { winrust_common::edits::delete_word(h); 0 }
            _ => CallWindowProcW(std::mem::transmute::<isize, WNDPROC>(EDIT_PROC.load(std::sync::atomic::Ordering::Relaxed)), h, msg, wp, lp),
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
        let mut saved = [0u8; 256];
        assert_ne!(GetKeyboardState(saved.as_mut_ptr()), 0);
        let mut keys = [0u8; 256];
        keys[VK_CONTROL as usize] = 0x80;
        assert_ne!(SetKeyboardState(keys.as_ptr()), 0);
        SendMessageW(h, WM_KEYDOWN, VK_A as usize, 1);
        SendMessageW(h, WM_CHAR, 1, 1);
        assert_ne!(SetKeyboardState(saved.as_ptr()), 0);
        SendMessageW(h, WM_CHAR, b'9' as usize, 1);
        let text = edit_text(h as isize);
        close_prompt(HWND_MESSAGE);
        assert_eq!(text, "9");
    }
}
