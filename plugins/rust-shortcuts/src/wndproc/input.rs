use super::actions::{
    apply_shortcut, pick_list, picked_row, record_key,
    show_row_menu, start_recording, stop_recording,
};
use super::search::{self, set_search_focus};
use crate::{APP, ROW_H, FORM_PAD, ui};
use crate::rows::*;
use crate::state::*;
use std::{mem::zeroed, ptr::null};
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::Gdi::InvalidateRect,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};
use winrust_common::shortcuts as sc;

pub(super) unsafe fn on_lbutton_up(hwnd: HWND, lp: LPARAM) -> LRESULT {
            let (x, y) = ((lp & 0xFFFF) as i16 as i32, ((lp >> 16) & 0xFFFF) as i16 as i32);
            let mut rc: RECT = zeroed();
            GetClientRect(hwnd, &mut rc);
            let h = APP.with_borrow_mut(|a| {
                a.row = None;
                a.focus = None;
                let s = a.dpi as f64 / 96.0;
                hit_test(a, (rc.right as f64 / s).round() as i32, (rc.bottom as f64 / s).round() as i32, (x as f64 / s).round() as i32, (y as f64 / s).round() as i32)
            });
            activate(hwnd, h);
            0
}

unsafe fn activate(hwnd: HWND, h: Option<Hit>) {
            if !matches!(h,Some(Hit::ResetScope)) {
                APP.with_borrow_mut(|a| { a.armed_reset = false; a.status = None; });
            }
            match h {
                Some(Hit::Clear) => {
                    stop_recording();
                    APP.with_borrow_mut(|a| { a.query.clear(); a.scroll = 0; });
                    set_search_focus(hwnd,true);
                }
                Some(Hit::CancelReset) => {
                    APP.with_borrow_mut(|a| a.focus = None);
                    InvalidateRect(hwnd,null(),0);
                }
                Some(Hit::Search) => {
                    stop_recording();
                    APP.with_borrow_mut(|a| a.armed_reset = false);
                    set_search_focus(hwnd, true);
                }
                Some(Hit::RecWin) => {
                    set_search_focus(hwnd, false);
                    APP.with_borrow_mut(|a| a.rec_win = !a.rec_win);
                    InvalidateRect(hwnd, null(), 0);
                }
                Some(Hit::RecDisable) => {
                    set_search_focus(hwnd, false);
                    if let Some(act) = APP.with_borrow(|a| a.recording) {
                        stop_recording();
                        apply_shortcut(hwnd, act, sc::NONE);
                    }
                }
                Some(Hit::RecCancel) => {
                    set_search_focus(hwnd, false);
                    stop_recording();
                    InvalidateRect(hwnd, null(), 0);
                }
                Some(Hit::Row(act)) => start_recording(hwnd, act),
                Some(Hit::RowReset(act)) => {
                    set_search_focus(hwnd, false);
                    stop_recording();
                    apply_shortcut(hwnd, act, act.default());
                }
                Some(Hit::Nav(idx)) => {
                    set_search_focus(hwnd, false);
                    stop_recording();
                    open_page(hwnd, |_, _| idx);
                }
                Some(Hit::ShowAll) => {
                    set_search_focus(hwnd, false);
                    stop_recording();
                    APP.with_borrow_mut(|a| {
                        a.show_all = !a.show_all;
                        if let Some(tl) = a.nav
                            && !a.show_all && !a.installed[tool_idx(tl)] {
                                a.nav = None;
                            }
                        a.scroll = 0;
                        a.armed_reset = false; // it was armed for the page shown before
                    });
                    InvalidateRect(hwnd, null(), 0);
                }
                Some(Hit::ResetScope) => {
                    set_search_focus(hwnd, false);
                    stop_recording();
                    let armed = APP.with_borrow_mut(|a| {
                        let was = a.armed_reset;
                        a.armed_reset = !was;
                        a.focus = if was { None } else { Some(Hit::CancelReset) };
                        was
                    });
                    if armed {
                        let (actions,expected) = APP.with_borrow(|a| (changed(a,&visible_items(a)),a.table));
                        let res = sc::reset_selected(&actions,&expected);
                        if res.is_ok() { SetTimer(hwnd,super::actions::STATUS_TIMER,3500,None); }
                        let t = sc::snapshot();
                        APP.with_borrow_mut(|a| {
                            a.table = t;
                            a.status = Some(match res {
                                Ok(()) => (tr!("rust_shortcuts.shortcuts_reset_to_defaults").into(), false),
                                Err(e) => (e, true),
                            });
                        });
                    }
                    InvalidateRect(hwnd, null(), 0);
                }
                _ => {
                    set_search_focus(hwnd, false);
                    stop_recording();
                    APP.with_borrow_mut(|a| a.armed_reset = false);
                    InvalidateRect(hwnd, null(), 0);
                }
            }
}

