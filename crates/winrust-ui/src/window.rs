//! A minimal, strictly RAII `WindowHandler` over the classic Win32 message loop.
//!
//! Ownership contract:
//! - `create_window` builds `Box<StateBox<H>>` and hands the raw pointer through
//!   `CREATESTRUCTW::lpCreateParams`;
//! - `WM_NCCREATE` stores it in `GWLP_USERDATA` **before** `DefWindowProcW` finishes creation;
//! - every dispatch borrows `RefCell<H>` with `try_borrow_mut()`, so a reentrant message (a
//!   modal dialog from inside paint, a timer firing from `MessageBoxW`) degrades to the default
//!   procedure instead of aliasing `&mut H` twice — the classic reentrancy UB stays impossible;
//! - `WM_DPICHANGED` is handled *before* the handler is borrowed: the OS-suggested rectangle is
//!   applied first, then the handler learns the new scale;
//! - `WM_NCDESTROY` drops the handler (`Box::from_raw`), zeroes `GWLP_USERDATA` and, for the
//!   main window, posts `WM_QUIT`.

use std::cell::RefCell;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute;
use windows_sys::Win32::Graphics::Gdi::{BeginPaint, EndPaint, HDC, PAINTSTRUCT};
use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
use windows_sys::Win32::UI::Controls::WM_MOUSELEAVE;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{
    CreateWindowExW, DefWindowProcW, DispatchMessageW, GWLP_USERDATA, GetMessageW,
    GetWindowLongPtrW, IDC_ARROW, LoadCursorW, MSG, PostQuitMessage, RegisterClassExW,
    SWP_NOZORDER, SetWindowLongPtrW, TranslateMessage, WM_CHAR, WM_COMMAND, WM_DESTROY,
    WM_DPICHANGED, WM_KEYDOWN, WM_LBUTTONDBLCLK, WM_LBUTTONDOWN, WM_LBUTTONUP, WM_MOUSEMOVE,
    WM_MOUSEWHEEL, WM_NCCREATE, WM_NCDESTROY, WM_PAINT, WM_TIMER, WNDCLASSEXW, WS_OVERLAPPEDWINDOW,
    WS_VISIBLE,
};

use crate::dpi::{DpiScale, handle_wm_dpichanged};
use crate::widgets::{MouseEv, PtP, RectP};

/// A physical mouse position plus the modifiers Win32 reported.
#[derive(Clone, Copy, Debug)]
pub struct MouseInfo {
    pub pos: PtP,
    pub ctrl: bool,
    pub shift: bool,
}

/// Everything a handler may react to. A `None` reply means "let `DefWindowProcW` answer".
pub enum WindowEvent<'a> {
    Paint {
        dc: HDC,
        ps: &'a PAINTSTRUCT,
        scale: DpiScale,
        client: RectP,
    },
    DpiChanged {
        scale: DpiScale,
        suggested: RectP,
    },
    KeyDown {
        vk: u16,
        ctrl: bool,
        shift: bool,
    },
    Char {
        unit: u16,
    },
    Mouse {
        ev: MouseEv,
        info: MouseInfo,
        scale: DpiScale,
    },
    Timer {
        id: usize,
    },
    Command {
        id: usize,
    },
    Destroy,
    Other {
        msg: u32,
        wparam: WPARAM,
        lparam: LPARAM,
    },
}

