//! desktop-widgets: lightweight native desktop widgets (clock, weather, system/storage/battery, media, calendar).
//! One layered top-level window per widget, drawn with GDI+ shapes and DirectWrite text into premultiplied DIBs.

#![windows_subsystem = "windows"]

mod app;
mod app_picker;
mod boost_dialog;
mod canvas;
mod chrome;
mod geom;
mod fullscreen;
mod gfx;
mod host;
mod icons;
mod menu;
mod monitors;
mod notes_editor;
mod paint;
mod providers;
mod text;
mod theme;
mod widget_ops;
mod window;
mod zorder;
mod winproc;

use std::ptr::null;
use windows_sys::Win32::Foundation::{CloseHandle, GetLastError, ERROR_ALREADY_EXISTS};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::CreateMutexW;
use windows_sys::Win32::UI::HiDpi::{SetProcessDpiAwarenessContext, DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2};
use windows_sys::Win32::UI::WindowsAndMessaging::{DispatchMessageW, TranslateMessage, MSG};

fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn main() {
    winrust_common::crash::log_panics("desktop-widgets");
    unsafe {
        // one instance per desktop session; a second launch simply returns
        let name = wide(r"Local\WinRustDesktopWidgets");
        let mutex = CreateMutexW(null(), 0, name.as_ptr());
        if GetLastError() == ERROR_ALREADY_EXISTS {
            if !mutex.is_null() {
                CloseHandle(mutex);
            }
            return;
        }
        SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
        gfx::start();
        let hinst = GetModuleHandleW(null());
        if !window::register(hinst) || !host::register(hinst) || !host::start(hinst) {
            return;
        }
        let mut msg: MSG = std::mem::zeroed();
        while winrust_common::msg::next(&mut msg) {
            let fg = windows_sys::Win32::UI::WindowsAndMessaging::GetForegroundWindow();
            let mut pid = 0u32;
            let tid = windows_sys::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId(fg, &mut pid);
            let ours = !fg.is_null() && tid == windows_sys::Win32::System::Threading::GetCurrentThreadId();
            if !ours || windows_sys::Win32::UI::WindowsAndMessaging::IsDialogMessageW(fg, &msg) == 0 {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
        if !mutex.is_null() {
            CloseHandle(mutex);
        }
    }
}