/// Opens the page `to` picks from the sidebar, given the open one and how many there are.
unsafe fn open_page(hwnd: HWND, to: impl FnOnce(usize, usize) -> usize) {
            APP.with_borrow_mut(|a| {
                let tools = sidebar_tools(&a.installed, a.show_all);
                let now = a.nav.and_then(|t| tools.iter().position(|&x| x == t)).map_or(0, |i| i + 1);
                a.row = None;
                a.focus = None;
                a.hover = None;
                a.status = None;
                a.nav = to(now, tools.len() + 1).checked_sub(1).and_then(|i| tools.get(i).copied());
                a.scroll = 0;
                a.armed_reset = false;
            });
            InvalidateRect(hwnd, null(), 0);
}

pub(super) unsafe fn on_rbutton_up(hwnd: HWND, lp: LPARAM) -> LRESULT {
            set_search_focus(hwnd, false);
            stop_recording();
            APP.with_borrow_mut(|a| { a.armed_reset = false; a.focus = None; });
            let (x, y) = ((lp & 0xFFFF) as i16 as i32, ((lp >> 16) & 0xFFFF) as i16 as i32);
            let mut rc: RECT = zeroed();
            GetClientRect(hwnd, &mut rc);
            let h = APP.with_borrow(|a| {
                let s = a.dpi as f64 / 96.0;
                hit_test(a, (rc.right as f64 / s).round() as i32, (rc.bottom as f64 / s).round() as i32, (x as f64 / s).round() as i32, (y as f64 / s).round() as i32)
            });
            if let Some(Hit::Row(act) | Hit::RowReset(act)) = h {
                show_row_menu(hwnd, act, x, y);
            }
            0
}

/// The menu key or Shift+F10: the menu of the picked row, under its name.
pub(super) unsafe fn on_menu_key(hwnd: HWND) -> LRESULT {
            if let Some(act) = picked_row() {
                pick_list(hwnd, |_| 0); // the wheel may have taken it out of view
                let mut rc = RECT::default();
                GetClientRect(hwnd,&mut rc);
                let at = APP.with_borrow(|a| row_top(a, act).map(|top| [column(rc.right*96/a.dpi).0 + FORM_PAD, top + ROW_H/2].map(|v| v * a.dpi / 96)));
                if let Some([x, y]) = at {
                    show_row_menu(hwnd, act, x, y);
                }
            }
            0
}

