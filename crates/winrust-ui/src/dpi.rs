//! Logical/physical pixels and Per-Monitor V2 DPI awareness.
//!
//! Every widget rect lives in logical pixels; conversion happens exactly once, at the GDI
//! boundary. `DpiScale` is fetched per window (`GetDpiForWindow`) or per point
//! (`MonitorFromPoint` + `GetDpiForMonitor`), never cached across a `WM_DPICHANGED`.

/// A logical pixel: 1/96 inch, resolution independent.
#[derive(Clone, Copy, PartialEq, Debug, Default, PartialOrd)]
pub struct LogicalPx(pub f32);

/// A device pixel on the current monitor.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default, PartialOrd, Ord)]
pub struct PhysicalPx(pub i32);

impl LogicalPx {
    pub const fn zero() -> Self {
        LogicalPx(0.0)
    }
    pub fn round_to_physical(self, scale: DpiScale) -> PhysicalPx {
        scale.to_physical(self)
    }
}

impl PhysicalPx {
    pub const fn zero() -> Self {
        PhysicalPx(0)
    }
}

impl std::ops::Add for LogicalPx {
    type Output = LogicalPx;
    fn add(self, o: LogicalPx) -> LogicalPx {
        LogicalPx(self.0 + o.0)
    }
}
impl std::ops::Sub for LogicalPx {
    type Output = LogicalPx;
    fn sub(self, o: LogicalPx) -> LogicalPx {
        LogicalPx(self.0 - o.0)
    }
}
impl std::ops::Add for PhysicalPx {
    type Output = PhysicalPx;
    fn add(self, o: PhysicalPx) -> PhysicalPx {
        PhysicalPx(self.0 + o.0)
    }
}
impl std::ops::Sub for PhysicalPx {
    type Output = PhysicalPx;
    fn sub(self, o: PhysicalPx) -> PhysicalPx {
        PhysicalPx(self.0 - o.0)
    }
}

/// An axis-aligned rectangle in logical pixels (position + size).
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub struct LogicalRect {
    pub x: LogicalPx,
    pub y: LogicalPx,
    pub w: LogicalPx,
    pub h: LogicalPx,
}

impl LogicalRect {
    pub const fn new(x: f32, y: f32, w: f32, h: f32) -> Self {
        LogicalRect {
            x: LogicalPx(x),
            y: LogicalPx(y),
            w: LogicalPx(w),
            h: LogicalPx(h),
        }
    }
    pub fn right(&self) -> LogicalPx {
        self.x + self.w
    }
    pub fn bottom(&self) -> LogicalPx {
        self.y + self.h
    }
    /// Hit testing straight in device pixels (the mouse arrives in those).
    pub fn contains_physical(&self, p: crate::widgets::PtP, scale: DpiScale) -> bool {
        let l = self.to_physical(scale);
        p.x >= l.left && p.x < l.right && p.y >= l.top && p.y < l.bottom
    }
    /// The device rectangle, ready for GDI.
    pub fn to_physical(&self, scale: DpiScale) -> crate::widgets::RectP {
        let x = scale.to_physical(self.x).0;
        let y = scale.to_physical(self.y).0;
        crate::widgets::RectP {
            left: x,
            top: y,
            right: x + scale.to_physical(self.w).0,
            bottom: y + scale.to_physical(self.h).0,
        }
    }
}

/// The DPI of one monitor/window: 96 means 100%.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct DpiScale {
    pub dpi: u32,
}

impl DpiScale {
    /// 96 DPI (100%): the fallback when no window or monitor answers yet, and the value under
    /// every host (non-Windows) test.
    pub const STANDARD: DpiScale = DpiScale { dpi: 96 };

    pub const fn new(dpi: u32) -> Self {
        DpiScale { dpi }
    }
    pub fn factor(&self) -> f32 {
        self.dpi as f32 / 96.0
    }
    pub fn to_physical(&self, v: LogicalPx) -> PhysicalPx {
        PhysicalPx((v.0 * self.factor()).round() as i32)
    }
    pub fn to_logical(&self, v: PhysicalPx) -> LogicalPx {
        LogicalPx(v.0 as f32 / self.factor())
    }

