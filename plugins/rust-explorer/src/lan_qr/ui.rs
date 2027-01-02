//! Borderless resizable QR popup window lifecycle, message loop, and click actions.
#![allow(unsafe_op_in_unsafe_fn)]
use std::{mem::size_of, panic::{AssertUnwindSafe, catch_unwind}, ptr, sync::{Arc, Once}};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        HiDpi::GetDpiForWindow,
        Input::KeyboardAndMouse::{GetCapture, ReleaseCapture, SetCapture, TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent},
        WindowsAndMessaging::*,
    },
};
use winrust_common::{tr, trf};
use crate::{sh, ui as explorer_ui, w, warn, wm::{WM_QR_PENDING, WM_QR_SAVE_DONE}};
use super::{
    session::ShareSession,
    ui_layout::{Btn, MIN_H_DIP, MIN_W_DIP, QrState, SharePayload, centered_clamped_rect, hit_resize, sc_dpi},
    ui_paint::{apply_frame, paint},
};

const WM_MOUSELEAVE: u32 = 0x02A3;
const WM_DPICHANGED: u32 = 0x02E0;
const WM_DWMCOLORIZATIONCOLORCHANGED: u32 = 0x0320;
const SIZE_MINIMIZED_WP: usize = 1;
const TIMER_TOAST: usize = 2;

static QR_CLASS_REG: Once = Once::new();

/// Transfers ownership of `QrState` to `GWLP_USERDATA` inside `WM_NCCREATE` without risking double-free
/// if `CreateWindowExW` fails after `WM_NCCREATE` has already dispatched `WM_NCDESTROY`.
struct CreateParam {
    state: Option<Box<QrState>>,
}

unsafe fn set_toast(h: HWND, st: &mut QrState, msg: String) {
    st.toast = Some(msg);
    SetTimer(h, TIMER_TOAST, 1800, None);
    InvalidateRect(h, ptr::null(), 0);
}

unsafe fn handle_click(h: HWND, st: &mut QrState, btn: Btn) {
    match btn {
        Btn::Close => { DestroyWindow(h); }
        Btn::Min => { ShowWindow(h, SW_MINIMIZE); }
        Btn::Accept if st.session.start_accept_async() => { st.saving = true; InvalidateRect(h, ptr::null(), 0); }
        Btn::Reject => { st.session.reject_pending(); st.pending = st.session.pending_summary(); InvalidateRect(h, ptr::null(), 0); }
        Btn::Nic if st.payload.nics.len() > 1 => { st.nic_idx = (st.nic_idx + 1) % st.payload.nics.len(); InvalidateRect(h, ptr::null(), 0); }
        Btn::Copy => if let Some(nic) = st.current_nic() && sh::clip_text(h, &nic.url).is_ok() { set_toast(h, st, tr!("rust_explorer.lan_qr_copied").into()); }
        Btn::Open => if let Some(nic) = st.current_nic() { winrust_common::launch::url(&nic.url); }
        _ => {}
    }
}

unsafe extern "system" fn wnd_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    catch_unwind(AssertUnwindSafe(|| wnd_proc_inner(h, m, wp, lp)))
        .unwrap_or_else(|_| DefWindowProcW(h, m, wp, lp))
}

