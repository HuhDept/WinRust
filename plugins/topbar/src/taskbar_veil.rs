//! Keeps a replaced Explorer taskbar transparent, so nothing flashes when Explorer shows it again.
//!
//! Hiding needs Explorer's own thread, and that thread can be busy for a second while a program enters or leaves full
//! screen: until it answers, the taskbar it has just shown again stays on the screen. An alpha of 0 is applied by DWM
//! and lasts over Explorer's SHOW, so the taskbar is not seen however long the hide takes, and clicks go through it.

use windows_sys::Win32::{
    Foundation::HWND,
    UI::WindowsAndMessaging::{GWL_EXSTYLE, GetLayeredWindowAttributes, GetWindowLongPtrW, LWA_ALPHA, SetLayeredWindowAttributes, SetWindowLongPtrW, WS_EX_LAYERED, WS_EX_TRANSPARENT},
};

/// Transparent for the eye and for the mouse. Explorer's taskbars have neither style.
const STYLES: isize = (WS_EX_LAYERED | WS_EX_TRANSPARENT) as isize;

/// What a taskbar window's layering says about who made it transparent.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Veil {
    /// Not a layered window: Explorer's own state.
    Off,
    /// Layered with an alpha of 0: ours, also when a killed bar left it.
    On,
    /// Layered by another program (a transparency tool): left as it is.
    Foreign,
}

/// `alpha` is the constant alpha of the window, `None` when it has none.
pub(crate) fn veil_of(ex_style: isize, alpha: Option<u8>) -> Veil {
    if ex_style & WS_EX_LAYERED as isize == 0 { return Veil::Off; }
    if alpha == Some(0) { Veil::On } else { Veil::Foreign }
}

unsafe fn read(w: HWND) -> (isize, Veil) {
    let ex = GetWindowLongPtrW(w, GWL_EXSTYLE);
    let (mut key, mut alpha, mut flags) = (0, 0, 0);
    let has = GetLayeredWindowAttributes(w, &mut key, &mut alpha, &mut flags) != 0 && flags & LWA_ALPHA != 0;
    (ex, veil_of(ex, has.then_some(alpha)))
}

/// Makes `w` transparent. Does nothing when it already is, so it can be asked on every re-hide.
pub(crate) unsafe fn cover(w: HWND) {
    let (ex, Veil::Off) = read(w) else { return };
    SetWindowLongPtrW(w, GWL_EXSTYLE, ex | STYLES);
    if SetLayeredWindowAttributes(w, 0, 0, LWA_ALPHA) == 0 { SetWindowLongPtrW(w, GWL_EXSTYLE, ex); }
}

/// Undoes `cover`, also for a bar that was killed. A taskbar another program made translucent is not touched.
pub(crate) unsafe fn lift(w: HWND) {
    let (ex, Veil::On) = read(w) else { return };
    SetLayeredWindowAttributes(w, 0, 255, LWA_ALPHA);
    SetWindowLongPtrW(w, GWL_EXSTYLE, ex & !STYLES);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, WS_EX_TOOLWINDOW, WS_POPUP};

    const LAYERED: isize = WS_EX_LAYERED as isize;

    /// A hidden window of the test: no real taskbar is involved.
    struct Window(HWND);
    impl Window {
        fn new() -> Self {
            let class: Vec<u16> = "Static\0".encode_utf16().collect();
            let w = unsafe { CreateWindowExW(WS_EX_TOOLWINDOW, class.as_ptr(), null(), WS_POPUP, 0, 0, 10, 10, null_mut(), null_mut(), null_mut(), null()) };
            assert!(!w.is_null());
            Self(w)
        }
        fn ex(&self) -> isize { unsafe { GetWindowLongPtrW(self.0, GWL_EXSTYLE) } }
        fn veil(&self) -> Veil { unsafe { read(self.0).1 } }
    }
    impl Drop for Window { fn drop(&mut self) { unsafe { DestroyWindow(self.0); } } }

    #[test]
    fn only_a_layered_window_with_no_alpha_left_is_ours() {
        assert_eq!(veil_of(0x88, None), Veil::Off);
        assert_eq!(veil_of(0x88, Some(0)), Veil::Off);
        assert_eq!(veil_of(0x88 | LAYERED, Some(0)), Veil::On);
        assert_eq!(veil_of(0x88 | LAYERED, Some(200)), Veil::Foreign);
        assert_eq!(veil_of(0x88 | LAYERED, None), Veil::Foreign);
    }

    #[test]
    fn lifting_gives_the_window_its_own_style_back() {
        let w = Window::new();
        let before = w.ex();
        unsafe { cover(w.0); cover(w.0); }
        assert_eq!((w.ex(), w.veil()), (before | STYLES, Veil::On));
        unsafe { lift(w.0); lift(w.0); }
        assert_eq!((w.ex(), w.veil()), (before, Veil::Off));
    }

    #[test]
    fn a_window_another_program_made_translucent_is_left_alone() {
        let w = Window::new();
        unsafe {
            SetWindowLongPtrW(w.0, GWL_EXSTYLE, w.ex() | LAYERED);
            SetLayeredWindowAttributes(w.0, 0, 200, LWA_ALPHA);
            let before = w.ex();
            cover(w.0);
            lift(w.0);
            let (mut key, mut alpha, mut flags) = (0, 0, 0);
            GetLayeredWindowAttributes(w.0, &mut key, &mut alpha, &mut flags);
            assert_eq!((w.ex(), alpha), (before, 200));
        }
    }
}