    /// The scale of the window's monitor. Without a window falls back to 100%.
    #[cfg(windows)]
    pub fn for_window(hwnd: windows_sys::Win32::Foundation::HWND) -> DpiScale {
        unsafe {
            let dpi = windows_sys::Win32::UI::HiDpi::GetDpiForWindow(hwnd);
            if dpi > 0 {
                DpiScale { dpi }
            } else {
                DpiScale::STANDARD
            }
        }
    }

    /// The scale of the monitor containing a physical point.
    #[cfg(windows)]
    pub fn for_point(p: crate::widgets::PtP) -> DpiScale {
        use windows_sys::Win32::Graphics::Gdi::{MONITOR_DEFAULTTONEAREST, MonitorFromPoint};
        use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
        let pt = windows_sys::Win32::Foundation::POINT { x: p.x, y: p.y };
        unsafe {
            let mon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
            if mon.is_null() {
                return DpiScale::STANDARD;
            }
            let mut dpi: u32 = 0;
            let mut dpiy: u32 = 0;
            if GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dpi, &mut dpiy) == 0 && dpi > 0 {
                DpiScale { dpi }
            } else {
                DpiScale::STANDARD
            }
        }
    }
}

/// Mark the process Per-Monitor V2 aware. Returns `true` when V2 was accepted; older systems
/// fall back to Per-Monitor v1 and then to system aware, as the OS allows.
#[cfg(windows)]
pub fn init_process_dpi_awareness() -> bool {
    use windows_sys::Win32::UI::HiDpi::{
        DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, PROCESS_PER_MONITOR_DPI_AWARE,
        SetProcessDpiAwareness, SetProcessDpiAwarenessContext,
    };
    unsafe {
        if SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) != 0 {
            return true;
        }
        SetProcessDpiAwareness(PROCESS_PER_MONITOR_DPI_AWARE) == 0
            || windows_sys::Win32::UI::WindowsAndMessaging::SetProcessDPIAware() != 0
    }
}

#[cfg(not(windows))]
pub fn init_process_dpi_awareness() -> bool {
    false
}

/// What `WM_DPICHANGED` carries: the new scale and the OS-suggested new client rectangle.
#[cfg(windows)]
pub fn handle_wm_dpichanged(
    wparam: windows_sys::Win32::Foundation::WPARAM,
    lparam: windows_sys::Win32::Foundation::LPARAM,
) -> Option<(DpiScale, crate::widgets::RectP)> {
    let dpi = (wparam & 0xFFFF) as u32;
    if dpi == 0 {
        return None;
    }
    let r = lparam as *const windows_sys::Win32::Foundation::RECT;
    if r.is_null() {
        return None;
    }
    let rect = unsafe { *r };
    Some((
        DpiScale::new(dpi),
        crate::widgets::RectP {
            left: rect.left,
            top: rect.top,
            right: rect.right,
            bottom: rect.bottom,
        },
    ))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::text;

    #[test]
    fn scale_math_round_trips() {
        let s = DpiScale::new(144);
        assert!((s.factor() - 1.5).abs() < 1e-6);
        let phys = s.to_physical(LogicalPx(10.0));
        assert_eq!(phys, PhysicalPx(15));
        let log = s.to_logical(phys);
        assert!((log.0 - 10.0).abs() < 1e-4);
        assert_eq!(
            DpiScale::STANDARD.to_physical(LogicalPx(7.5)),
            PhysicalPx(8)
        );
    }

    #[test]
    fn rect_contains_in_both_units() {
        let r = LogicalRect::new(10.0, 20.0, 100.0, 50.0);
        let s = DpiScale::new(192); // 2x
        // device (40, 60) == logical (20, 30)
        assert!(r.contains_physical(crate::widgets::PtP { x: 40, y: 60 }, s));
        assert!(!r.contains_physical(crate::widgets::PtP { x: 230, y: 60 }, s)); // right edge exclusive
        assert!(!r.contains_physical(crate::widgets::PtP { x: 40, y: 140 }, s));
        let d = r.to_physical(s);
        assert_eq!((d.left, d.top, d.right, d.bottom), (20, 40, 220, 140));
    }

    #[test]
    fn ellipsis_never_byte_slices() {
        // exercises text:: here so the whole dpi->text path stays honest about chars
        assert_eq!(text::elide_end("привет", 3), "пр…");
    }
}