unsafe fn wnd_proc_inner(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if m == WM_NCCREATE {
        if lp != 0 {
            let cs = &*(lp as *const CREATESTRUCTW);
            if !cs.lpCreateParams.is_null() {
                let cp = &mut *(cs.lpCreateParams as *mut CreateParam);
                if let Some(state) = cp.state.take() {
                    SetWindowLongPtrW(h, GWLP_USERDATA, Box::into_raw(state) as isize);
                }
            }
        }
        return 1;
    }
    let ptr = GetWindowLongPtrW(h, GWLP_USERDATA) as *mut QrState;
    if ptr.is_null() { return DefWindowProcW(h, m, wp, lp); }
    let st = &mut *ptr;

    match m {
        WM_NCCALCSIZE if wp != 0 => 0,
        WM_ERASEBKGND => 1,
        WM_GETMINMAXINFO if lp != 0 => {
            let mm = &mut *(lp as *mut MINMAXINFO);
            mm.ptMinTrackSize.x = sc_dpi(MIN_W_DIP, st.dpi);
            mm.ptMinTrackSize.y = sc_dpi(MIN_H_DIP, st.dpi);
            0
        }
        WM_SIZE if wp != SIZE_MINIMIZED_WP => {
            st.w = (lp & 0xFFFF) as i16 as i32;
            st.h = ((lp >> 16) & 0xFFFF) as i16 as i32;
            InvalidateRect(h, ptr::null(), 0);
            0
        }
        WM_DPICHANGED if lp != 0 => {
            st.dpi = ((wp & 0xFFFF) as u32).max(96);
            let r = &*(lp as *const RECT);
            SetWindowPos(h, ptr::null_mut(), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
            InvalidateRect(h, ptr::null(), 0);
            0
        }
        m if matches!(m, WM_SETTINGCHANGE | WM_THEMECHANGED | WM_DWMCOLORIZATIONCOLORCHANGED) || m == winrust_common::style::msg() => {
            apply_frame(h);
            InvalidateRect(h, ptr::null(), 0);
            0
        }
        WM_QR_PENDING => {
            let prev = st.pending.as_ref().map_or(0, |p| p.count);
            st.pending = st.session.pending_summary();
            if st.pending.as_ref().is_some_and(|p| p.count > prev) && GetForegroundWindow() != h {
                let fi = FLASHWINFO { cbSize: size_of::<FLASHWINFO>() as u32, hwnd: h, dwFlags: FLASHW_TRAY | FLASHW_TIMERNOFG, uCount: 3, dwTimeout: 0 };
                FlashWindowEx(&fi);
            }
            InvalidateRect(h, ptr::null(), 0);
            0
        }
        WM_QR_SAVE_DONE => {
            st.saving = false;
            st.pending = st.session.pending_summary();
            if let Some(outcome) = st.session.take_save_outcome() {
                if outcome.saved > 0 {
                    let msg = trf!("rust_explorer.lan_qr_saved_count", outcome.saved);
                    set_toast(h, st, msg);
                } else {
                    InvalidateRect(h, ptr::null(), 0);
                }
                if let Some(err) = outcome.error { warn(h, &err); }
            } else {
                InvalidateRect(h, ptr::null(), 0);
            }
            0
        }
        WM_NCHITTEST => {
            let mut pt = POINT { x: (lp & 0xFFFF) as i16 as i32, y: ((lp >> 16) & 0xFFFF) as i16 as i32 };
            ScreenToClient(h, &mut pt);
            if IsZoomed(h) == 0 && let Some(edge) = hit_resize(pt.x, pt.y, st.w, st.h, st.dpi) { return edge; }
            if st.hit_btn(pt.x, pt.y) != Btn::None { return HTCLIENT as isize; }
            HTCAPTION as isize
        }
        WM_MOUSEMOVE => {
            if !st.tracking {
                let mut tme = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
                if TrackMouseEvent(&mut tme) != 0 { st.tracking = true; }
            }
            let new_hot = st.hit_btn((lp & 0xFFFF) as i16 as i32, ((lp >> 16) & 0xFFFF) as i16 as i32);
            if new_hot != st.hot { st.hot = new_hot; InvalidateRect(h, ptr::null(), 0); }
            0
        }
        WM_MOUSELEAVE => {
            st.tracking = false;
            if st.hot != Btn::None { st.hot = Btn::None; InvalidateRect(h, ptr::null(), 0); }
            0
        }
        WM_SETCURSOR if (lp & 0xFFFF) as u32 == HTCLIENT => {
            let mut pt = POINT::default();
            GetCursorPos(&mut pt);
            ScreenToClient(h, &mut pt);
            let cur = if st.hit_btn(pt.x, pt.y) != Btn::None { IDC_HAND } else { IDC_ARROW };
            SetCursor(LoadCursorW(ptr::null_mut(), cur));
            1
        }
        WM_LBUTTONDOWN => {
            let btn = st.hit_btn((lp & 0xFFFF) as i16 as i32, ((lp >> 16) & 0xFFFF) as i16 as i32);
            if btn != Btn::None { st.pressed = btn; SetCapture(h); }
            0
        }
        WM_LBUTTONUP => {
            let pressed = std::mem::replace(&mut st.pressed, Btn::None);
            if GetCapture() == h { ReleaseCapture(); }
            if pressed != Btn::None && st.hit_btn((lp & 0xFFFF) as i16 as i32, ((lp >> 16) & 0xFFFF) as i16 as i32) == pressed {
                handle_click(h, st, pressed);
            }
            0
        }
        WM_CAPTURECHANGED => { st.pressed = Btn::None; 0 }
        WM_KEYDOWN if wp == 0x1B => { DestroyWindow(h); 0 }
        WM_TIMER if wp == TIMER_TOAST => {
            KillTimer(h, TIMER_TOAST);
            st.toast = None;
            InvalidateRect(h, ptr::null(), 0);
            0
        }
        WM_PAINT => { paint(h, st); 0 }
        WM_NCDESTROY => {
            SetWindowLongPtrW(h, GWLP_USERDATA, 0);
            let boxed = Box::from_raw(ptr);
            let session = boxed.session;
            session.attach_qr_window(0);
            let s_bg = Arc::clone(&session);
            if std::thread::Builder::new().name("rx-lan-shutdown".into()).spawn(move || s_bg.shutdown()).is_err() {
                session.shutdown();
            }
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(h, m, wp, lp),
    }
}

/// Opens the borderless resizable QR popup on its own lightweight STA UI thread.
pub(super) fn open(payload: SharePayload, session: Arc<ShareSession>) {
    let session_fail = Arc::clone(&session);
    if std::thread::Builder::new().name("rx-share-qr".into()).spawn(move || unsafe {
        let com_ok = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        explorer_ui::gdiplus_start();
        let inst = GetModuleHandleW(ptr::null());
        let cls = w("RxShareQrCard");
        QR_CLASS_REG.call_once(|| {
            let wc = WNDCLASSW {
                style: CS_HREDRAW | CS_VREDRAW,
                lpfnWndProc: Some(wnd_proc),
                hInstance: inst,
                hCursor: LoadCursorW(ptr::null_mut(), IDC_ARROW),
                lpszClassName: cls.as_ptr(),
                ..std::mem::zeroed()
            };
            RegisterClassW(&wc);
        });

        let mut pt = POINT::default();
        GetCursorPos(&mut pt);
        let mon = MonitorFromPoint(pt, MONITOR_DEFAULTTONEAREST);
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        let area = if GetMonitorInfoW(mon, &mut mi) != 0 { mi.rcWork } else { RECT { left: 0, top: 0, right: 1280, bottom: 800 } };

        let init_dpi = {
            let dc = GetDC(ptr::null_mut());
            let d = GetDeviceCaps(dc, LOGPIXELSX as i32).max(96) as u32;
            ReleaseDC(ptr::null_mut(), dc);
            d
        };
        let (x, y, win_w, win_h) = centered_clamped_rect(area, init_dpi);

        let title_bar = format!("WinRust - {}", payload.title);
        let session_attach = Arc::clone(&session);
        let mut create = CreateParam {
            state: Some(Box::new(QrState {
                payload, session, pending: None, toast: None, saving: false,
                nic_idx: 0, dpi: init_dpi, w: win_w, h: win_h, hot: Btn::None, pressed: Btn::None, tracking: false,
            })),
        };
        let hwnd = CreateWindowExW(
            WS_EX_APPWINDOW, cls.as_ptr(), w(&title_bar).as_ptr(),
            WS_POPUP | WS_THICKFRAME | WS_MINIMIZEBOX | WS_CLIPCHILDREN,
            x, y, win_w, win_h, ptr::null_mut(), ptr::null_mut(), inst, &mut create as *mut CreateParam as _,
        );
        if hwnd.is_null() {
            // `create.state` drops automatically only if WM_NCCREATE did not claim it; zero double-free
            session_attach.shutdown();
            if com_ok { CoUninitialize(); }
            return;
        }
        session_attach.attach_qr_window(hwnd as isize);
        let raw = GetWindowLongPtrW(hwnd, GWLP_USERDATA) as *mut QrState;
        if !raw.is_null() {
            let st = &mut *raw;
            st.pending = session_attach.pending_summary();
            let actual_dpi = GetDpiForWindow(hwnd);
            if actual_dpi >= 96 && actual_dpi != init_dpi {
                st.dpi = actual_dpi;
                let (nx, ny, nw, nh) = centered_clamped_rect(area, actual_dpi);
                SetWindowPos(hwnd, ptr::null_mut(), nx, ny, nw, nh, SWP_NOZORDER | SWP_NOACTIVATE);
            }
        }
        apply_frame(hwnd);
        ShowWindow(hwnd, SW_SHOWNORMAL);
        SetForegroundWindow(hwnd);
        UpdateWindow(hwnd);

        let mut msg: MSG = std::mem::zeroed();
        while winrust_common::msg::next(&mut msg) {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        if com_ok { CoUninitialize(); }
    }).is_err() {
        session_fail.shutdown();
    }
}
