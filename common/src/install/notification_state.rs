use std::mem::size_of;
use windows_sys::Win32::{
    Foundation::{HWND, POINT, RECT},
    Graphics::Gdi::{ClientToScreen, GetMonitorInfoW, MONITOR_DEFAULTTONULL, MONITORINFO, MonitorFromWindow},
    UI::{
        HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext},
        Shell::{QUNS_BUSY, QUNS_PRESENTATION_MODE, QUNS_RUNNING_D3D_FULL_SCREEN, SHQueryUserNotificationState},
        WindowsAndMessaging::{GWL_STYLE, GetClientRect, GetDesktopWindow, GetForegroundWindow, GetShellWindow, GetWindowLongW, IsIconic, IsWindowVisible, IsZoomed, WS_CAPTION, WS_THICKFRAME},
    },
};

/// Whether Windows reports a fullscreen app, busy mode, or presentation mode.
pub fn is_fullscreen_or_busy() -> bool {
    let mut state = 0;
    let result = unsafe { SHQueryUserNotificationState(&mut state) };
    result == 0 && matches!(state, QUNS_BUSY | QUNS_RUNNING_D3D_FULL_SCREEN | QUNS_PRESENTATION_MODE)
}

/// Borderless games can cover a monitor even when Windows accepts notifications.
pub fn defer_update_notification() -> bool {
    if is_fullscreen_or_busy() {
        return true;
    }
    unsafe {
        let foreground = GetForegroundWindow();
        if foreground.is_null() || foreground == GetDesktopWindow() || foreground == GetShellWindow()
            || IsWindowVisible(foreground) == 0 || IsIconic(foreground) != 0 || crate::desktop::is_desktop(foreground) {
            return false;
        }
        let previous = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let fullscreen = client_fills_monitor(foreground);
        if !previous.is_null() {
            SetThreadDpiAwarenessContext(previous);
        }
        fullscreen
    }
}

unsafe fn client_fills_monitor(window: HWND) -> bool {
    unsafe {
        let mut monitor = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        let mut client = RECT::default();
        let style = GetWindowLongW(window, GWL_STYLE) as u32;
        let framed = style & WS_CAPTION == WS_CAPTION || style & WS_THICKFRAME != 0;
        // A maximized desktop app can fill the display when the taskbar auto-hides.
        if (framed && IsZoomed(window) != 0)
            || GetMonitorInfoW(MonitorFromWindow(window, MONITOR_DEFAULTTONULL), &mut monitor) == 0
            || GetClientRect(window, &mut client) == 0 {
            return false;
        }
        let mut start = POINT { x: client.left, y: client.top };
        let mut end = POINT { x: client.right, y: client.bottom };
        if ClientToScreen(window, &mut start) == 0 || ClientToScreen(window, &mut end) == 0 {
            return false;
        }
        let screen = monitor.rcMonitor;
        start.x.min(end.x) <= screen.left && start.y <= screen.top
            && start.x.max(end.x) >= screen.right && end.y >= screen.bottom
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ptr::{null, null_mut};
    use windows_sys::Win32::{
        Graphics::Gdi::{MONITOR_DEFAULTTOPRIMARY, MonitorFromPoint},
        UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, WS_OVERLAPPEDWINDOW, WS_POPUP},
    };

    #[test]
    fn a_borderless_client_covering_a_monitor_counts_as_fullscreen() {
        // These windows are never shown or activated.
        unsafe {
            let mut monitor = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
            let primary = MonitorFromPoint(POINT::default(), MONITOR_DEFAULTTOPRIMARY);
            assert_ne!(GetMonitorInfoW(primary, &mut monitor), 0);
            let m = monitor.rcMonitor;
            let covers = |style, width, height| {
                let window = CreateWindowExW(0, windows_sys::w!("STATIC"), null(), style, m.left, m.top, width, height,
                    null_mut(), null_mut(), null_mut(), null());
                assert!(!window.is_null());
                let result = client_fills_monitor(window);
                DestroyWindow(window);
                result
            };
            let (width, height) = (m.right - m.left, m.bottom - m.top);
            assert!(covers(WS_POPUP, width, height));
            assert!(!covers(WS_POPUP, width - 1, height));
            assert!(!covers(WS_OVERLAPPEDWINDOW, width, height));
        }
    }
}
