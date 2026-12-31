//! Active displays: stable device-path key, work area and effective DPI. Used to keep each widget on its own monitor.

use std::mem::size_of;
use windows_sys::Win32::Foundation::{LPARAM, POINT, RECT};
use windows_sys::Win32::Graphics::Gdi::{
    EnumDisplayMonitors, GetMonitorInfoW, MonitorFromPoint, HDC, HMONITOR, MONITORINFO, MONITORINFOEXW, MONITOR_DEFAULTTONEAREST,
};
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};

#[derive(Clone)]
pub struct Monitor {
    pub key: String,
    pub work: RECT,
    pub dpi: i32,
    pub primary: bool,
}

fn key_of(mi: &MONITORINFOEXW) -> String {
    if let Some(k) = winrust_common::bar_displays::monitor_key(&mi.szDevice) {
        return k;
    }
    let n = mi.szDevice.iter().position(|&c| c == 0).unwrap_or(mi.szDevice.len());
    String::from_utf16_lossy(&mi.szDevice[..n])
}

fn info(hmon: HMONITOR) -> Option<Monitor> {
    if hmon.is_null() {
        return None;
    }
    unsafe {
        let mut mi: MONITORINFOEXW = std::mem::zeroed();
        mi.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if GetMonitorInfoW(hmon, &mut mi as *mut MONITORINFOEXW as *mut MONITORINFO) == 0 {
            return None;
        }
        let (mut dx, mut dy) = (96u32, 96u32);
        let hr = GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        let dpi = if hr >= 0 && dx > 0 { dx as i32 } else { 96 };
        Some(Monitor {
            key: key_of(&mi),
            work: mi.monitorInfo.rcWork,
            dpi,
            primary: mi.monitorInfo.dwFlags & 1 != 0,
        })
    }
}

pub fn all() -> Vec<Monitor> {
    unsafe extern "system" fn each(m: HMONITOR, _: HDC, _: *mut RECT, out: LPARAM) -> i32 {
        if let Some(item) = info(m) {
            unsafe { (*(out as *mut Vec<Monitor>)).push(item) };
        }
        1
    }
    let mut v: Vec<Monitor> = Vec::new();
    unsafe { EnumDisplayMonitors(std::ptr::null_mut(), std::ptr::null(), Some(each), &mut v as *mut _ as LPARAM) };
    v
}

/// The monitor matching a saved device key, or the primary one when the key is missing or disconnected.
pub fn target<'a>(all: &'a [Monitor], key: &str) -> Option<&'a Monitor> {
    if !key.is_empty() {
        if let Some(m) = all.iter().find(|m| m.key.eq_ignore_ascii_case(key)) {
            return Some(m);
        }
    }
    all.iter().find(|m| m.primary).or_else(|| all.first())
}

pub fn at_point(x: i32, y: i32) -> Option<Monitor> {
    let h = unsafe { MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST) };
    info(h)
}

/// The primary display's work area (fallback when enumeration returns nothing).
pub fn primary_fallback() -> Monitor {
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetSystemMetrics, SystemParametersInfoW, SM_CXSCREEN, SM_CYSCREEN, SPI_GETWORKAREA};
    let mut r: RECT = unsafe { std::mem::zeroed() };
    let ok = unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut r as *mut RECT).cast(), 0) };
    if ok == 0 || r.right <= r.left || r.bottom <= r.top {
        let (w, h) = unsafe { (GetSystemMetrics(SM_CXSCREEN), GetSystemMetrics(SM_CYSCREEN)) };
        r = RECT { left: 0, top: 0, right: if w > 0 { w } else { 1920 }, bottom: if h > 0 { h } else { 1080 } };
    }
    Monitor { key: String::new(), work: r, dpi: 96, primary: true }
}
