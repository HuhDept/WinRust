//! topbar: mouse, wheel, button drag, and capture handlers for the main bar window.
//! (split out of main.rs; shares its items through `super::*`).

use crate::*;

thread_local! {
    static WHEEL_REST: Cell<(i32, i32)> = const { Cell::new((NONE, 0)) }; // see wheel_steps
    static TRAY_RPRESS: Cell<Option<(usize, u32, [u8; 16])>> = const { Cell::new(None) }; // tray icon (hwnd, uid, guid) awaiting WM_RBUTTONUP
}

unsafe fn cancel_tray_rpress(hwnd: HWND) {
    if TRAY_RPRESS.take().is_some() && GetCapture() == hwnd {
        ReleaseCapture();
    }
}

/// Whole notches (up is positive) a wheel message completes. A touchpad or a free-spinning wheel sends many messages of less
/// than a notch each: `rest` keeps what is left over, until the wheel turns back or starts on the other target
/// (the Task View button, an app's button, or NONE: the volume).
fn wheel_steps(rest: &mut (i32, i32), target: i32, delta: i32) -> i32 {
    if rest.0 != target || rest.1.signum() * delta < 0 {
        *rest = (target, 0);
    }
    let sum = rest.1 + delta;
    rest.1 = sum % WHEEL_DELTA as i32;
    sum / WHEEL_DELTA as i32
}

/// `wheel_steps` of a WM_MOUSEWHEEL, for the bars on the other monitors too.
pub(crate) fn wheel_notches(target: i32, wp: WPARAM) -> i32 {
    let mut rest = WHEEL_REST.get();
    let steps = wheel_steps(&mut rest, target, (wp >> 16) as i16 as i32);
    WHEEL_REST.set(rest);
    steps
}

/// Whether the wheel over `hot` changes the volume: anywhere the wheel has no other use, or over the sound icon only (#3244).
pub(crate) fn wheel_sets_volume(hot: i32, icon_only: bool) -> bool {
    !icon_only || hot == VOL_I
}

/// App-button wheel behavior: minimize/restore/maximize (`Window`) or cycle grouped windows (`Cycle`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WheelApp {
    Window,
    Cycle,
}

/// Chooses the wheel action for a hovered app button with `win_count` open windows.
/// `WheelWindow` takes precedence; otherwise grouped buttons (`win_count > 1`) cycle unless `NoWheelCycle` is set.
pub(crate) fn wheel_app_action(win_count: usize, wheel_window: bool, no_wheel_cycle: bool) -> Option<WheelApp> {
    if wheel_window && win_count > 0 {
        Some(WheelApp::Window)
    } else if !wheel_window && !no_wheel_cycle && win_count > 1 {
        Some(WheelApp::Cycle)
    } else {
        None
    }
}

pub(crate) unsafe fn run_wheel_app(action: WheelApp, wins: &[HWND], steps: i32) {
    match action {
        WheelApp::Window => wheel_window(wins, steps),
        WheelApp::Cycle => wheel_cycle(wins, steps),
    }
}

#[cfg(test)]
#[test]
fn the_wheel_can_be_kept_to_the_sound_icon() {
    for hot in [NONE, 0, 3, TAPP, TAPP + 1, WIFI_I, BAT_I, CLOCK] {
        assert!(wheel_sets_volume(hot, false));
        assert!(!wheel_sets_volume(hot, true));
    }
    assert!(wheel_sets_volume(VOL_I, false) && wheel_sets_volume(VOL_I, true));
}

/// How long the pointer rests on a button, in ms: until its previews or its tip, and in the Mac dock, where that is the
/// app's name, from the name to the previews. By PreviewDelay: 0 normal, 1 short, 2 long.
pub(crate) fn hover_ms(delay: u32, dock: bool) -> (u32, u32) {
    match (delay, dock) {
        (1, false) => (200, 0),
        (1, true) => (200, 200),
        (2, false) => (900, 0),
        (2, true) => (600, 1400),
        (_, false) => (450, 0),
        (_, true) => (380, 900),
    }
}

