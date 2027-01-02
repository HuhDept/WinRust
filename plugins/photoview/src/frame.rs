use crate::{APP, prefs, titlebar};
use windows_sys::Win32::{
    Foundation::HWND,
    Graphics::{
        Dwm::{DwmSetWindowAttribute, DWMWA_CAPTION_COLOR, DWMWA_COLOR_DEFAULT, DWMWA_TEXT_COLOR, DWMWA_USE_IMMERSIVE_DARK_MODE},
        Gdi::{RedrawWindow, RDW_FRAME, RDW_INVALIDATE},
    },
    UI::WindowsAndMessaging::{HWND_NOTOPMOST, HWND_TOPMOST, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SetWindowPos},
};

/// Applies DWM dark/light frame attributes, custom titlebar frame extension, menu theme,
/// and Always-on-Top state matching the active theme preference.
pub(super) fn apply(hwnd: HWND) {
    let p = APP.with_borrow(|a| a.prefs);
    let (dark, caption, text) = if winrust_common::style::high_contrast() {
        (false, DWMWA_COLOR_DEFAULT, DWMWA_COLOR_DEFAULT)
    } else {
        let (is_dark, pal) = prefs::effective_theme(&p);
        (is_dark, pal.bg, pal.text)
    };
    let set = |attr: i32, value: u32| unsafe { DwmSetWindowAttribute(hwnd, attr as u32, (&raw const value).cast(), size_of::<u32>() as u32) };
    set(DWMWA_USE_IMMERSIVE_DARK_MODE, u32::from(dark));
    set(DWMWA_CAPTION_COLOR, caption);
    set(DWMWA_TEXT_COLOR, text);
    titlebar::extend_frame(hwnd);
    winrust_common::style::set_menu_theme(dark);
    unsafe {
        let z = if p.always_on_top { HWND_TOPMOST } else { HWND_NOTOPMOST };
        SetWindowPos(hwnd, z, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
    }
}

pub(super) fn refresh(hwnd: HWND) {
    winrust_common::style::reload();
    winrust_common::style::refresh_windows_look();
    apply(hwnd);
    unsafe { RedrawWindow(hwnd, std::ptr::null(), std::ptr::null_mut(), RDW_FRAME | RDW_INVALIDATE) };
}
