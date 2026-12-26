//! Desktop-layer z-order: widgets must sit just above the topmost visible desktop window (Progman / rs-desktop /
//! WorkerW wallpaper) and below every normal application window. Never at the absolute bottom: Progman would cover them.

use std::ptr::null_mut;
use windows_sys::Win32::Foundation::{HWND, LPARAM};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

fn is_desktop_class(h: HWND) -> bool {
    let mut buf = [0u16; 32];
    let n = unsafe { GetClassNameW(h, buf.as_mut_ptr(), buf.len() as i32) };
    if n <= 0 {
        return false;
    }
    let s = String::from_utf16_lossy(&buf[..n as usize]);
    s.eq_ignore_ascii_case("Progman") || s.eq_ignore_ascii_case("WorkerW")
}

/// Topmost visible desktop-layer window in z-order (EnumWindows goes from top to bottom).
fn desktop_top() -> HWND {
    unsafe extern "system" fn each(h: HWND, lp: LPARAM) -> i32 {
        unsafe {
            let out = &mut *(lp as *mut HWND);
            if IsWindowVisible(h) != 0 && is_desktop_class(h) {
                *out = h;
                return 0;
            }
            1
        }
    }
    let mut found: HWND = null_mut();
    unsafe { EnumWindows(Some(each), &mut found as *mut HWND as LPARAM) };
    if !found.is_null() {
        return found;
    }
    let shell = unsafe { GetShellWindow() };
    if !shell.is_null() && unsafe { IsWindowVisible(shell) != 0 } { shell } else { null_mut() }
}

/// The `hWndInsertAfter` value for `SetWindowPos` / `WM_WINDOWPOSCHANGING` that puts `hwnd` just above the desktop.
pub fn anchor(hwnd: HWND) -> HWND {
    unsafe {
        let d = desktop_top();
        if d.is_null() {
            return HWND_BOTTOM;
        }
        let mut a = GetWindow(d, GW_HWNDPREV);
        if a == hwnd {
            a = GetWindow(hwnd, GW_HWNDPREV);
        }
        if a.is_null() { HWND_TOP } else { a }
    }
}
