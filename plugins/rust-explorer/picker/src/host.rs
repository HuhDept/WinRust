//! What the picker needs from a program that has not prepared for it: visual styles, per-monitor scaling, GDI+, COM.
use super::*;
use std::sync::Once;
use windows_sys::{core::{s, w}, Win32::{System::{ApplicationInstallationAndServicing::*, Com::*, LibraryLoader::GetProcAddress}, UI::HiDpi::*}};

/// While it lives the thread makes windows that know each monitor's scale (wintools and the task manager know only one), and
/// has COM, for the names screen readers get.
pub(crate) struct Host { dpi: DPI_AWARENESS_CONTEXT, com: bool }

/// SetThreadDpiAwarenessContext came with Windows 10 1607; the host tools still support earlier builds, so it is no load-time import.
unsafe fn set_dpi_context(context: DPI_AWARENESS_CONTEXT) -> DPI_AWARENESS_CONTEXT {
    match GetProcAddress(GetModuleHandleW(w!("user32.dll")), s!("SetThreadDpiAwarenessContext")) {
        Some(f) => std::mem::transmute::<unsafe extern "system" fn() -> isize, unsafe extern "system" fn(DPI_AWARENESS_CONTEXT) -> DPI_AWARENESS_CONTEXT>(f)(context),
        None => null_mut(),
    }
}

impl Host {
    pub(crate) unsafe fn enter() -> Self {
        static GDIPLUS: Once = Once::new(); // never shut down: `paint::fill` keeps a brush
        GDIPLUS.call_once(winrust_common::paint::gdiplus_start);
        Self { dpi: set_dpi_context(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2), com: CoInitializeEx(null(), COINIT_APARTMENTTHREADED as u32) >= 0 }
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        unsafe {
            if self.com { CoUninitialize(); }
            if !self.dpi.is_null() { set_dpi_context(self.dpi); }
        }
    }
}

// GetDpiForWindow first shipped in Windows 10 1607, too.
pub(crate) unsafe fn dpi(h: HWND) -> i32 {
    if let Some(f) = GetProcAddress(GetModuleHandleW(w!("user32.dll")), s!("GetDpiForWindow")) {
        let dpi = std::mem::transmute::<unsafe extern "system" fn() -> isize, unsafe extern "system" fn(HWND) -> u32>(f)(h);
        if dpi != 0 { return dpi as i32; }
    }
    let dc = GetDC(null_mut());
    let dpi = GetDeviceCaps(dc, LOGPIXELSX as i32);
    ReleaseDC(null_mut(), dc);
    dpi.max(96)
}

/// While it lives new controls are those of comctl32 version 6. The bar and WinRust Settings have no manifest that asks for
/// it, and version 5 has no dark theme, no double buffering and no cue in an empty field. shell32's own manifest does ask.
/// Only for making the controls: the host's windows made later are not ours to change.
pub(crate) struct Controls6 { context: HANDLE, cookie: usize }

impl Controls6 {
    pub(crate) unsafe fn enter() -> Self {
        let source = winrust_common::load_system_dll("shell32.dll");
        // ACTCTX_FLAG_RESOURCE_NAME_VALID, ACTCTX_FLAG_HMODULE_VALID; 124 = shell32's manifest for Common Controls 6
        let info = ACTCTXW { cbSize: size_of::<ACTCTXW>() as u32, dwFlags: 0x8|0x80, lpResourceName: 124 as *const u16, hModule: source, ..std::mem::zeroed() };
        let mut it = Self { context: if source.is_null() { INVALID_HANDLE_VALUE } else { CreateActCtxW(&info) }, cookie: 0 };
        if it.context != INVALID_HANDLE_VALUE && ActivateActCtx(it.context, &mut it.cookie) == 0 {
            ReleaseActCtx(it.context);
            it.context = INVALID_HANDLE_VALUE;
        }
        it
    }
}

impl Drop for Controls6 {
    fn drop(&mut self) {
        if self.context == INVALID_HANDLE_VALUE { return; }
        unsafe {
            DeactivateActCtx(0, self.cookie);
            ReleaseActCtx(self.context);
        }
    }
}
