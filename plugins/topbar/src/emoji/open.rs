//! Opens the picker's window: near the caret with Win+., or in the place of the clipboard when one goes over from it.
use super::*;
use super::input::wnd_proc;
use std::sync::{Once, atomic::Ordering};
use windows_sys::Win32::Graphics::{Dwm::DwmSetWindowAttribute, Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromPoint}};

/// Win+. / Win+;: opens the emoji picker near the active caret (or cursor), toggling closed if already open.
pub unsafe fn show() {
    let hw = HW.get();
    if !hw.is_null() && IsWindowVisible(hw) != 0 {
        close_picker();
        return;
    }
    crate::hist::close();
    open(GetForegroundWindow(), None);
}

/// Goes over from the clipboard to `tab`, with the window's corner at `at`; what is picked still goes to `target`.
pub(crate) unsafe fn show_tab(tab: Tab, target: HWND, at: POINT) {
    MODE.set(tab);
    open(target, Some(at));
}

unsafe fn open(target: HWND, at: Option<POINT>) {
    static REG: Once = Once::new();
    let cls = wide("topbar_emoji");
    REG.call_once(|| {
        let wc = WNDCLASSW {
            lpfnWndProc: Some(wnd_proc),
            hInstance: GetModuleHandleW(null()),
            lpszClassName: cls.as_ptr(),
            hCursor: LoadCursorW(null_mut(), IDC_ARROW),
            ..zeroed()
        };
        RegisterClassW(&wc);
    });

    let mut hw = HW.get();
    TARGET.set(target);
    SEL.set(0);
    SCROLL.set(0);
    HOVER.set(None);
    SEL_ALL.set(false);
    QUERY.with_borrow_mut(|q| q.clear());

    let anchor = at.map_or_else(|| anchor(target), |pt| (pt, MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST)));
    let (mut dpi, mut dy) = (96, 96);
    windows_sys::Win32::UI::HiDpi::GetDpiForMonitor(anchor.1, 0, &mut dpi, &mut dy); // 0: MDT_EFFECTIVE_DPI
    super::input::PICKER_SCALE.set(dpi as f32 / 96.0);
    let (w, h) = super::input::at_scale(|| (sc(W_DP), sc(H_DP)));
    if hw.is_null() {
        hw = CreateWindowExW(
            WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE,
            cls.as_ptr(),
            null(),
            WS_POPUP,
            0, 0, w, h,
            null_mut(), null_mut(), GetModuleHandleW(null()), null(),
        );
        if hw.is_null() {
            return;
        }
        HW.set(hw);
        let corner: i32 = 2; // DWMWCP_ROUND
        DwmSetWindowAttribute(hw, 33, &corner as *const i32 as _, 4);
    }

    let (x, y) = anchor_pos(anchor, w, h);
    SetWindowPos(hw, HWND_TOPMOST, x, y, w, h, SWP_SHOWWINDOW | SWP_NOACTIVATE);
    super::keys::OPEN_HW.store(hw as isize, Ordering::SeqCst);
    super::input::sync_mouse_state();
    SetTimer(hw, super::input::CLOSE_TIMER, super::input::CLOSE_POLL_MS, None);
    InvalidateRect(hw, null(), 0);
}
