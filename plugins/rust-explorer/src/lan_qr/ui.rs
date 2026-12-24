//! Borderless resizable QR popup window lifecycle, message loop, and click actions.
#![allow(unsafe_op_in_unsafe_fn)]
use std::{mem::size_of, ptr, sync::{Arc, Once}};
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx, CoUninitialize};
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    System::LibraryLoader::GetModuleHandleW,
    UI::{
        HiDpi::GetDpiForWindow,
        Input::KeyboardAndMouse::{TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent},
        Shell::ShellExecuteW,
        WindowsAndMessaging::*,
    },
};
use winrust_common::{t, tf};
use crate::{sh, w, warn};
use super::{
    session::ShareSession,
    ui_layout::{Btn, DEF_H_DIP, DEF_W_DIP, MIN_H_DIP, MIN_W_DIP, QrState, SharePayload, hit_resize, sc_dpi},
    ui_paint::{apply_frame, ensure_gdip, paint},
};

pub const WM_QR_PENDING: u32 = WM_APP + 1;
pub const WM_QR_SAVE_DONE: u32 = WM_APP + 2;
const WM_MOUSELEAVE: u32 = 0x02A3;
const WM_DPICHANGED: u32 = 0x02E0;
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

unsafe fn handle_click(h: HWND, st: &mut QrState, x: i32, y: i32) {
    match st.hit_btn(x, y) {
        Btn::Close => { DestroyWindow(h); }
        Btn::Min => { ShowWindow(h, SW_MINIMIZE); }
        Btn::Accept => {
            if st.session.start_accept_async() {
                st.saving = true;
                InvalidateRect(h, ptr::null(), 0);
            }
        }
        Btn::Reject => {
            st.session.reject_pending();
            st.pending = st.session.pending_summary();
            InvalidateRect(h, ptr::null(), 0);
        }
        Btn::Nic if st.payload.nics.len() > 1 => {
            st.nic_idx = (st.nic_idx + 1) % st.payload.nics.len();
            InvalidateRect(h, ptr::null(), 0);
        }
        Btn::Copy => {
            if let Some(nic) = st.current_nic() {
                if sh::clip_text(h, &nic.url).is_ok() {
                    let msg = t!("Скопировано", "Copied", ja: "コピー済み", pt: "Copiado", zh: "已复制", es: "Copiado", de: "Kopiert", fr: "Copié", tr: "Kopyalandı", tw: "已複製", ko: "복사됨").into();
                    set_toast(h, st, msg);
                }
            }
        }
        Btn::Open => {
            if let Some(nic) = st.current_nic() {
                let (verb, url) = (w("open"), w(&nic.url));
                ShellExecuteW(h, verb.as_ptr(), url.as_ptr(), ptr::null(), ptr::null(), SW_SHOWNORMAL);
            }
        }
        _ => {}
    }
}

unsafe extern "system" fn wnd_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if m == WM_NCCREATE {
        let cs = &*(lp as *const CREATESTRUCTW);
        if !cs.lpCreateParams.is_null() {
            let cp = &mut *(cs.lpCreateParams as *mut CreateParam);
            if let Some(state) = cp.state.take() {
                SetWindowLongPtrW(h, GWLP_USERDATA, Box::into_raw(state) as isize);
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
        WM_GETMINMAXINFO => {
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
        WM_DPICHANGED => {
            st.dpi = ((wp & 0xFFFF) as u32).max(96);
            let r = &*(lp as *const RECT);
            SetWindowPos(h, ptr::null_mut(), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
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
                    let msg = tf!("Сохранено ({})", "Saved ({})", ja: "保存済み ({})", pt: "Salvo ({})", zh: "已保存 ({})", es: "Guardado ({})", de: "Gespeichert ({})", fr: "Enregistré ({})", tr: "Kaydedildi ({})", tw: "已儲存 ({})", ko: "저장됨 ({})", outcome.saved);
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
            if IsZoomed(h) == 0 {
                if let Some(edge) = hit_resize(pt.x, pt.y, st.w, st.h, st.dpi) { return edge; }
            }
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
        WM_LBUTTONUP => {
            handle_click(h, st, (lp & 0xFFFF) as i16 as i32, ((lp >> 16) & 0xFFFF) as i16 as i32);
            0
        }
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
            std::thread::spawn(move || session.shutdown());
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(h, m, wp, lp),
    }
}

/// Opens the borderless resizable QR popup on its own lightweight STA UI thread.
pub(super) fn open(payload: SharePayload, session: Arc<ShareSession>) {
    let _ = std::thread::Builder::new().name("rx-share-qr".into()).spawn(move || unsafe {
        let com_ok = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        ensure_gdip();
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
        let (win_w, win_h) = (sc_dpi(DEF_W_DIP, init_dpi), sc_dpi(DEF_H_DIP, init_dpi));
        let (x, y) = (area.left + ((area.right - area.left) - win_w) / 2, area.top + ((area.bottom - area.top) - win_h) / 2);

        let title_bar = format!("WinRust - {}", payload.title);
        let session_attach = Arc::clone(&session);
        let mut create = CreateParam {
            state: Some(Box::new(QrState {
                payload, session, pending: None, toast: None, saving: false,
                nic_idx: 0, dpi: init_dpi, w: win_w, h: win_h, hot: Btn::None, tracking: false,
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
                let (nw, nh) = (sc_dpi(DEF_W_DIP, actual_dpi), sc_dpi(DEF_H_DIP, actual_dpi));
                let (nx, ny) = (area.left + ((area.right - area.left) - nw) / 2, area.top + ((area.bottom - area.top) - nh) / 2);
                SetWindowPos(hwnd, ptr::null_mut(), nx, ny, nw, nh, SWP_NOZORDER | SWP_NOACTIVATE);
            }
        }
        apply_frame(hwnd);
        ShowWindow(hwnd, SW_SHOWNORMAL);
        SetForegroundWindow(hwnd);
        UpdateWindow(hwnd);

        let mut msg: MSG = std::mem::zeroed();
        while GetMessageW(&mut msg, ptr::null_mut(), 0, 0) > 0 {
            TranslateMessage(&msg);
            DispatchMessageW(&msg);
        }
        if com_ok { CoUninitialize(); }
    });
}