/// The application's behaviour for one window; the machinery here drives it.
pub trait WindowHandler {
    fn handle(&mut self, event: WindowEvent<'_>, hwnd: HWND) -> Option<LRESULT>;
}

struct StateBox<H: WindowHandler> {
    handler: RefCell<H>,
    main: bool,
    adopted: Arc<AtomicBool>,
}

#[inline]
fn x_from_lparam(l: LPARAM) -> i32 {
    ((l & 0xFFFF) as u16 as i16) as i32
}

#[inline]
fn y_from_lparam(l: LPARAM) -> i32 {
    (((l >> 16) & 0xFFFF) as u16 as i16) as i32
}

#[inline]
fn modifiers() -> (bool, bool) {
    unsafe {
        let ctrl = (GetKeyState(0x11) as u16) & 0x8000 != 0; // VK_CONTROL
        let shift = (GetKeyState(0x10) as u16) & 0x8000 != 0; // VK_SHIFT
        (ctrl, shift)
    }
}

unsafe extern "system" fn wndproc<H: WindowHandler>(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> LRESULT {
    // Adopt the state before anything else can look at it.
    if msg == WM_NCCREATE {
        let cs = lparam as *const windows_sys::Win32::UI::WindowsAndMessaging::CREATESTRUCTW;
        if !cs.is_null() {
            let raw = unsafe { (*cs).lpCreateParams as *mut StateBox<H> };
            if !raw.is_null() {
                unsafe {
                    (*raw).adopted.store(true, Ordering::Release);
                    SetWindowLongPtrW(hwnd, GWLP_USERDATA, raw as isize);
                }
            }
        }
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }

    if msg == WM_NCDESTROY {
        let raw = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut StateBox<H>;
        if !raw.is_null() {
            unsafe {
                SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
                let state = Box::from_raw(raw); // handler + RefCell die here, exactly once
                if state.main {
                    PostQuitMessage(0);
                }
            }
        }
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }

    let raw = unsafe { GetWindowLongPtrW(hwnd, GWLP_USERDATA) } as *mut StateBox<H>;
    if raw.is_null() {
        return unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) };
    }
    let state = unsafe { &*raw };

    // DPI first: resize with the OS-suggested rectangle BEFORE the handler is borrowed.
    if msg == WM_DPICHANGED
        && let Some((scale, suggested)) = handle_wm_dpichanged(wparam, lparam)
    {
        unsafe {
            windows_sys::Win32::UI::WindowsAndMessaging::SetWindowPos(
                hwnd,
                std::ptr::null_mut(),
                suggested.left,
                suggested.top,
                suggested.right - suggested.left,
                suggested.bottom - suggested.top,
                SWP_NOZORDER,
            );
        }
        if let Ok(mut handler) = state.handler.try_borrow_mut() {
            handler.handle(WindowEvent::DpiChanged { scale, suggested }, hwnd);
        }
        return 0;
    }

    if msg == WM_PAINT {
        let mut ps: PAINTSTRUCT = unsafe { std::mem::zeroed() };
        unsafe {
            let dc = BeginPaint(hwnd, &mut ps);
            if !dc.is_null() {
                let scale = DpiScale::for_window(hwnd);
                let client = crate::render::gdi::client_rect(hwnd);
                if let Ok(mut handler) = state.handler.try_borrow_mut() {
                    let _ = handler.handle(
                        WindowEvent::Paint {
                            dc,
                            ps: &ps,
                            scale,
                            client,
                        },
                        hwnd,
                    );
                }
                EndPaint(hwnd, &ps);
            }
        }
        return 0;
    }

    let event = build_event(hwnd, msg, wparam, lparam);
    let reply = event.and_then(|ev| {
        state
            .handler
            .try_borrow_mut()
            .ok()
            .and_then(|mut handler| handler.handle(ev, hwnd))
    });
    match reply {
        Some(lresult) => lresult,
        None => unsafe { DefWindowProcW(hwnd, msg, wparam, lparam) },
    }
}

