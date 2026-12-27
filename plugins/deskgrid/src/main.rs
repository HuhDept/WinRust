//! DeskGrid — Native Rust macOS-style Liquid Glass Desktop Widgets for Windows 11 & WinRust Oxid.
#![windows_subsystem = "windows"]

mod app;
mod config;
mod desktop_menu;
mod draw;
mod drop_preview;
mod gallery_win;
mod gdi;
mod gfx;
mod glass;
mod glass_math;
mod grid;
mod json;
mod telemetry;
mod theme;
mod tray;
mod wallpaper;
mod weather_api;
mod widget_win;

use app::App;
use gdi::wide;
use std::ptr::{null, null_mut};
use theme::DeskTheme;
use tray::{TrayCmd, WM_TOGGLE_EDIT, WM_TRAY, add_tray_icon, remove_tray_icon, show_tray_menu};
use windows_sys::Win32::Foundation::*;
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::System::Threading::{
    CreateEventW, CreateMutexW, EVENT_MODIFY_STATE, INFINITE, OpenEventW, SetEvent, WaitForSingleObject,
};
use windows_sys::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetProcessDpiAwarenessContext};
use windows_sys::Win32::UI::WindowsAndMessaging::*;

const TIMER_TICK: usize = 1;

fn main() {
    unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) };

    let args: Vec<String> = std::env::args().skip(1).collect();
    let want_edit = args.iter().any(|a| a.eq_ignore_ascii_case("--edit"));
    let reset = args.iter().any(|a| a.eq_ignore_ascii_case("--reset"));
    if args.iter().any(|a| a.eq_ignore_ascii_case("--install-menu")) {
        desktop_menu::install_desktop_menu();
        desktop_menu::set_startup_enabled(true);
        return;
    }
    if args.iter().any(|a| a.eq_ignore_ascii_case("--uninstall")) {
        desktop_menu::remove_desktop_menu();
        desktop_menu::set_startup_enabled(false);
        return;
    }

    if let Some(pos) = args.iter().position(|a| a.eq_ignore_ascii_case("--shot")) {
        if let Some(out_dir) = args.get(pos + 1) {
            render_shots(out_dir);
            return;
        }
    }

    let mutex_name = wide(r"Local\DeskGrid_SingleInstance_v1");
    let event_name = wide(r"Local\DeskGrid_ToggleEditMode_v1");
    let mutex = unsafe { CreateMutexW(null(), 1, mutex_name.as_ptr()) };
    if unsafe { GetLastError() } == ERROR_ALREADY_EXISTS {
        unsafe {
            let ev = OpenEventW(EVENT_MODIFY_STATE, 0, event_name.as_ptr());
            if !ev.is_null() {
                SetEvent(ev);
                CloseHandle(ev);
            }
            if !mutex.is_null() { CloseHandle(mutex); }
        }
        return;
    }

    desktop_menu::install_desktop_menu();
    gdi::ensure_gdip();
    let _ = wallpaper::current_pyramid();

    let host_hwnd = create_host_window();
    let mut app = App::new(reset);
    add_tray_icon(host_hwnd);

    let ev_handle = unsafe { CreateEventW(null(), 0, 0, event_name.as_ptr()) };
    let host_raw = host_hwnd as usize;
    let ev_raw = ev_handle as usize;
    std::thread::spawn(move || {
        if ev_raw != 0 {
            while unsafe { WaitForSingleObject(ev_raw as HANDLE, INFINITE) } == 0 {
                unsafe { PostMessageW(host_raw as HWND, WM_TOGGLE_EDIT, 0, 0) };
            }
        }
    });

    if want_edit {
        app.set_edit_mode(true);
    }

    unsafe {
        SetWindowLongPtrW(host_hwnd, GWLP_USERDATA, (&mut *app as *mut App) as isize);
        SetTimer(host_hwnd, TIMER_TICK, 1000, None);
        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
            app.process_events();
        }
        remove_tray_icon(host_hwnd);
        if !ev_handle.is_null() { CloseHandle(ev_handle); }
        if !mutex.is_null() { CloseHandle(mutex); }
    }
}

