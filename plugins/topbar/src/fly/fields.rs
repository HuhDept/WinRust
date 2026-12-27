//! Calendar and Wi-Fi share the bar's single-line editor. The calendar keeps
//! its day navigation until the user clicks or starts editing the draft.
use super::*;

thread_local! {
    static FOCUSED: Cell<bool> = const { Cell::new(false) };
    static SELECTING: Cell<bool> = const { Cell::new(false) };
    static MENU: Cell<bool> = const { Cell::new(false) };
    static EXTERNAL: Cell<bool> = const { Cell::new(false) };
    static SESSION: Cell<u32> = const { Cell::new(0) };
}

pub(super) fn reset() {
    SESSION.set(SESSION.get().wrapping_add(1));
    FOCUSED.set(false);
    SELECTING.set(false);
    REM_TEXT.set(Line::default());
    PASS.set(None);
}

pub(super) fn menu_active() -> bool {
    MENU.get() || group_rename_menu_active()
}

pub(super) fn focus_reminder() { FOCUSED.set(true); }
pub(super) fn reminder_focused() -> bool { FOCUSED.get() }

fn with_line<T>(k: Kind, f: impl FnOnce(&mut Line) -> T) -> Option<T> {
    match k {
        Kind::Cal => Some(REM_TEXT.with_borrow_mut(f)),
        Kind::Wifi => PASS.with_borrow_mut(|p| p.as_mut().map(|(_, line, _)| f(line))),
        _ => None,
    }
}

// Both delayed clipboard rendering and TrackPopupMenu run other window messages.
// Never hold a borrow across either call or write a stale draft into another panel.
fn external(k: Kind, f: impl FnOnce(&mut Line)) {
    let session = SESSION.get();
    let Some(mut line) = with_line(k, |line| {
        if k == Kind::Wifi { std::mem::replace(line, Line::password()) } else { std::mem::take(line) }
    }) else { return };
    EXTERNAL.set(true);
    f(&mut line);
    EXTERNAL.set(false);
    if session == SESSION.get() { with_line(k, |slot| *slot = line); }
}

fn inside(k: Kind, x: i32, y: i32) -> bool {
    let rc = if k == Kind::Cal { rem_input(CAL_W) } else { r(16, 90, 344, 128) };
    x >= rc.left && x < rc.right && y >= rc.top && y < rc.bottom
}

unsafe fn cancel(hw: HWND, k: Kind) {
    if SELECTING.take() {
        with_line(k, Line::release);
        if GetCapture() == hw { ReleaseCapture(); }
    }
}

unsafe fn popup(hw: HWND, k: Kind, click: Option<POINT>, limit: usize) {
    cancel(hw, k);
    let Some((Some(pt), options)) = with_line(k, |line| {
        if let Some(pt) = click { line.context_point(pt.x); }
        (click.or_else(|| line.caret_point()), line.menu_options())
    }) else { return };
    FOCUSED.set(true);
    InvalidateRect(hw, null(), 0);
    let before = GetForegroundWindow();
    let session = SESSION.get();
    MENU.set(true);
    let command = winrust_common::edits::menu::popup(hw, pt, options);
    MENU.set(false);
    if session != SESSION.get() || FH.get() != hw { return }
    let after = GetForegroundWindow();
    if after != before && after != hw {
        crate::fly::wnd::on_external_foreground();
    } else if let Some(command) = command {
        external(k, |line| line.command(hw, command, limit));
    }
}