fn build_event(
    hwnd: HWND,
    msg: u32,
    wparam: WPARAM,
    lparam: LPARAM,
) -> Option<WindowEvent<'static>> {
    let scale = DpiScale::for_window(hwnd);
    let ev = match msg {
        WM_KEYDOWN => {
            let (ctrl, shift) = modifiers();
            WindowEvent::KeyDown {
                vk: (wparam & 0xFFFF) as u16,
                ctrl,
                shift,
            }
        }
        WM_CHAR => WindowEvent::Char {
            unit: (wparam & 0xFFFF) as u16,
        },
        WM_MOUSEMOVE => {
            let (ctrl, shift) = modifiers();
            WindowEvent::Mouse {
                ev: MouseEv::Move,
                info: MouseInfo {
                    pos: PtP {
                        x: x_from_lparam(lparam),
                        y: y_from_lparam(lparam),
                    },
                    ctrl,
                    shift,
                },
                scale,
            }
        }
        WM_LBUTTONDOWN => WindowEvent::Mouse {
            ev: MouseEv::LeftDown,
            info: MouseInfo {
                pos: PtP {
                    x: x_from_lparam(lparam),
                    y: y_from_lparam(lparam),
                },
                ctrl: false,
                shift: false,
            },
            scale,
        },
        WM_LBUTTONUP => WindowEvent::Mouse {
            ev: MouseEv::LeftUp,
            info: MouseInfo {
                pos: PtP {
                    x: x_from_lparam(lparam),
                    y: y_from_lparam(lparam),
                },
                ctrl: false,
                shift: false,
            },
            scale,
        },
        WM_LBUTTONDBLCLK => WindowEvent::Mouse {
            ev: MouseEv::LeftDouble,
            info: MouseInfo {
                pos: PtP {
                    x: x_from_lparam(lparam),
                    y: y_from_lparam(lparam),
                },
                ctrl: false,
                shift: false,
            },
            scale,
        },
        WM_MOUSEWHEEL => {
            let (ctrl, shift) = modifiers();
            WindowEvent::Mouse {
                ev: MouseEv::Wheel {
                    delta: ((wparam >> 16) & 0xFFFF) as u16 as i16 as i32,
                },
                info: MouseInfo {
                    pos: PtP {
                        x: x_from_lparam(lparam),
                        y: y_from_lparam(lparam),
                    },
                    ctrl,
                    shift,
                },
                scale,
            }
        }
        WM_MOUSELEAVE => WindowEvent::Mouse {
            ev: MouseEv::Leave,
            info: MouseInfo {
                pos: PtP { x: -1, y: -1 },
                ctrl: false,
                shift: false,
            },
            scale,
        },
        WM_TIMER => WindowEvent::Timer { id: wparam },
        WM_COMMAND => WindowEvent::Command {
            id: (wparam & 0xFFFF),
        },
        WM_DESTROY => WindowEvent::Destroy,
        _ => WindowEvent::Other {
            msg,
            wparam,
            lparam,
        },
    };
    Some(ev)
}

/// Window creation parameters. Positions/sizes are device pixels; `0` size uses the system
/// default placement.
pub struct WindowConfig<'a> {
    pub class: &'a str,
    pub title: &'a str,
    pub width: i32,
    pub height: i32,
    pub x: i32,
    pub y: i32,
    /// Extra `CreateWindowExW` styles (e.g. `WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_LAYERED` for a popup).
    pub ex_style: u32,
    /// The full `WS_*` window style (`WS_OVERLAPPEDWINDOW` by default); `WS_VISIBLE` is always added.
    pub style: u32,
    /// A `true` main window posts `WM_QUIT` when destroyed.
    pub main: bool,
    /// Dark title bar (`DwmSetWindowAttribute`, ignored where unsupported).
    pub dark_titlebar: bool,
    /// Title-bar/caption colour on Windows 11 (attribute 35), when the theme asks for one.
    pub caption_color: Option<u32>,
}

impl<'a> WindowConfig<'a> {
    pub fn new(class: &'a str, title: &'a str) -> Self {
        WindowConfig {
            class,
            title,
            width: 0,
            height: 0,
            x: 0,
            y: 0,
            ex_style: 0,
            style: WS_OVERLAPPEDWINDOW,
            main: true,
            dark_titlebar: false,
            caption_color: None,
        }
    }
}