fn render_shots(dir: &str) {
    gdi::ensure_gdip();
    let dir_p = std::path::Path::new(dir);
    let _ = std::fs::create_dir_all(dir_p);
    let pyr = wallpaper::current_pyramid();
    let th = DeskTheme::load_from_oxid();
    let cfg = config::DeskGridConfig::create_default();
    let mut tel = telemetry::TelemetryService::new();
    tel.request_weather(&cfg.default_city, true);
    std::thread::sleep(std::time::Duration::from_secs(2));
    let snap = tel.sample(&cfg.default_city);
    let focus = draw::FocusTimer::default();
    let dpi = grid::system_dpi_scale();
    for (i, inst) in cfg.widgets.iter().enumerate() {
        let (w, h) = inst.size.dimensions();
        let (pw, ph) = ((w * dpi).round() as i32, (h * dpi).round() as i32);
        if let Some(mut c) = gdi::DibCanvas::new(pw, ph) {
            glass::render_glass(&pyr, &glass::GlassParams {
                logical_x: inst.x, logical_y: inst.y, logical_w: w, logical_h: h,
                dpi, theme: &th, is_panel: false, color_tint: draw::card_glass_tint(inst, &th, &snap), edit_highlight: false,
            }, pw as usize, ph as usize, c.bytes_mut());
            let mut hits = Vec::new();
            c.paint_gdip(|g| draw::paint_widget(g, inst, &cfg, &th, &snap, &focus, pw as f32, ph as f32, dpi as f32, false, &mut hits));
            c.save_bmp(&dir_p.join(format!("w{i}_{}_{}_{}.bmp", inst.kind, (inst.x * dpi).round() as i32, (inst.y * dpi).round() as i32)));
        }
    }
}

fn create_host_window() -> HWND {
    unsafe {
        let cls = wide("DeskGridHostWnd");
        let wc = WNDCLASSW {
            style: 0,
            lpfnWndProc: Some(host_proc),
            cbClsExtra: 0, cbWndExtra: 0,
            hInstance: GetModuleHandleW(null()),
            hIcon: null_mut(),
            hCursor: null_mut(),
            hbrBackground: null_mut(),
            lpszMenuName: null(),
            lpszClassName: cls.as_ptr(),
        };
        RegisterClassW(&wc);
        CreateWindowExW(0, cls.as_ptr(), null(), 0, 0, 0, 0, 0, HWND_MESSAGE, null_mut(), GetModuleHandleW(null()), null())
    }
}

unsafe extern "system" fn host_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    let ptr = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut App;
    if ptr.is_null() {
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }
    let app = unsafe { &mut *ptr };
    match msg {
        WM_TIMER if wparam == TIMER_TICK => { app.on_tick(); 0 }
        WM_TOGGLE_EDIT => {
            if app.hidden_all { app.toggle_hide_all(); }
            app.set_edit_mode(!app.edit_mode);
            0
        }
        WM_TRAY => {
            let ev = (lparam & 0xFFFF) as u32;
            if ev == WM_LBUTTONDBLCLK {
                app.set_edit_mode(!app.edit_mode);
            } else if ev == WM_RBUTTONUP {
                if let Some(cmd) = show_tray_menu(hwnd) {
                    match cmd {
                        TrayCmd::Edit => app.set_edit_mode(true),
                        TrayCmd::Align => app.align_all(),
                        TrayCmd::Hide => app.toggle_hide_all(),
                        TrayCmd::Sync => { app.theme = DeskTheme::load_from_oxid(); app.render_all(); }
                        TrayCmd::Quit => unsafe { PostQuitMessage(0) },
                    }
                }
            }
            0
        }
        _ => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}