#[cfg(test)]
#[test]
fn hover_delay_is_unchanged_by_default_and_ordered() {
    assert_eq!(hover_ms(0, false), (450, 0));
    assert_eq!(hover_ms(0, true), (380, 900));
    assert_eq!(hover_ms(7, true), hover_ms(0, true)); // an unknown value in the file
    for dock in [false, true] {
        let total = |delay| { let (first, then) = hover_ms(delay, dock); first + then };
        assert!(total(1) < total(0) && total(0) < total(2));
    }
}

pub(super) unsafe fn on_input(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) {
    match msg {
        WM_MOUSEMOVE => {
            if dim::amount(hwnd) > 0 {
                dim::wake(BAR.load(Relaxed) as HWND);
            }
            let x = (lp & 0xffff) as i16 as i32;
            let y = (lp >> 16) as i16 as i32;
            let dragging = BUTTON_DRAG.with_borrow(|d| d.as_ref().is_some_and(|d| d.moved));
            let h = if dragging { NONE } else { hit(hwnd, x, y) };
            let moving = BUTTON_DRAG.with_borrow_mut(|d| d.as_mut()?.track(x, y, || button_key(h)));
            if let Some(from) = moving {
                if !arrange::locked()
                    && let Some(to) = drag_target(hwnd, x, y) { reorder_buttons(from, to); }
                hide_tip(hwnd);
                InvalidateRect(hwnd, null(), 0);
                return;
            }
            let mut tme = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
            TrackMouseEvent(&mut tme);
            if HOT.replace(h) != h {
                if h == VOL_I { fly::read_mixer_ahead(); }
                HOT_TASKVIEW.store(h == TASKVIEW, Relaxed);
                tray::hover::leave(hwnd);
                // the previews stay: the way up to them leaves the app's button, often across a neighbour's. They
                // close by themselves a moment after the pointer has left both them and their app (thumbs: timer 1)
                hide_tip(hwnd);
                KillTimer(hwnd, 42);
                if (TAPP + 1..TAPP + 100).contains(&h) || matches!(h, TAPP | LANG | WIFI_I | VOL_I | BAT_I | DEV_I | CLOCK | BELL) {
                    tray::hover::primary(hwnd, h);
                } else if h != NONE {
                    // the Mac shows an app's name at once; its windows' previews only when the pointer rests
                    SetTimer(hwnd, 2, hover_ms(opt(Opt::PreviewDelay), mac_dock()).0, None);
                }
                InvalidateRect(hwnd, null(), 0);
            } else { tray::hover::moved(hwnd); }
        }
        WM_MOUSELEAVE => {
            tray::hover::leave(hwnd);
            hide_tip(hwnd);
            KillTimer(hwnd, 42); // (not the previews: they are above the dock, and the pointer leaves it to reach them)
            HOT.set(-1);
            HOT_TASKVIEW.store(false, Relaxed);
            InvalidateRect(hwnd, null(), 0);
        }
        // the wheel on the Task View button goes through the virtual desktops (#367), with Explorer's own shortcuts
        WM_MOUSEWHEEL => {
            let hot = HOT.get();
            let desktops = hot == TASKVIEW && !find_other("Shell_TrayWnd").is_null();
            // on an app's button it works the app's window (#1927) when chosen, or cycles grouped windows unless disabled; a pin that is not running has none
            let (wheel_win, no_cycle) = (wheel_window_enabled(), opt(Opt::NoWheelCycle) != 0);
            let wins = if hot > 0 && (wheel_win || !no_cycle) { BTNS.with_borrow(|b| b.get(hot as usize).map(|b| b.wins.clone())).unwrap_or_default() } else { Vec::new() };
            let app_action = wheel_app_action(wins.len(), wheel_win, no_cycle);
            let mut bar_rect: RECT = zeroed();
            GetWindowRect(hwnd, &mut bar_rect);
            let (wx, wy) = ((lp & 0xffff) as i16 as i32, ((lp >> 16) & 0xffff) as i16 as i32);
            let target = super::wheel::wheel_target(wx, wy, bar_rect, vert(), hot != VOL_I && opt(Opt::WheelBright) != 0);
            let key = if desktops || app_action.is_some() {
                hot
            } else if target == super::wheel::WheelTarget::Brightness {
                super::wheel::WHEEL_BRIGHT_KEY
            } else {
                NONE
            };
            let steps = wheel_notches(key, wp);
            if steps == 0 {
                return;
            }
            if desktops {
                return step_desktops(-steps as isize);
            }
            if let Some(action) = app_action {
                KillTimer(hwnd, 2);
                hide_tip(hwnd);
                thumbs::hide_preview();
                return run_wheel_app(action, &wins, steps);
            }
            if target == super::wheel::WheelTarget::Brightness {
                KillTimer(hwnd, 2);
                super::wheel::add_brightness(hwnd, steps);
                return;
            }
            if !wheel_sets_volume(HOT.get(), opt(Opt::WheelVolIcon) != 0) { return; }
            add_volume(2 * steps); // wheel anywhere else on the bar = volume
            press(VOL_I); // the speaker flashes so it is clear what the wheel changed
            KillTimer(hwnd, 2);
            if !fly::any_open() && show_tip(vol_tip(), tip_cx(&bar_layout(hwnd), VOL_I), false) {
                SetTimer(hwnd, 6, 1200, None); // and the level shows above it for a moment
            }
            InvalidateRect(hwnd, null(), 0);
        }
        WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN => {
            tray::hover::leave(hwnd);
            cancel_tray_rpress(hwnd);
            let x = (lp & 0xffff) as i16 as i32;
            let y = (lp >> 16) as i16 as i32;
            let h = hit(hwnd, x, y);
            // Fire tray right-click menus on WM_RBUTTONUP (matching Explorer and second/wnd.rs) so the
            // physical button is released before Qt tracks its popup menu (#5127).
            if msg == WM_RBUTTONDOWN
                && let Some(owner) = tray::tray_owner(h)
            {
                TRAY_RPRESS.set(Some(owner));
                SetCapture(hwnd);
                hide_tip(hwnd);
                thumbs::hide_preview();
                press(h);
                InvalidateRect(hwnd, null(), 0);
                return;
            }
            if msg == WM_LBUTTONDOWN
                && let Some(button) = button_key(h) {
                    if fly::any_open() { fly::close(); }
                    let grab = if vert() { 0 } else { (x - bar_layout(hwnd).btn_pos(h)).clamp(0, bar_layout(hwnd).bw) };
                    BUTTON_DRAG.set(Some(ButtonDrag { button, new_instance: shift_click(msg, wp), start_x: x, start_y: y, moved: false, grab, cur_x: x }));
                    SetCapture(hwnd);
                    hide_tip(hwnd);
                    thumbs::hide_preview();
                    press(h);
                    InvalidateRect(hwnd, null(), 0);
                    return;
                }
            // a tray icon can be dragged to another place (#821): its click waits for the release
            if msg == WM_LBUTTONDOWN && GetAsyncKeyState(VK_CONTROL as i32) >= 0
                && let Some(key) = tray_key(h) {
                    if fly::any_open() { fly::close(); }
                    TRAY_DRAG.set(Some(key));
                    SetCapture(hwnd);
                    hide_tip(hwnd);
                    press(h);
                    InvalidateRect(hwnd, null(), 0);
                    return;
                }
            hide_tip(hwnd);
            thumbs::hide_preview();
            if h != NONE {
                press(h);
            }
            if h == NONE {
                crate::menu_dismiss::dismiss_foreign_menu(hwnd);
            }
            if h == NONE && msg == WM_RBUTTONDOWN {
                fly::context_menu(bar_click_axis(vert(), if vert() { crate::barmon::top() } else { bar_x_w().0 }, x, y)); // right click on an empty spot
            } else if h == NONE && msg == WM_LBUTTONDOWN {
                if fly::any_open() { fly::close(); }
            } else if h >= 1 && msg == WM_RBUTTONDOWN {
                clear_toggle();
                app_menu(hwnd, h);
            } else {
                click(h, msg == WM_LBUTTONDOWN, msg == WM_MBUTTONDOWN);
            }
            InvalidateRect(hwnd, null(), 0);
        }
        WM_LBUTTONUP => {
            if let Some(key) = TRAY_DRAG.take() {
                ReleaseCapture();
                let h = hit(hwnd, (lp & 0xffff) as i16 as i32, (lp >> 16) as i16 as i32);
                if let Some(target) = tray_key(h) {
                    if target == key { click(h, true, false); } else { drag_shown(&key, &target); }
                    InvalidateRect(hwnd, null(), 0);
                }
            }
            let drag = BUTTON_DRAG.take();
            if let Some(drag) = drag {
                ReleaseCapture();
                let target = hit(hwnd, (lp & 0xffff) as i16 as i32, (lp >> 16) as i16 as i32);
                if drag.moved {
                    clear_toggle();
                    if !arrange::locked() { // "Lock the taskbar" stops the buttons from being dragged into a new order
                        if let Some(to) = drag_target(hwnd, (lp & 0xffff) as i16 as i32, (lp >> 16) as i16 as i32) { reorder_buttons(drag.button, to); }
                        save_button_order();
                    }
                } else if button_key(target).as_ref() == Some(&drag.button) {
                    if drag.new_instance { clear_toggle(); launch_instance(drag.button); } else { click(target, true, false); }
                }
                InvalidateRect(hwnd, null(), 0);
            }
        }
        WM_RBUTTONUP => {
            if let Some(pressed) = TRAY_RPRESS.take() {
                if GetCapture() == hwnd { ReleaseCapture(); }
                let h = hit(hwnd, (lp & 0xffff) as i16 as i32, (lp >> 16) as i16 as i32);
                if tray::tray_owner(h) == Some(pressed) {
                    click(h, false, false);
                    InvalidateRect(hwnd, null(), 0);
                }
            }
        }
        WM_CAPTURECHANGED => { TRAY_DRAG.take(); cancel_tray_rpress(hwnd); if BUTTON_DRAG.take().is_some_and(|d| d.moved) { save_button_order(); } }
        _ => {}
    }
}

