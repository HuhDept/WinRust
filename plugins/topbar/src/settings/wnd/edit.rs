//! Text editing messages handled before the settings window's navigation and hit testing.
use super::*;

thread_local!(static COMPOSING: Cell<bool> = const { Cell::new(false) });

pub(super) unsafe fn position_caret(h: HWND) {
    if GetFocus() == h && let Some(pt) = edit_caret() {
        SetCaretPos(pt.x, pt.y - sc(18));
    }
}

pub(super) unsafe fn message(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    if EXTERNAL_EDIT.get() && matches!(msg, WM_KEYDOWN | WM_CHAR | WM_CONTEXTMENU | WM_LBUTTONDOWN | WM_LBUTTONDBLCLK) {
        return Some(0);
    }
    match msg {
        WM_SETFOCUS => {
            // A hidden system caret anchors the default IME composition window.
            CreateCaret(h, null_mut(), 1, sc(18));
            position_caret(h);
        }
        WM_KILLFOCUS => {
            COMPOSING.set(false);
            DestroyCaret();
        }
        WM_IME_STARTCOMPOSITION => {
            COMPOSING.set(true);
            position_caret(h);
        }
        WM_IME_ENDCOMPOSITION => COMPOSING.set(false),
        WM_KEYDOWN | WM_SYSKEYDOWN | WM_CONTEXTMENU if COMPOSING.get() => {
            return Some(DefWindowProcW(h, msg, wp, lp));
        }
        WM_CONTEXTMENU if lp == -1 => {
            if edit_menu(h, None) { return Some(0) }
        }
        WM_CONTEXTMENU => {
            let mut pt = POINT { x: lp as i16 as i32, y: (lp >> 16) as i16 as i32 };
            if ScreenToClient(h, &mut pt) != 0 && edit_menu(h, Some(pt)) { return Some(0) }
        }
        WM_SETCURSOR if lp as u16 == HTCLIENT as u16 => {
            let mut pt = POINT::default();
            if SELECTING.get() || GetCursorPos(&mut pt) != 0 && ScreenToClient(h, &mut pt) != 0 && field_at(hit(pt.x, pt.y)) {
                SetCursor(LoadCursorW(null_mut(), IDC_IBEAM));
                return Some(1);
            }
        }
        _ => {}
    }
    None
}
