//! Widget window procedure: bottom z-order, hover, drag start/end, drop targets, media/calendar clicks and context menu.

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM};
use windows_sys::Win32::Graphics::Gdi::{BeginPaint, EndPaint, PAINTSTRUCT};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{ReleaseCapture, SetCapture, TrackMouseEvent, TME_LEAVE, TRACKMOUSEEVENT};
use windows_sys::Win32::UI::Shell::{DragFinish, DragQueryFileW};
use windows_sys::Win32::UI::WindowsAndMessaging::*;
use winrust_common::widgets::Kind;
use crate::geom;
use crate::providers::apps;
use crate::window::{self, Drag, WidgetWin, WM_REPAINT};

const WM_MOUSELEAVE: u32 = 0x02A3;
unsafe fn track_leave(hwnd: HWND) {
    unsafe {
        let mut tme: TRACKMOUSEEVENT = std::mem::zeroed();
        tme.cbSize = std::mem::size_of::<TRACKMOUSEEVENT>() as u32;
        tme.dwFlags = TME_LEAVE;
        tme.hwndTrack = hwnd;
        TrackMouseEvent(&mut tme);
    }
}

unsafe fn hover_change(hwnd: HWND, win: &mut WidgetWin, over: bool) {
    unsafe {
        if win.hover == over {
            return;
        }
        win.hover = over;
        if over {
            track_leave(hwnd);
        }
        if !crate::app::paused() {
            window::paint(hwnd);
        }
    }
}

pub unsafe extern "system" fn widget_proc(hwnd: HWND, msg: u32, wparam: WPARAM, lparam: LPARAM) -> LRESULT {
    unsafe {
        if msg == WM_NCCREATE {
            let cs = lparam as *const CREATESTRUCTW;
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, (*cs).lpCreateParams as isize);
            return DefWindowProcW(hwnd, msg, wparam, lparam);
        }
        if msg == WM_NCDESTROY {
            if let Some(p) = window::ptr_of(hwnd) {
                let win = Box::from_raw(p);
                window::windows().retain(|&(h, _)| h != hwnd as isize);
                if win.drag.is_some() {
                    ReleaseCapture();
                }
            }
            SetWindowLongPtrW(hwnd, GWLP_USERDATA, 0);
            return DefWindowProcW(hwnd, msg, wparam, lparam);
        }
        let Some(p) = window::ptr_of(hwnd) else { return DefWindowProcW(hwnd, msg, wparam, lparam) };
        let win = &mut *p;
        match msg {
            WM_WINDOWPOSCHANGING => {
                // stay just above the desktop (Progman/rs-desktop/WorkerW) and never get promoted above app windows
                let wp = lparam as *mut WINDOWPOS;
                if !wp.is_null() {
                    (*wp).hwndInsertAfter = crate::zorder::anchor(hwnd);
                    (*wp).flags &= !SWP_NOZORDER;
                }
                0
            }
            WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
            WM_NCHITTEST => {
                let mut pt = window::cursor_pt();
                windows_sys::Win32::Graphics::Gdi::ScreenToClient(hwnd, &mut pt);
                let (w, h) = window::client_size(hwnd);
                let card = geom::card_in_window(w, h, window::dpi_of(hwnd));
                if pt.x >= card.left && pt.x < card.right && pt.y >= card.top && pt.y < card.bottom { HTCLIENT as LRESULT } else { HTTRANSPARENT as LRESULT }
            }
            WM_ERASEBKGND => 1,
            WM_PAINT => {
                let mut ps: PAINTSTRUCT = std::mem::zeroed();
                BeginPaint(hwnd, &mut ps);
                EndPaint(hwnd, &ps);
                0
            }
            WM_MOUSEMOVE => {
                if let Some(drag) = win.drag.as_mut() {
                    crate::widget_ops::drag_move(hwnd, drag);
                } else {
                    hover_change(hwnd, win, true);
                }
                0
            }
            WM_MOUSELEAVE => {
                if win.drag.is_none() {
                    hover_change(hwnd, win, false);
                }
                0
            }
            WM_LBUTTONDOWN => {
                let cursor = window::cursor_pt();
                let mut wr: RECT = std::mem::zeroed();
                GetWindowRect(hwnd, &mut wr);
                let dpi = window::dpi_of(hwnd);
                let card = geom::card_in_window(wr.right - wr.left, wr.bottom - wr.top, dpi);
                win.drag = Some(Drag { start_cursor: cursor, card_start: (wr.left + card.left, wr.top + card.top), moved: false });
                SetCapture(hwnd);
                0
            }
            WM_LBUTTONUP => {
                if let Some(drag) = win.drag.take() {
                    ReleaseCapture();
                    if drag.moved {
                        crate::widget_ops::finish_drag(hwnd, win.kind, drag);
                    } else {
                        crate::widget_ops::click(hwnd, win);
                    }
                }
                0
            }
            WM_CAPTURECHANGED => {
                if win.drag.is_some() && lparam as HWND != hwnd {
                    win.drag = None;
                    crate::app::apply_soon();
                }
                0
            }
            WM_RBUTTONUP => {
                if win.drag.is_none() {
                    crate::menu::show(hwnd, win.kind);
                }
                0
            }
            WM_SIZE => {
                if wparam as u32 == SIZE_MINIMIZED {
                    // Explorer or another Show Desktop must never leave a widget minimized
                    ShowWindow(hwnd, SW_SHOWNOACTIVATE);
                }
                0
            }
            WM_DPICHANGED => {
                if win.drag.is_none() {
                    crate::app::widget_window_apply(win.kind);
                }
                0
            }
            WM_REPAINT => {
                if !crate::app::paused() && IsWindowVisible(hwnd) != 0 {
                    window::paint(hwnd);
                }
                0
            }
            WM_DISPLAYCHANGE => {
                crate::app::apply_soon();
                0
            }
            WM_DROPFILES => {
                if win.kind == Kind::Apps {
                    let hdrop = wparam as _;
                    let n = DragQueryFileW(hdrop, u32::MAX, std::ptr::null_mut(), 0);
                    let mut paths = Vec::new();
                    for i in 0..n {
                        let len = DragQueryFileW(hdrop, i, std::ptr::null_mut(), 0);
                        let mut buf = vec![0u16; len as usize + 1];
                        let got = DragQueryFileW(hdrop, i, buf.as_mut_ptr(), buf.len() as u32);
                        if got > 0 {
                            paths.push(String::from_utf16_lossy(&buf[..got as usize]));
                        }
                    }
                    DragFinish(hdrop);
                    apps::add_paths(paths);
                }
                0
            }
            _ => DefWindowProcW(hwnd, msg, wparam, lparam),
        }
    }
}
