//! Start search is owner-drawn. Keep the IME anchor stable while blinking only the painted line.
use super::*;

pub(super) const TIMER: usize = 11;
thread_local! {
    static FIELD: Cell<Option<RECT>> = const { Cell::new(None) };
    static ON: Cell<bool> = const { Cell::new(true) };
}

fn contains(r: RECT, p: POINT) -> bool {
    (r.left..r.right).contains(&p.x) && (r.top..r.bottom).contains(&p.y)
}

fn interval(ms: u32) -> Option<u32> {
    match ms { u32::MAX => None, 0 => Some(530), n => Some(n) }
}

pub(super) fn paint(field: RECT) -> bool {
    FIELD.set(Some(field));
    ON.get() && OPEN_PIN_GROUP.get().is_none()
}

unsafe fn reset(hw: HWND) {
    if !ON.replace(true) && let Some(field) = FIELD.get() { InvalidateRect(hw, &field, 0); }
    if let Some(ms) = interval(GetCaretBlinkTime()) {
        SetTimer(hw, TIMER, ms, None);
    } else {
        KillTimer(hw, TIMER);
    }
}

pub(super) unsafe fn message(hw: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    match msg {
        WM_SETFOCUS => { FIELD.set(None); reset(hw); }
        WM_KILLFOCUS => {
            KillTimer(hw, TIMER);
            FIELD.set(None);
            ON.set(false);
        }
        WM_TIMER if wp == TIMER => {
            if let Some(field) = FIELD.get() && show_start_search() && OPEN_PIN_GROUP.get().is_none() {
                ON.set(!ON.get());
                InvalidateRect(hw, &field, 0);
            }
            return Some(0);
        }
        WM_SETCURSOR if lp & 0xffff == HTCLIENT as isize && show_start_search() && OPEN_PIN_GROUP.get().is_none() => {
            let mut pt: POINT = zeroed();
            if let Some(field) = FIELD.get() && GetCursorPos(&mut pt) != 0
                && ScreenToClient(hw, &mut pt) != 0 && contains(field, pt) {
                SetCursor(LoadCursorW(null_mut(), IDC_IBEAM));
                return Some(1);
            }
        }
        WM_LBUTTONDOWN | WM_KEYDOWN | WM_CHAR | WM_IME_COMPOSITION | WM_SETTINGCHANGE
            if GetFocus() == hw && GROUP_RENAME.with_borrow(Option::is_none) => reset(hw),
        _ => {}
    }
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn respects_disabled_blink_and_falls_back_only_on_error() {
        assert_eq!(interval(u32::MAX), None);
        assert_eq!(interval(0), Some(530));
        assert_eq!(interval(400), Some(400));
    }

    #[test]
    fn use_painted_physical_bounds_excluding_adjacent_buttons() {
        let r = RECT { left: 96, top: 30, right: 744, bottom: 84 };
        assert!(contains(r, POINT { x: 96, y: 30 }));
        assert!(!contains(r, POINT { x: 95, y: 30 }));
        assert!(!contains(r, POINT { x: 744, y: 45 }));
        assert!(!contains(r, POINT { x: 100, y: 84 }));
    }
}
