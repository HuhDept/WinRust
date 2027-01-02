#![windows_subsystem = "windows"]
#![allow(unsafe_op_in_unsafe_fn)]
//! WinRust Mod Store: a standalone window to browse, install, update and remove WinRust mods. The mod runtime itself
//! lives in rs-launcher; this app writes the same `%APPDATA%\WinRust\mods` files and asks a running launcher to reload.
mod actions;
mod mod_settings;
mod modmeta;
mod signed;
mod store_input;
mod store_scroll;
mod store_win;
mod uiutil;
pub(crate) use actions::*;
pub(crate) use modmeta as script;
pub(crate) use uiutil::*;

use std::{
    cell::RefCell,
    collections::HashMap,
    fs,
    mem::{size_of, zeroed},
    ptr::{null, null_mut},
    sync::Mutex,
};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::{
        Dwm::DwmSetWindowAttribute,
        Gdi::*,
        GdiPlus::{FillModeAlternate, GdipAddPathArc, GdipClosePathFigure, GdipCreateFromHDC, GdipCreatePath, GdipCreateSolidFill, GdipDeleteBrush, GdipDeleteGraphics, GdipDeletePath, GdipFillPath, GdipSetSmoothingMode, GdiplusStartup, GdiplusStartupInput, GpBrush, GpGraphics, GpPath, GpSolidFill, SmoothingModeAntiAlias},
    },
    System::LibraryLoader::GetModuleHandleW,
    UI::{Input::KeyboardAndMouse::*, Shell::*, WindowsAndMessaging::*},
};
use winrust_common::style::{pal, style, ui_face};

/// The scale the store window was drawn at (set by main before opening).
#[derive(Default)]
pub(crate) struct St {
    pub(crate) scale: f32,
}
thread_local!(static ST: RefCell<St> = RefCell::new(St::default()));
pub(crate) fn st<R>(f: impl FnOnce(&mut St) -> R) -> R {
    ST.with(|s| f(&mut s.borrow_mut()))
}

fn main() {
    unsafe {
        // "Mod settings" of the bar: the settings window alone, or the installed mods when it is not clear whose
        let settings = winrust_common::launch::args().any(|a| a == "--settings");
        let class = wide(if settings { mod_settings::CLASS } else { "rs_store" });
        let existing = FindWindowW(class.as_ptr(), null());
        if !existing.is_null() {
            ShowWindow(existing, SW_RESTORE);
            winrust_common::fg::force(existing);
            return;
        }
        let (mut token, mut input): (usize, GdiplusStartupInput) = (0, zeroed());
        input.GdiplusVersion = 1;
        GdiplusStartup(&mut token, &input, null_mut());
        SetProcessDPIAware();
        let dc = GetDC(null_mut());
        let scale = GetDeviceCaps(dc, LOGPIXELSX as i32) as f32 / 96.0;
        ReleaseDC(null_mut(), dc);
        st(|s| s.scale = scale);
        if !settings {
            store_win::open();
        } else if !mod_settings::open_only() {
            store_win::open_installed();
        }
        let mut msg: MSG = zeroed();
        while winrust_common::msg::next(&mut msg) {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}
