use crate::rows::*;
use crate::state::*;
use crate::{APP, wide};
use std::{mem::zeroed, ptr::null};
use windows_sys::Win32::{
    Foundation::{HWND, POINT, RECT},
    Graphics::Gdi::{ClientToScreen, InvalidateRect},
    UI::{Input::KeyboardAndMouse::VK_ESCAPE, WindowsAndMessaging::*},
};
use winrust_common::shortcuts::{self as sc, Action, Shortcut, Tool, TOOLS};

pub(super) const TIMER_SEARCH_ANIM: usize = 1;
pub(super) const TIMER_SEARCH_CARET: usize = 2;

pub(super) unsafe fn set_search_focus(hwnd: HWND, focused: bool) {
    let target = if focused { 1.0 } else { 0.0 };
    // Animations are removed in this build: the search highlight snaps straight to its end state.
    let calm = !winrust_common::motion::enabled();
    let need_anim = APP.with_borrow_mut(|a| {
        a.search_focused = focused;
        a.search_caret_on = focused;
        if calm {
            a.search_anim = target;
            false
        } else {
            (a.search_anim - target).abs() > 1e-4
        }
    });
    if focused {
        SetTimer(hwnd, TIMER_SEARCH_CARET, 530, None);
    } else {
        KillTimer(hwnd, TIMER_SEARCH_CARET);
    }
    if need_anim {
        SetTimer(hwnd, TIMER_SEARCH_ANIM, 16, None);
    }
    InvalidateRect(hwnd, null(), 0);
}

pub(super) unsafe fn reset_caret_blink(hwnd: HWND) {
    APP.with_borrow_mut(|a| a.search_caret_on = true);
    SetTimer(hwnd, TIMER_SEARCH_CARET, 530, None);
}

pub(super) fn stop_recording() {
    APP.with_borrow_mut(|a| {
        a.recording = None;
        a.rec_mods = 0;
        a.rec_win = false;
    });
}

pub(super) fn start_recording(hwnd: HWND, act: Action) {
    unsafe { set_search_focus(hwnd, false) };
    stop_recording();
    APP.with_borrow_mut(|a| {
        a.recording = Some(act);
        a.rec_mods = sc::current_mods();
        a.rec_win = false;
        a.armed_reset = false;
        a.status = None;
    });
    unsafe { InvalidateRect(hwnd, null(), 0) };
}

pub(super) fn apply_shortcut(hwnd: HWND, act: Action, s: Shortcut) {
    APP.with_borrow_mut(|a| a.armed_reset = false); // the next click on "Reset defaults" asks again
    let current = sc::snapshot();
    if let Err(other) = check_assignment(act, s, &current, act.tool().is_installed()) {
        APP.with_borrow_mut(|a| {
            a.status = Some((
                trf!("rust_shortcuts.conflict_already_used_by", other.label(),
                    other.tool().name()),
                true,
            ));
        });
        unsafe { InvalidateRect(hwnd, null(), 0) };
        return;
    }
    let msg = match sc::set(act, s) {
        Ok(()) => {
            let t = sc::snapshot();
            APP.with_borrow_mut(|a| a.table = t);
            Some((
                trf!("rust_shortcuts.saved", act.label(),
                    s.display()),
                false,
            ))
        }
        Err(e) => Some((e, true)),
    };
    APP.with_borrow_mut(|a| a.status = msg);
    unsafe { InvalidateRect(hwnd, null(), 0) };
}

pub(super) unsafe fn show_row_menu(hwnd: HWND, act: Action, x: i32, y: i32) {
    let now = APP.with_borrow(|a| a.table[act as usize]);
    let on = |changes| if changes { MF_STRING } else { MF_STRING | MF_GRAYED }; // grey: it is so already
    let m = CreatePopupMenu();
    AppendMenuW(m, MF_STRING, 1, wide(tr!("rust_shortcuts.change_shortcut")).as_ptr());
    AppendMenuW(m, on(!now.is_none()), 2, wide(tr!("rust_shortcuts.disable_2")).as_ptr());
    AppendMenuW(m, on(now != act.default()), 3, wide(tr!("rust_shortcuts.reset_to_default")).as_ptr());
    let mut pt = POINT { x, y };
    ClientToScreen(hwnd, &mut pt);
    winrust_common::style::menus();
    let cmd = TrackPopupMenu(m, TPM_RETURNCMD | TPM_RIGHTBUTTON, pt.x, pt.y, 0, hwnd, null());
    DestroyMenu(m);
    match cmd {
        1 => start_recording(hwnd, act),
        2 => apply_shortcut(hwnd, act, sc::NONE),
        3 => apply_shortcut(hwnd, act, act.default()),
        _ => {}
    }
}

pub(super) unsafe fn record_key(hwnd: HWND, act: Action, vk: u32) {
    let mods = APP.with_borrow_mut(|a| {
        let m = sc::current_mods() | if a.rec_win { sc::MOD_WIN } else { 0 };
        a.rec_mods = m;
        m
    });
    if sc::is_modifier_vk(vk) {
        InvalidateRect(hwnd, null(), 0);
        return;
    }
    if vk == VK_ESCAPE as u32 && mods == 0 {
        stop_recording();
        InvalidateRect(hwnd, null(), 0);
        return;
    }
    let s = Shortcut::new(mods, vk);
    if act.global() && !s.valid_global() {
        APP.with_borrow_mut(|a| {
            a.status = Some((tr!("rust_shortcuts.a_global_shortcut_needs_win").into(), true));
        });
        InvalidateRect(hwnd, null(), 0);
        return;
    }
    stop_recording();
    apply_shortcut(hwnd, act, s);
}

pub(super) unsafe fn scroll_list(hwnd: HWND, position: impl FnOnce(i32, i32) -> i32) {
    let mut rc: RECT = zeroed();
    GetClientRect(hwnd, &mut rc);
    APP.with_borrow_mut(|a| {
        let (page, limit) = scroll_bounds(&visible_items(a), (rc.bottom as f64 * 96.0 / a.dpi as f64).round() as i32);
        a.scroll = position(a.scroll, page).clamp(0, limit);
    });
    InvalidateRect(hwnd, null(), 0);
}

/// Moves the picked row by what `by` makes of the list's height, see `pick_row`.
pub(super) unsafe fn pick_list(hwnd: HWND, by: impl FnOnce(i32) -> i32) {
    let mut rc: RECT = zeroed();
    GetClientRect(hwnd, &mut rc);
    APP.with_borrow_mut(|a| {
        let (page, _) = scroll_bounds(&visible_items(a), (rc.bottom as f64 * 96.0 / a.dpi as f64).round() as i32);
        pick_row(a, by(page), page);
    });
    InvalidateRect(hwnd, null(), 0);
}

/// The row picked with the keyboard, when it is still listed.
pub(super) fn picked_row() -> Option<Action> {
    APP.with_borrow(|a| a.row.filter(|&act| row_top(a, act).is_some()))
}

pub(super) unsafe fn reload_state(hwnd: HWND) {
    sc::reload();
    let t = sc::snapshot();
    let inst = TOOLS.map(Tool::is_installed);
    APP.with_borrow_mut(|a| {
        a.table = t;
        a.installed = inst;
        if !any_installed(&inst) {
            a.show_all = true;
        }
    });
    InvalidateRect(hwnd, null(), 0);
}