pub(super) unsafe fn on_keydown(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
            if let Some(act) = APP.with_borrow(|a| a.recording) {
                if lp & (1 << 30) == 0 { // not the Enter that started it, still held
                    record_key(hwnd, act, wp as u32);
                }
                return 0;
            }
            if msg == WM_SYSKEYDOWN {
                return DefWindowProcW(hwnd, msg, wp, lp);
            }
            if matches!(wp as u16, VK_K | VK_F) && sc::current_mods() == sc::MOD_CONTROL {
                set_search_focus(hwnd, true);
                return 0;
            }
            match wp as u16 {
                k @ (VK_TAB | VK_NEXT | VK_PRIOR) if sc::current_mods() & !sc::MOD_SHIFT == sc::MOD_CONTROL => {
                    let back = k == VK_PRIOR || (k == VK_TAB && sc::current_mods() & sc::MOD_SHIFT != 0);
                    open_page(hwnd, |now, n| next_page(now, n, back));
                    0
                }
                VK_ESCAPE => {
                    if APP.with_borrow_mut(|a| std::mem::take(&mut a.armed_reset)) {
                        APP.with_borrow_mut(|a| a.focus = None);
                    } else if APP.with_borrow(|a| !a.query.is_empty()) {
                        APP.with_borrow_mut(|a| { a.query.clear(); a.scroll = 0; a.row = None; });
                    } else { DestroyWindow(hwnd); return 0; }
                    InvalidateRect(hwnd,null(),0);
                    0
                }
                VK_TAB => { tab(hwnd, GetKeyState(VK_SHIFT as _) < 0); 0 }
                VK_NEXT | VK_PRIOR | VK_UP | VK_DOWN | VK_HOME | VK_END => {
                    pick_list(hwnd, |page| match wp as u16 {
                        VK_UP => -1,
                        VK_DOWN => 1,
                        VK_PRIOR => -(page / ROW_H).max(1),
                        VK_NEXT => (page / ROW_H).max(1),
                        VK_HOME => i32::MIN,
                        _ => i32::MAX,
                    });
                    0
                }
                VK_V if sc::current_mods() == sc::MOD_CONTROL => {
                    set_search_focus(hwnd,true);
                    SendMessageW(ui::edit_field(hwnd,search::FIELD),WM_PASTE,0,0);
                    0
                }
                VK_RETURN | VK_SPACE => {
                    if lp & (1 << 30) == 0 {
                        if let Some(hit) = APP.with_borrow(|a| a.focus) {
                            activate(hwnd,Some(hit));
                        } else if let Some(act) = picked_row() {
                            start_recording(hwnd,act);
                        }
                    }
                    0
                }
                _ => DefWindowProcW(hwnd, msg, wp, lp),
            }
}

pub(super) unsafe fn on_keyup(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
            if let Some(act) = APP.with_borrow(|a| a.recording) {
                if wp as u32 == VK_SNAPSHOT as u32 {
                    // Windows only delivers WM_KEYUP (not WM_KEYDOWN) for PrintScreen
                    record_key(hwnd, act, VK_SNAPSHOT as u32);
                } else {
                    APP.with_borrow_mut(|a| a.rec_mods = sc::current_mods());
                    InvalidateRect(hwnd, null(), 0);
                }
                return 0;
            }
            DefWindowProcW(hwnd, msg, wp, lp)
}


pub(super) unsafe fn on_char(hwnd: HWND, wp: WPARAM) -> LRESULT {
    if wp > 32 && wp != 127 && !APP.with_borrow(|a| a.recording.is_some()) {
        if !APP.with_borrow(|a| a.search_focused) { set_search_focus(hwnd,true); }
        SendMessageW(ui::edit_field(hwnd,search::FIELD),WM_CHAR,wp,0);
    }
    0
}

unsafe fn tab(hwnd: HWND, back: bool) {
    let to = APP.with_borrow_mut(|a| {
        let mut stops = vec![Hit::Search,Hit::ShowAll];
        let items = visible_items(a);
        if !changed(a,&items).is_empty() { stops.push(Hit::ResetScope); }
        if a.armed_reset { stops.push(Hit::CancelReset); }
        if let Some(first) = items.iter().find_map(|i| match i { Item::Action(x) => Some(*x), _ => None }) {
            stops.push(Hit::Row(first));
        }
        let i = stops.iter().position(|h| Some(*h)==a.focus || matches!(h,Hit::Row(_)) && a.row.is_some()).unwrap_or(0);
        let hit = stops[next_page(i,stops.len(),back)];
        a.focus = Some(hit);
        a.row = None;
        hit
    });
    match to {
        Hit::Search => set_search_focus(hwnd,true),
        Hit::Row(_) => pick_list(hwnd, |_| 1),
        _ => { InvalidateRect(hwnd,null(),0); }
    }
}
