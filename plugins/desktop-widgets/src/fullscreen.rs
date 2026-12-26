//! Fullscreen detection: a true Direct3D fullscreen app / presentation mode, or a foreground window that covers its
//! whole monitor (maximized desktop windows like Progman/WorkerW/desktop shells are not counted).

use std::mem::size_of;
use windows_sys::Win32::Foundation::{HWND, RECT};
use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST};
use windows_sys::Win32::UI::Shell::{
    SHQueryUserNotificationState, QUERY_USER_NOTIFICATION_STATE, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN,
};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

fn class_is_shell(h: HWND) -> bool {
    let mut buf = [0u16; 64];
    let n = unsafe { GetClassNameW(h, buf.as_mut_ptr(), buf.len() as i32) };
    if n <= 0 {
        return false;
    }
    let s = String::from_utf16_lossy(&buf[..n as usize]);
    ["Progman", "WorkerW", "Shell_TrayWnd", "Shell_TrayNotify", "WinRustSettings", "WinRustDesktopWidget", "WinRustWidgetsHost"]
        .iter()
        .any(|c| s.eq_ignore_ascii_case(c))
}

fn covers_monitor(fg: HWND) -> bool {
    unsafe {
        if fg.is_null() || IsWindowVisible(fg) == 0 || IsIconic(fg) != 0 || class_is_shell(fg) {
            return false;
        }
        let mut r: RECT = std::mem::zeroed();
        if GetWindowRect(fg, &mut r) == 0 {
            return false;
        }
        let mon = MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST);
        if mon.is_null() {
            return false;
        }
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(mon, &mut mi) == 0 {
            return false;
        }
        let m = mi.rcMonitor;
        let tol = 2;
        r.left <= m.left + tol && r.top <= m.top + tol && r.right >= m.right - tol && r.bottom >= m.bottom - tol
    }
}

pub fn active() -> bool {
    let mut q: QUERY_USER_NOTIFICATION_STATE = 0;
    let hr = unsafe { SHQueryUserNotificationState(&mut q) };
    let presentation = hr >= 0 && matches!(q, QUNS_RUNNING_D3D_FULL_SCREEN | QUNS_PRESENTATION_MODE);
    presentation || covers_monitor(unsafe { GetForegroundWindow() })
}
