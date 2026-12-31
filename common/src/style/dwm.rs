//! DWM dark title bar attribute helper with Windows 10 1809 LTSC (attribute 19) support (#4105).
use std::ptr::null_mut;
use windows_sys::Win32::{
    Foundation::HWND,
    Graphics::Dwm::{DWMWA_CAPTION_COLOR, DWMWA_COLOR_DEFAULT, DWMWA_TEXT_COLOR, DwmSetWindowAttribute},
    UI::WindowsAndMessaging::{
        IsWindowVisible, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
        SetWindowPos,
    },
};

const DWMWA_USE_IMMERSIVE_DARK_MODE_BEFORE_20H1: u32 = 19;
const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;

/// Returns the DWM attribute ID for immersive dark mode for the given Windows build number.
/// - Builds `< 17763`: unsupported (`None`).
/// - Builds `17763..19041` (Windows 10 1809 LTSC through 1909): attribute `19`.
/// - Builds `>= 19041` (Windows 10 2004+ and Windows 11): attribute `20`.
pub const fn dark_title_bar_attr(build: u32) -> Option<u32> {
    if build < 17763 {
        None
    } else if build < 19041 {
        Some(DWMWA_USE_IMMERSIVE_DARK_MODE_BEFORE_20H1)
    } else {
        Some(DWMWA_USE_IMMERSIVE_DARK_MODE)
    }
}

/// Applies `DWMWA_USE_IMMERSIVE_DARK_MODE` using the build-appropriate attribute ID.
/// Forces a non-client frame repaint when `hwnd` is already visible so Windows 10 1809 updates immediately.
pub fn set_dark_title_bar(hwnd: HWND, dark: bool) {
    let Some(attr) = dark_title_bar_attr(crate::windows_build()) else {
        return;
    };
    let value: i32 = i32::from(dark);
    unsafe {
        let _ = DwmSetWindowAttribute(hwnd, attr, (&raw const value).cast(), size_of::<i32>() as u32);
        if IsWindowVisible(hwnd) != 0 {
            let _ = SetWindowPos(
                hwnd,
                null_mut(),
                0,
                0,
                0,
                0,
                SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
            );
        }
    }
}

/// The caption colours of a window whose caption the program draws itself.
///
/// Every window with `WS_CAPTION` keeps a compositor caption, and DWM paints it in the system accent
/// colour (magenta or purple under many themes) unless the program hands it its own: this is the one
/// place that hands them over, for the caption colours of the resolved look. Windows 11 honours both
/// attributes; older Windows ignores them and keeps the caption it had.
pub fn claim_caption(hwnd: HWND, bg: u32, fg: u32) {
    unsafe {
        for (attr, value) in [(DWMWA_CAPTION_COLOR as u32, bg), (DWMWA_TEXT_COLOR as u32, fg)] {
            let _ = DwmSetWindowAttribute(hwnd, attr, (&raw const value).cast(), size_of::<u32>() as u32);
        }
    }
}

/// Gives the caption back to the compositor, for a window that lets DWM draw it.
pub fn release_caption(hwnd: HWND) {
    unsafe {
        for attr in [DWMWA_CAPTION_COLOR as u32, DWMWA_TEXT_COLOR as u32] {
            let fallback = DWMWA_COLOR_DEFAULT;
            let _ = DwmSetWindowAttribute(hwnd, attr, (&raw const fallback).cast(), size_of::<u32>() as u32);
        }
    }
}

/// Asks Windows to measure the frame again, so the window's `WM_NCCALCSIZE` runs once more and the
/// client area keeps the caption's place. Call it after the styles and attributes that shape the
/// frame change (a look switch, a style switch): without it DWM keeps the frame it measured last,
/// and a compositor caption measured then can stay above the caption the program paints.
pub fn recompute_frame(hwnd: HWND) {
    unsafe {
        let _ = SetWindowPos(
            hwnd,
            null_mut(),
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED,
        );
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dark_title_bar_attr_matches_windows_build_ranges() {
        assert_eq!(dark_title_bar_attr(0), None);
        assert_eq!(dark_title_bar_attr(17134), None);
        assert_eq!(dark_title_bar_attr(17763), Some(19));
        assert_eq!(dark_title_bar_attr(18363), Some(19));
        assert_eq!(dark_title_bar_attr(19040), Some(19));
        assert_eq!(dark_title_bar_attr(19041), Some(20));
        assert_eq!(dark_title_bar_attr(22621), Some(20));
    }
}
