//! DWM window attribute helpers: build-aware dark title bar (19/20, #4105) and
//! Windows 11 top-level frame attributes (33..=36) with child-window and error guards.
use std::ptr::null_mut;
use windows_sys::Win32::{
    Foundation::HWND,
    Graphics::Dwm::{DWMWA_CAPTION_COLOR, DWMWA_COLOR_DEFAULT, DWMWA_TEXT_COLOR, DwmSetWindowAttribute},
    UI::WindowsAndMessaging::{
        GWL_STYLE, GetWindowLongW, IsWindowVisible, SWP_FRAMECHANGED, SWP_NOACTIVATE,
        SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER, SetWindowPos, WS_CHILD,
    },
};

const DWMWA_USE_IMMERSIVE_DARK_MODE_BEFORE_20H1: u32 = 19;
const DWMWA_USE_IMMERSIVE_DARK_MODE: u32 = 20;
const DWMWA_WINDOW_CORNER_PREFERENCE: u32 = 33;
const DWMWA_BORDER_COLOR: u32 = 34;
const DWMWA_CAPTION_COLOR: u32 = 35;
const DWMWA_TEXT_COLOR: u32 = 36;

const WIN11_MIN_BUILD: u32 = 22000;
/// `E_INVALIDARG` (`0x80070057`) returned on pre-Win11 or unsupported window styles.
const E_INVALIDARG_HR: i32 = 0x8007_0057u32 as i32;
/// `DWM_E_COMPOSITIONDISABLED` (`0x80263001`) returned when DWM composition is off.
const DWM_E_COMPOSITIONDISABLED_HR: i32 = 0x8026_3001u32 as i32;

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

/// Pure eligibility check for Windows 11 DWM attributes `33..=36`: requires build `>= 22000`
/// and a non-child (`WS_CHILD == 0`) top-level window.
#[inline]
pub const fn can_apply_win11_dwm_attr(build: u32, window_style: u32) -> bool {
    build >= WIN11_MIN_BUILD && (window_style & WS_CHILD) == 0
}

/// Pure classifier for `DwmSetWindowAttribute` HRESULTs that should be ignored gracefully.
#[inline]
pub const fn is_benign_dwm_hr(hr: i32) -> bool {
    hr >= 0 || hr == E_INVALIDARG_HR || hr == DWM_E_COMPOSITIONDISABLED_HR
}

fn set_win11_u32_attr(hwnd: HWND, attr: u32, value: u32) {
    if hwnd.is_null() {
        return;
    }
    let style = unsafe { GetWindowLongW(hwnd, GWL_STYLE) } as u32;
    if !can_apply_win11_dwm_attr(crate::windows_build(), style) {
        return;
    }
    let hr = unsafe {
        DwmSetWindowAttribute(hwnd, attr, (&raw const value).cast(), size_of::<u32>() as u32)
    };
    let _ = is_benign_dwm_hr(hr);
}

/// Sets `DWMWA_WINDOW_CORNER_PREFERENCE` (33) on top-level windows on Windows 11 (`>= 22000`).
pub fn set_window_corner_preference(hwnd: HWND, pref: u32) {
    set_win11_u32_attr(hwnd, DWMWA_WINDOW_CORNER_PREFERENCE, pref);
}

/// Sets `DWMWA_BORDER_COLOR` (34) on top-level windows on Windows 11 (`>= 22000`).
pub fn set_window_border_color(hwnd: HWND, colorref: u32) {
    set_win11_u32_attr(hwnd, DWMWA_BORDER_COLOR, colorref);
}

/// Sets `DWMWA_CAPTION_COLOR` (35) on top-level windows on Windows 11 (`>= 22000`).
pub fn set_window_caption_color(hwnd: HWND, colorref: u32) {
    set_win11_u32_attr(hwnd, DWMWA_CAPTION_COLOR, colorref);
}

/// Sets `DWMWA_TEXT_COLOR` (36) on top-level windows on Windows 11 (`>= 22000`).
pub fn set_window_text_color(hwnd: HWND, colorref: u32) {
    set_win11_u32_attr(hwnd, DWMWA_TEXT_COLOR, colorref);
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

    #[test]
    fn win11_dwm_attr_guards_build_child_style_and_benign_hresults() {
        assert!(!can_apply_win11_dwm_attr(19045, 0));
        assert!(can_apply_win11_dwm_attr(22000, 0));
        assert!(!can_apply_win11_dwm_attr(22621, WS_CHILD));
        assert!(is_benign_dwm_hr(0));
        assert!(is_benign_dwm_hr(E_INVALIDARG_HR));
        assert!(is_benign_dwm_hr(DWM_E_COMPOSITIONDISABLED_HR));
        assert!(!is_benign_dwm_hr(0x8000_4005u32 as i32));
    }
}
