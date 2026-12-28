use windows_sys::Win32::{
    Foundation::{HWND, POINT},
    Graphics::Gdi::ScreenToClient,
    UI::{Input::KeyboardAndMouse::IsWindowEnabled, WindowsAndMessaging::{ChildWindowFromPointEx, CWP_SKIPINVISIBLE}},
};

/// A list returns HTTRANSPARENT for its margins so the parent can start a
/// marquee. OLE also picks the parent there. Check the actual child bounds
/// without another WM_NCHITTEST, excluding headers, edit boxes and overlays.
pub(super) fn over_list(main: HWND, list: HWND, screen: POINT) -> bool {
    unsafe {
        let (mut outer, mut inner) = (screen, screen);
        !list.is_null() && IsWindowEnabled(list) != 0
            && ScreenToClient(main, &mut outer) != 0
            && ChildWindowFromPointEx(main, outer, CWP_SKIPINVISIBLE) == list
            && ScreenToClient(list, &mut inner) != 0
            && ChildWindowFromPointEx(list, inner, CWP_SKIPINVISIBLE) == list
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::{
        Graphics::Gdi::ClientToScreen,
        UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, WS_CHILD, WS_POPUP, WS_VISIBLE},
    };

    #[test]
    fn only_the_current_list_background_accepts_parent_drops() {
        // The parent is never shown. No system input, clipboard, drag loop or files.
        let make = |parent: HWND, style, x, y, w, h| unsafe {
            CreateWindowExW(0, windows_sys::core::w!("STATIC"), null(), style,
                x, y, w, h, parent, null_mut(), null_mut(), null())
        };
        let main = make(null_mut(), WS_POPUP, 0, 0, 640, 480);
        assert!(!main.is_null());
        struct Owner(HWND);
        impl Drop for Owner { fn drop(&mut self) { unsafe { DestroyWindow(self.0); } } }
        let _owner = Owner(main);
        let list = make(main, WS_CHILD | WS_VISIBLE, 120, 80, 400, 300);
        let header = make(list, WS_CHILD | WS_VISIBLE, 0, 0, 400, 30);
        let edit = make(list, WS_CHILD | WS_VISIBLE, 40, 40, 100, 25);
        let hidden = make(main, WS_CHILD, 120, 80, 400, 300);
        assert!([list, header, edit, hidden].iter().all(|h| !h.is_null()));
        let hit = |x, y| {
            let mut pt = POINT { x, y };
            assert_ne!(unsafe { ClientToScreen(main, &mut pt) }, 0);
            over_list(main, list, pt)
        };
        assert!(hit(120, 110) && hit(519, 379));
        assert!(!hit(119, 111) && !hit(520, 200) && !hit(300, 380));
        assert!(!hit(300, 20) && !hit(300, 109) && !hit(200, 125));
    }
}
