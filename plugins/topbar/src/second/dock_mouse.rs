//! The mouse on another monitor's Oxid dock: the main dock's own actions, with the panels and menus they open brought here.

use super::dock::{button_cx, hit, press};
use super::wnd::{press_button, wins_here};
use super::*;
use crate::{BELL, TASKVIEW, VOL_I};

thread_local! {
    static HELD: RefCell<Option<(isize, String)>> = const { RefCell::new(None) }; // the tray icon pressed, and on which dock
    static RHELD: Cell<Option<(isize, usize, u32, [u8; 16])>> = const { Cell::new(None) }; // (dock hwnd, icon hwnd, uid, guid) awaiting WM_RBUTTONUP
}

/// The panel, menu or tray flyout a click here opened comes to this dock: the main dock's code opens it at the main one.
unsafe fn bring_here(hwnd: HWND, h: i32, cx: i32) {
    match fly::open_kind() {
        Some(fly::Kind::Menu) => fly::move_menu(cx, hwnd, at_top()),
        Some(k) => fly::move_to_bar(k, hwnd, at_top()),
        None if h == TAPP => crate::popups::fly_over(hwnd, cx),
        None => {}
    }
}

pub(super) unsafe fn press_at(hwnd: HWND, x: i32, msg: u32, wp: WPARAM) {
    let h = hit(hwnd, x);
    HELD.set(None);
    cancel_right(hwnd);
    if h == NONE {
        if msg == WM_LBUTTONDOWN && fly::any_open() { fly::close(); }
        return;
    }
    press(hwnd, h);
    if h >= 0 {
        return press_button(hwnd, h, msg, wp);
    }
    // a tray icon's click waits for the release, as on the main dock
    if let Some(key) = crate::tray_key(h).filter(|_| msg == WM_LBUTTONDOWN) {
        if fly::any_open() { fly::close(); }
        return HELD.set(Some((hwnd as isize, key)));
    }
    click(h, msg == WM_LBUTTONDOWN, msg == WM_MBUTTONDOWN);
    bring_here(hwnd, h, screen_x(hwnd, x));
}

pub(super) unsafe fn release_at(hwnd: HWND, x: i32) {
    let Some((on, key)) = HELD.take() else { return };
    let h = hit(hwnd, x);
    if on == hwnd as isize && crate::tray_key(h).as_ref() == Some(&key) {
        click(h, true, false);
    }
}

pub(super) unsafe fn cancel_right(hwnd: HWND) {
    if RHELD.take().is_some() && GetCapture() == hwnd {
        ReleaseCapture();
    }
}

pub(super) unsafe fn release_right_at(hwnd: HWND, x: i32) {
    let Some((on, icon_hwnd, uid, guid)) = RHELD.take() else { return };
    if GetCapture() == hwnd { ReleaseCapture(); }
    let h = hit(hwnd, x);
    if on == hwnd as isize && tray::tray_owner(h) == Some((icon_hwnd, uid, guid)) {
        click(h, false, false);
    }
}

pub(super) unsafe fn right_click(hwnd: HWND, x: i32) {
    let h = hit(hwnd, x);
    let cx = button_cx(hwnd, h).unwrap_or_else(|| screen_x(hwnd, x));
    cancel_right(hwnd);
    if h != NONE {
        press(hwnd, h);
    }
    if let Some(owner) = tray::tray_owner(h) {
        RHELD.set(Some((hwnd as isize, owner.0, owner.1, owner.2)));
        SetCapture(hwnd);
        return;
    }
    match h {
        NONE => fly::context_menu(cx),
        0 => start_menu(cx),
        i if i > 0 => return app_menu_on(hwnd, i, Some((cx, hwnd, at_top()))),
        CLOCK | BELL => clock_menu(cx),
        _ => click(h, false, false),
    }
    bring_here(hwnd, h, cx);
}

unsafe fn screen_x(hwnd: HWND, x: i32) -> i32 {
    let mut b: RECT = zeroed();
    GetWindowRect(hwnd, &mut b);
    b.left + x
}

/// Where the tray overflow of size `fw` by `fh` goes next to the bar `bar` of another monitor, its chevron at `anchor`
/// (screen x for horizontal bars, screen y for vertical bars). None without such a bar.
pub(crate) unsafe fn fly_pos((bar, anchor): (HWND, i32), fw: i32, fh: i32) -> Option<(i32, i32)> {
    let mut b: RECT = zeroed();
    let mut mi: MONITORINFO = zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    if bar.is_null() || GetWindowRect(bar, &mut b) == 0 || GetMonitorInfoW(MonitorFromWindow(bar, MONITOR_DEFAULTTONEAREST), &mut mi) == 0 {
        return None;
    }
    let m = [mi.rcMonitor.left, mi.rcMonitor.top, mi.rcMonitor.right, mi.rcMonitor.bottom];
    let br = [b.left, b.top, b.right, b.bottom];
    Some(super::vertical::menu_pos(anchor, Some(m), br, fw, fh, sc(8), current_edge()))
}

/// The wheel, as on the main dock: the app's window or grouped-window cycle over its button, else split brightness/volume or volume.
pub(super) unsafe fn wheel(hwnd: HWND, wp: WPARAM, lp: LPARAM) {
    let h = if HOT.get().0 == hwnd { HOT.get().1 } else { NONE };
    if h == TASKVIEW {
        return; // the main dock steps through the desktops there; not a place to change the volume by accident
    }
    let (wheel_win, no_cycle) = (crate::wheel_window_enabled(), crate::opt(crate::Opt::NoWheelCycle) != 0);
    let wins = if h > 0 && (wheel_win || !no_cycle) { wins_here(hwnd, h) } else { Vec::new() };
    let app_action = crate::bar::input::wheel_app_action(wins.len(), wheel_win, no_cycle);
    let (wx, wy) = ((lp & 0xffff) as i16 as i32, ((lp >> 16) & 0xffff) as i16 as i32);
    let mut r: RECT = zeroed();
    GetWindowRect(hwnd, &mut r);
    let target = crate::bar::wheel::wheel_target(wx, wy, r, false, h != VOL_I && crate::opt(crate::Opt::WheelBright) != 0);
    let key = if app_action.is_some() {
        h
    } else if target == crate::bar::wheel::WheelTarget::Brightness {
        crate::bar::wheel::WHEEL_BRIGHT_KEY
    } else {
        NONE
    };
    let steps = crate::bar::input::wheel_notches(key, wp);
    if steps == 0 {
        return; // part of a notch, from a touchpad
    }
    if let Some(action) = app_action {
        KillTimer(hwnd, super::wnd::PREVIEW_TIMER);
        crate::thumbs::hide_preview();
        return crate::bar::input::run_wheel_app(action, &wins, steps);
    }
    if target == crate::bar::wheel::WheelTarget::Brightness {
        return crate::bar::wheel::add_brightness(hwnd, steps);
    }
    if !crate::bar::input::wheel_sets_volume(h, crate::opt(crate::Opt::WheelVolIcon) != 0) { return; }
    crate::status::add_volume(2 * steps);
    press(hwnd, VOL_I);
}
