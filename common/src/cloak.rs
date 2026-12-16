//! DWM cloak: a cloaked window stays composed off-screen, so its next frame is already warm.
//! "Paint the frame, then uncloak" shows a fully drawn window with no first-paint jank.
#![allow(unsafe_op_in_unsafe_fn)]
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::Graphics::Dwm::{DWMWA_CLOAK, DwmSetWindowAttribute};

/// Cloaks (`on`) or uncloaks a window. Fails silently on windows DWM does not manage.
pub fn set_cloak(hwnd: isize, on: bool) -> bool {
    let v = on as i32;
    unsafe {
        DwmSetWindowAttribute(
            hwnd as HWND,
            DWMWA_CLOAK as u32,
            &v as *const _ as _,
            size_of::<i32>() as u32,
        ) == 0
    }
}