pub(super) unsafe fn message(hw: HWND, k: Kind, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    let limit = match k {
        Kind::Start if OPEN_PIN_GROUP.get().is_some() => {
            if msg == WM_SETCURSOR && lp as u16 == HTCLIENT as u16 && group_rename_cursor(hw) { return Some(1) }
            if GROUP_RENAME.with_borrow(|r| r.is_some()) {
                if msg == WM_CONTEXTMENU && lp == -1 && group_rename_context(hw, None) { return Some(0) }
                return group_rename_ime(hw, msg, wp, lp);
            }
            return None;
        }
        Kind::Cal if cal_reminders_on() => 80,
        Kind::Wifi if PASS.with_borrow(Option::is_some) => 256,
        _ => return None,
    };
    if EXTERNAL.get() || MENU.get() {
        return matches!(msg, WM_KEYDOWN | WM_CHAR | WM_CONTEXTMENU | WM_LBUTTONDOWN | WM_LBUTTONDBLCLK | WM_RBUTTONUP).then_some(0);
    }
    let (x, y) = (lp as i16 as i32, (lp >> 16) as i16 as i32);
    let focused = k == Kind::Wifi || FOCUSED.get();
    match msg {
        WM_CAPTURECHANGED | WM_KILLFOCUS | WM_CANCELMODE | WM_IME_STARTCOMPOSITION => {
            cancel(hw, k);
            return None;
        }
        WM_KEYDOWN | WM_CHAR | WM_CONTEXTMENU if k == Kind::Cal && ime::composing() => {
            return Some(DefWindowProcW(hw, msg, wp, lp));
        }
        WM_SETCURSOR if wp == hw as usize && lp as u16 == HTCLIENT as u16 => {
            let mut pt = POINT::default();
            if SELECTING.get() || GetCursorPos(&mut pt) != 0 && ScreenToClient(hw, &mut pt) != 0 && inside(k, pt.x, pt.y) {
                SetCursor(LoadCursorW(null_mut(), IDC_IBEAM));
                return Some(1);
            }
            return None;
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            if !inside(k, x, y) {
                if FOCUSED.take() { InvalidateRect(hw, null(), 0); }
                return None;
            }
            crate::here::pressed(hw);
            if k == Kind::Cal { quick_time::dismiss(); }
            FOCUSED.set(true);
            with_line(k, |line| line.press(x, wp & 4 != 0, msg == WM_LBUTTONDBLCLK));
            SELECTING.set(true);
            SetCapture(hw);
        }
        WM_MOUSEMOVE | WM_LBUTTONUP if SELECTING.get() => {
            with_line(k, |line| line.point(x, true));
            if msg == WM_LBUTTONUP || wp & 1 == 0 { cancel(hw, k); }
        }
        WM_RBUTTONUP if inside(k, x, y) => popup(hw, k, Some(POINT { x, y }), limit),
        WM_CONTEXTMENU if lp == -1 && focused => popup(hw, k, None, limit),
        WM_KEYDOWN => {
            cancel(hw, k);
            let vk = wp as u16;
            if !focused && matches!(vk, VK_LEFT | VK_RIGHT | VK_HOME | VK_END) { return None }
            if GetKeyState(VK_MENU as i32) < 0 { return None }
            let ctrl = GetKeyState(VK_CONTROL as i32) < 0;
            let shift = GetKeyState(VK_SHIFT as i32) < 0;
            let input = |line: &mut Line| line.input(hw, vk, ctrl, shift, limit);
            if Line::uses_clipboard(vk, ctrl, shift) {
                external(k, |line| { input(line); });
            } else if with_line(k, input) != Some(true) {
                return None;
            }
            if k == Kind::Cal {
                quick_time::dismiss();
                if !matches!(vk, VK_LEFT | VK_RIGHT | VK_HOME | VK_END) { REM_PAST.set(false); }
            }
            FOCUSED.set(true);
        }
        WM_CHAR if wp != 13 => {
            if wp < 32 || wp == 127 { return Some(0) }
            if k == Kind::Cal {
                quick_time::dismiss();
                REM_PAST.set(false);
            }
            FOCUSED.set(true);
            with_line(k, |line| line.character(wp as u16, limit));
        }
        _ => return None,
    }
    InvalidateRect(hw, null(), 0);
    Some(0)
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::core::GUID;

    #[test]
    fn closing_during_delayed_paste_cannot_restore_the_password() {
        PASS.set(Some((0, Line::password(), GUID::from_u128(1))));
        external(Kind::Wifi, |line| {
            reset();
            PASS.set(Some((1, Line::password(), GUID::from_u128(2))));
            line.insert("stale", 256);
        });
        assert!(PASS.take().unwrap().1.text.is_empty());
    }

    #[test]
    fn reminder_accepts_word_deletion_and_filters_control_characters() {
        unsafe {
            reset();
            REM_TEXT.with_borrow_mut(|line| {
                line.insert("call dad", 80);
                line.input(null_mut(), VK_BACK, true, false, 80);
                line.character(127, 80);
                line.insert("mum\r\n", 80);
                assert_eq!(line.text, "call mum");
            });
            reset();
        }
    }
}
