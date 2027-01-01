//! Per-monitor DPI helpers shared by the WinRust programs that draw their own windows (awareness setup; scale system metrics with `GetSystemMetricsForDpi`).

/// Makes the calling process per-monitor DPI aware (V2): Windows then sends `WM_DPICHANGED` when the display scale
/// changes and does not bitmap-stretch the windows. Call it before any window is created.
pub fn per_monitor_aware_v2() -> bool {
    unsafe {
        // if the V2 context cannot be set (old Windows, or awareness was already fixed), fall back to the legacy
        // system-aware call rather than leaving the process completely DPI-unaware and bitmap-stretched
        windows_sys::Win32::UI::HiDpi::SetProcessDpiAwarenessContext(windows_sys::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) != 0
            || windows_sys::Win32::UI::WindowsAndMessaging::SetProcessDPIAware() != 0
    }
}

/// Converts a raw DPI value to a display scale factor, clamped to `[0.5, 10.0]` (`48..=960` DPI).
pub fn scale_from_dpi(dpi: u32) -> f32 {
    dpi.clamp(48, 960) as f32 / 96.0
}

/// Effective scale factor for `mon` (or the primary monitor when `mon` is null).
pub fn monitor_scale(mon: windows_sys::Win32::Graphics::Gdi::HMONITOR) -> f32 {
    use windows_sys::Win32::{
        Foundation::POINT,
        Graphics::Gdi::{GetDC, GetDeviceCaps, LOGPIXELSX, MONITOR_DEFAULTTOPRIMARY, MonitorFromPoint, ReleaseDC},
        UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI},
    };
    unsafe {
        let target = if mon.is_null() {
            MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY)
        } else {
            mon
        };
        if !target.is_null() {
            let (mut dx, mut dy) = (0u32, 0u32);
            if GetDpiForMonitor(target, MDT_EFFECTIVE_DPI, &mut dx, &mut dy) == 0 && dx > 0 {
                return scale_from_dpi(dx);
            }
        }
        let dc = GetDC(std::ptr::null_mut());
        if dc.is_null() {
            return 1.0;
        }
        let dpi = GetDeviceCaps(dc, LOGPIXELSX as i32);
        ReleaseDC(std::ptr::null_mut(), dc);
        scale_from_dpi(dpi.max(0) as u32)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scale_from_dpi_clamps_and_keeps_fractional_scales() {
        assert_eq!(scale_from_dpi(96), 1.0);
        assert_eq!(scale_from_dpi(120), 1.25);
        assert_eq!(scale_from_dpi(168), 1.75);
        assert_eq!(scale_from_dpi(264), 2.75);
        assert_eq!(scale_from_dpi(0), 0.5);
        assert_eq!(scale_from_dpi(2000), 10.0);
    }
}
