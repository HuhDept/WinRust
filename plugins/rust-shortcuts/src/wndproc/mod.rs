mod actions;
mod input;

mod search;
use actions::{reload_state,scroll_list,stop_recording};
use search::set_search_focus;
use crate::{ROW_H, HEAD, SIDE, nav, scrollbar, ui};
use ui::chrome;
use crate::APP;
use crate::paint::{destroy_fonts, frame, paint, refresh_fonts};
use crate::state::*;
use std::{mem::zeroed, ptr::null};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::Gdi::InvalidateRect,
    System::DataExchange::COPYDATASTRUCT,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};
use winrust_common::shortcuts::{self as sc, TOOLS};

const WM_MOUSELEAVE: u32 = 0x02A3;

pub(crate) unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if let Some(result) = chrome::message(hwnd,msg,wp,lp,MIN,hit_frame) { return result; }
    if msg == winrust_common::style::msg() || matches!(msg, WM_SETTINGCHANGE | WM_SYSCOLORCHANGE | WM_THEMECHANGED) {
        ui::refresh_accessibility();
        winrust_common::style::reload();
        fit(hwnd);
        frame(hwnd);
        InvalidateRect(hwnd, null(), 0);
        return 0;
    }
    if msg == sc::msg() {
        reload_state(hwnd);
        return 0;
    }
    match msg {
        WM_PAINT => {
            paint(hwnd);
            0
        }
        WM_CTLCOLOREDIT => search::colors(wp as _),
        WM_COMMAND if (wp & 0xffff) as i32 == search::FIELD && (wp >> 16) as u32 == EN_CHANGE => {
            search::changed(hwnd);
            0
        }
        WM_SIZE => {
            fit(hwnd);
            InvalidateRect(hwnd, null(), 0);
            0
        }
        WM_ERASEBKGND => 1,
        WM_DPICHANGED => {
            let new_dpi = (wp & 0xFFFF) as i32;
            if new_dpi > 0 {
                APP.with_borrow_mut(|a| a.dpi = new_dpi);
                refresh_fonts();
                if lp != 0 {
                    let r = &*(lp as *const RECT);
                    SetWindowPos(hwnd, std::ptr::null_mut(), r.left, r.top, r.right - r.left, r.bottom - r.top, SWP_NOZORDER | SWP_NOACTIVATE);
                }
                InvalidateRect(hwnd, null(), 0);
            }
            0
        }
        WM_COPYDATA => {
            if lp == 0 {
                return 0;
            }
            let cds = &*(lp as *const COPYDATASTRUCT);
            if !cds.lpData.is_null() && cds.cbData > 0 {
                let bytes = std::slice::from_raw_parts(cds.lpData as *const u8, cds.cbData as usize);
                if let Ok(arg) = std::str::from_utf8(bytes) {
                    let (tool, all) = parse_cli_arg(arg);
                    stop_recording();
                    set_search_focus(hwnd,false);
                    APP.with_borrow_mut(|a| {
                        a.row = None;
                        a.focus = None;
                        a.status = None;
                        if let Some(tl) = tool {
                            a.nav = Some(tl);
                            if !a.installed[tool_idx(tl)] {
                                a.show_all = true;
                            }
                        } else if all {
                            a.nav = None;
                            a.show_all = true;
                        }
                        a.scroll = 0;
                        a.query.clear(); // what was typed before would filter the page that was asked for
                        a.armed_reset = false; // it was armed for the page shown before
                    });
                    InvalidateRect(hwnd, null(), 0);
                }
            }
            1
        }
        WM_LBUTTONDOWN if track(hwnd,lp,true) => { if APP.with_borrow(|a| a.thumb.is_some()) { SetCapture(hwnd); } 0 }
        WM_MOUSEMOVE if APP.with_borrow(|a| a.thumb.is_some()) => { track(hwnd,lp,false); 0 }
        WM_LBUTTONUP if APP.with_borrow_mut(|a| a.thumb.take().is_some()) => { ReleaseCapture(); 0 }
        WM_CAPTURECHANGED => { APP.with_borrow_mut(|a| a.thumb = None); 0 }
        WM_MOUSEMOVE => {
            let (x, y) = ((lp & 0xFFFF) as i16 as i32, ((lp >> 16) & 0xFFFF) as i16 as i32);
            let mut rc: RECT = zeroed();
            GetClientRect(hwnd, &mut rc);
            let changed = APP.with_borrow_mut(|a| {
                let s = a.dpi as f64 / 96.0;
                let h = hit_test(a, (rc.right as f64 / s).round() as i32, (rc.bottom as f64 / s).round() as i32, (x as f64 / s).round() as i32, (y as f64 / s).round() as i32);
                let c = a.hover != h;
                a.hover = h;
                c
            });
            if changed {
                InvalidateRect(hwnd, null(), 0);
            }
            let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
            TrackMouseEvent(&mut t);
            0
        }
        WM_SETCURSOR if (lp & 0xFFFF) as u32 == HTCLIENT => {
            let cur = APP.with_borrow(|a| match a.hover {
                Some(Hit::Search) => IDC_IBEAM,
                Some(_) => IDC_HAND,
                None => IDC_ARROW,
            });
            SetCursor(LoadCursorW(std::ptr::null_mut(), cur));
            1
        }
        WM_MOUSELEAVE => {
            APP.with_borrow_mut(|a| a.hover = None);
            InvalidateRect(hwnd, null(), 0);
            0
        }
        WM_MOUSEWHEEL => {
            let d = ((wp >> 16) as i16) as i32;
            scroll_list(hwnd, |pos, _| pos - d / 3);
            0
        }
        WM_VSCROLL => {
            match (wp & 0xffff) as i32 {
                SB_LINEUP => scroll_list(hwnd, |pos, _| pos - ROW_H),
                SB_LINEDOWN => scroll_list(hwnd, |pos, _| pos + ROW_H),
                SB_PAGEUP => scroll_list(hwnd, |pos, page| pos - page),
                SB_PAGEDOWN => scroll_list(hwnd, |pos, page| pos + page),
                SB_TOP => scroll_list(hwnd, |_, _| 0),
                SB_BOTTOM => scroll_list(hwnd, |_, _| i32::MAX),
                SB_THUMBTRACK | SB_THUMBPOSITION => {
                    // The complete list fits the 16-bit position carried by both notifications.
                    const { assert!(sc::ALL.len() * ROW_H as usize + TOOLS.len() * GROUP_H as usize <= u16::MAX as usize) };
                    scroll_list(hwnd, |_, _| i32::from((wp >> 16) as u16));
                }
                _ => {}
            }
            0
        }
        winrust_common::touch::WM_GESTURENOTIFY => {
            winrust_common::touch::allow_vertical_pan(hwnd);
            DefWindowProcW(hwnd, msg, wp, lp)
        }
        winrust_common::touch::WM_GESTURE => {
            let dpi = APP.with_borrow(|a| a.dpi.max(96) as u32);
            if let Some(dy) = winrust_common::touch::vertical_pan_logical(hwnd, lp, dpi) {
                if dy != 0 {
                    scroll_list(hwnd, |pos, _| pos.saturating_add(dy));
                }
                0
            } else {
                DefWindowProcW(hwnd, msg, wp, lp)
            }
        }
        WM_LBUTTONUP => input::on_lbutton_up(hwnd, lp),
        WM_RBUTTONUP => input::on_rbutton_up(hwnd, lp),
        WM_CONTEXTMENU if lp == -1 => input::on_menu_key(hwnd),
        WM_TIMER if wp == actions::STATUS_TIMER => {
            KillTimer(hwnd,wp);
            APP.with_borrow_mut(|a| {
                if a.status.as_ref().is_some_and(|(_,error)| !*error) { a.status = None; }
            });
            InvalidateRect(hwnd,null(),0);
            0
        }
        WM_CHAR => input::on_char(hwnd, wp),
        WM_KEYDOWN | WM_SYSKEYDOWN => input::on_keydown(hwnd, msg, wp, lp),
        WM_KEYUP | WM_SYSKEYUP => input::on_keyup(hwnd, msg, wp, lp),
        WM_ACTIVATE if (wp & 0xFFFF) as u32 == WA_INACTIVE => {
            APP.with_borrow_mut(|a| { a.armed_reset = false; a.focus = None; });
            if APP.with_borrow(|a| a.recording.is_some()) {
                stop_recording();
                InvalidateRect(hwnd, null(), 0);
            }
            if APP.with_borrow(|a| a.search_focused) {
                set_search_focus(hwnd, false);
            }
            0
        }
        WM_DESTROY => {
            stop_recording();
            destroy_fonts();
            PostQuitMessage(0);
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

fn hit_frame(x:i32,y:i32,cw:i32,zoomed:bool) -> u32 {
    APP.with_borrow(|a| {
        let d = a.dpi;
        if let Some(h) = chrome::edge(d,x,y,cw,zoomed) { return h; }
        let (x,y,w) = (x*96/d,y*96/d,cw*96/d);
        if x < SIDE && y < nav::SEARCH.0 || x >= SIDE && y < HEAD &&
            !inside(reset_rect(w,a.armed_reset),x,y) && !inside(cancel_rect(w),x,y) { HTCAPTION } else { HTCLIENT }
    })
}

unsafe fn fit(hwnd: HWND) {
    let mut r = RECT::default();
    GetClientRect(hwnd,&mut r);
    let dpi = windows_sys::Win32::UI::HiDpi::GetDpiForWindow(hwnd) as i32;
    if dpi == 0 || r.bottom == 0 { return; }
    let limit = (r.right*96/MIN.0).min(r.bottom*96/MIN.1);
    let scale = ((dpi as f64*ui::text_scale()).round() as i32).clamp(dpi,limit.max(dpi));
    APP.with_borrow_mut(|a| {
        a.dpi = scale;
        if a.recording.is_some() {
            crate::rows::pick_row(a,0,chrome::page_height(r.bottom,scale));
        }
    });
    refresh_fonts();
    search::place(hwnd);
}

unsafe fn track(hwnd: HWND, lp: LPARAM, press: bool) -> bool {
    let (x,y) = (lp as i16 as i32,(lp >> 16) as i16 as i32);
    let mut r = RECT::default();
    GetClientRect(hwnd,&mut r);
    let handled = APP.with_borrow_mut(|a| {
        let d = a.dpi;
        if a.recording.is_some() || press && (x < r.right-scrollbar::HIT_WIDTH*d/96 || y < HEAD*d/96) { return false; }
        let (page,max) = scroll_bounds(&visible_items(a),r.bottom*96/d);
        let Some(bar) = chrome::thumb(a.scroll,max,r.right,r.bottom,d) else { return false; };
        if press {
            if y < bar.top || y >= bar.bottom {
                a.scroll = (a.scroll + if y < bar.top { -page } else { page }).clamp(0,max);
                return true;
            }
            a.thumb = Some(y-bar.top);
        } else if let Some(grab) = a.thumb {
            let top = chrome::thumb(0,max,r.right,r.bottom,d).unwrap().top;
            let last = chrome::thumb(max,max,r.right,r.bottom,d).unwrap().top;
            a.scroll = ((y-top-grab)*max/(last-top).max(1)).clamp(0,max);
        }
        true
    });
    if handled { InvalidateRect(hwnd,null(),0); }
    handled
}