#[cfg(test)]
mod wheel_tests {
    use super::{NONE, TASKVIEW};

    #[test]
    fn small_wheel_deltas_add_up_to_whole_notches() {
        let steps = |deltas: &[(i32, i32)]| {
            let mut rest = (NONE, 0);
            deltas.iter().map(|&(target, delta)| super::wheel_steps(&mut rest, target, delta)).sum::<i32>()
        };
        assert_eq!(steps(&[(NONE, 10); 12]), 1); // a touchpad's swipe
        assert_eq!(steps(&[(NONE, -10); 40]), -3);
        assert_eq!(steps(&[(NONE, 120)]), 1); // an ordinary mouse
        assert_eq!(steps(&[(TASKVIEW, -240)]), -2); // two notches in one message
        assert_eq!(steps(&[(NONE, 0)]), 0);
        assert_eq!(steps(&[(NONE, 100), (NONE, -120)]), -1); // turned back
        assert_eq!(steps(&[(NONE, 100), (TASKVIEW, 100)]), 0); // over to the Task View button
        assert_eq!(steps(&[(1, 100), (2, 100), (2, 20)]), 1); // from one app's button to the next
        // crossing between the brightness half and the volume half drops leftover touchpad remainder (#3271)
        assert_eq!(steps(&[(crate::bar::wheel::WHEEL_BRIGHT_KEY, 100), (NONE, 100)]), 0);
        assert_eq!(steps(&[(NONE, 100), (crate::bar::wheel::WHEEL_BRIGHT_KEY, 100)]), 0);
        assert_eq!(steps(&[(NONE, 100), (crate::bar::wheel::WHEEL_BRIGHT_KEY, 60), (crate::bar::wheel::WHEEL_BRIGHT_KEY, 60)]), 1);
    }

    #[test]
    fn wheel_app_action_routes_grouped_cycle_and_respects_precedence() {
        use super::{WheelApp, wheel_app_action};
        // unopened pin: always falls through
        assert_eq!(wheel_app_action(0, false, false), None);
        assert_eq!(wheel_app_action(0, true, false), None);
        // single window: only WheelWindow claims it
        assert_eq!(wheel_app_action(1, false, false), None);
        assert_eq!(wheel_app_action(1, false, true), None);
        assert_eq!(wheel_app_action(1, true, false), Some(WheelApp::Window));
        // grouped button: WheelWindow wins, else Cycle when NoWheelCycle is off
        assert_eq!(wheel_app_action(2, false, false), Some(WheelApp::Cycle));
        assert_eq!(wheel_app_action(3, false, true), None);
        assert_eq!(wheel_app_action(2, true, false), Some(WheelApp::Window));
        assert_eq!(wheel_app_action(2, true, true), Some(WheelApp::Window));
    }
}