/// Register `class` once and create the window with `handler` inside.
pub fn create_window<H: WindowHandler>(cfg: WindowConfig<'_>, handler: H) -> Result<HWND, u32> {
    let class_wide = crate::text::WideStr::new(cfg.class);
    let title_wide = crate::text::WideStr::new(cfg.title);
    let hinstance = unsafe { GetModuleHandleW(std::ptr::null()) };

    // Registering the same name twice fails with ERROR_CLASS_ALREADY_EXISTS (1410): fine.
    unsafe {
        let mut wc: WNDCLASSEXW = std::mem::zeroed();
        wc.cbSize = std::mem::size_of::<WNDCLASSEXW>() as u32;
        wc.lpfnWndProc = Some(wndproc::<H>);
        wc.hInstance = hinstance;
        wc.hCursor = LoadCursorW(std::ptr::null_mut(), IDC_ARROW);
        wc.lpszClassName = class_wide.as_ptr();
        let atom = RegisterClassExW(&wc);
        if atom == 0 {
            let err = windows_sys::Win32::Foundation::GetLastError();
            if err != 1410 {
                return Err(err);
            }
        }

        let adopted = Arc::new(AtomicBool::new(false));
        let state = Box::into_raw(Box::new(StateBox {
            handler: RefCell::new(handler),
            main: cfg.main,
            adopted: adopted.clone(),
        }));

        let hwnd = CreateWindowExW(
            cfg.ex_style,
            class_wide.as_ptr(),
            title_wide.as_ptr(),
            WS_OVERLAPPEDWINDOW | WS_VISIBLE | cfg.style,
            cfg.x,
            cfg.y,
            cfg.width,
            cfg.height,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hinstance,
            state.cast::<core::ffi::c_void>(),
        );
        if hwnd.is_null() {
            // Free only when the wndproc never adopted; if it did, WM_NCDESTROY owns the box.
            if !adopted.load(Ordering::Acquire) {
                drop(Box::from_raw(state));
            }
            return Err(windows_sys::Win32::Foundation::GetLastError());
        }
        if cfg.dark_titlebar {
            DwmSetWindowAttribute(hwnd, 20, &1i32 as *const i32 as *const _, 4);
        }
        if let Some(c) = cfg.caption_color {
            DwmSetWindowAttribute(hwnd, 35, &c as *const u32 as *const _, 4);
        }
        Ok(hwnd)
    }
}

/// `GetMessageW` until `WM_QUIT`; returns the exit code the main window posted.
pub fn run_message_loop() -> i32 {
    unsafe {
        let mut msg: MSG = std::mem::zeroed();
        loop {
            let r = GetMessageW(&mut msg, std::ptr::null_mut(), 0, 0);
            if r <= 0 {
                return msg.wParam as i32;
            }
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
    }
}

/// Ask Win32 to send `WM_MOUSELEAVE` once the cursor exits `hwnd`.
pub fn track_mouse_leave(hwnd: HWND) {
    unsafe {
        let mut t = TRACKMOUSEEVENT {
            cbSize: std::mem::size_of::<TRACKMOUSEEVENT>() as u32,
            dwFlags: TME_LEAVE,
            hwndTrack: hwnd,
            dwHoverTime: 0,
        };
        TrackMouseEvent(&mut t);
    }
}

/// Repaint request.
pub fn invalidate(hwnd: HWND) {
    unsafe {
        windows_sys::Win32::Graphics::Gdi::InvalidateRect(hwnd, std::ptr::null(), 0);
    }
}

/// Fire `WM_TIMER { id }` every `ms` milliseconds (0 = cancel).
pub fn set_timer(hwnd: HWND, id: usize, ms: u32) {
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::SetTimer(hwnd, id, ms, None);
    }
}

/// Post a custom `WM_APP+n` message with no parameters (progress from a worker thread).
pub fn post_app(hwnd: HWND, msg: u32) {
    unsafe {
        windows_sys::Win32::UI::WindowsAndMessaging::PostMessageW(hwnd, msg, 0, 0);
    }
}
