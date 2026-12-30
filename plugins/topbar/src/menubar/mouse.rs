//! The mouse on the top bar: the dock's own actions, with the menus they open brought under this bar.

use super::*;

thread_local! {
    static HELD: RefCell<Option<String>> = const { RefCell::new(None) }; // the tray icon pressed
}

/// The element at `x`.
pub(super) unsafe fn hit(hwnd: HWND, x: i32) -> i32 {
    if (0..left::logo().1).contains(&x) {
        return LOGO; // it reaches the screen's corner
    }
    if let Some(h) = unread::hit(x) { return h; }
    let mut c: RECT = zeroed();
    GetClientRect(hwnd, &mut c);
    if let Some(h) = title::hit(x, c.right) { return h; }
    as_group(|| {
        let l = group_layout(hwnd);
        if speed::at(&l).is_some_and(|(a, b)| (a..b).contains(&x)) {
            return SPEED;
        }
        // so does what stands at the other end: the clock, or the bell when the clock is elsewhere
        let end = if clock_place::now() == clock_place::ClockPlace::Right { l.clock.1 } else { mac::bell_x(&l) + mac::bell_w() };
        if (l.clock.0..l.clock.1).contains(&x) { return CLOCK; }
        crate::buttons::hit(hwnd, x.min(end - 1), 0)
    })
}

/// The cell of the element `h`, for its tip.
pub(super) unsafe fn cell(hwnd: HWND, h: i32) -> Option<RECT> {
    let mut c: RECT = zeroed();
    GetClientRect(hwnd, &mut c);
    as_group(|| {
        let l = layout(c.right);
        let st = mac::status().0;
        let end = st.dev_cut.min(st.w);
        let sys = |a: i32, b: i32| (l.sys.0 + a, l.sys.0 + b);
        let (left, right) = match h {
            LANG => sys(0, st.lang),
            WIFI_I => sys(st.pill, st.cuts.0),
            VOL_I => sys(st.cuts.0.max(st.pill), st.cuts.1.min(end)),
            BAT_I => sys(st.cuts.1.min(end), end),
            DEV_I => sys(end, st.w),
            BELL => (mac::bell_x(&l), mac::bell_x(&l) + mac::bell_w()),
            CLOCK => l.clock,
            SPEED => speed::at(&l)?,
            h if unread::is(h) => return None,
            TAPP..=-900 => {
                let left = l.apps.0 + (h - TAPP - i32::from(!tray::chevron_shown())).max(0) * sc(24);
                (left, left + sc(24))
            }
            _ => return None,
        };
        Some(RECT { left, right, ..c })
    })
}

unsafe fn hover(hwnd: HWND, h: i32) {
    if STATE.with_borrow_mut(|s| std::mem::replace(&mut s.hot, h)) == h {
        return tray::hover::moved(hwnd);
    }
    if h == VOL_I { fly::read_mixer_ahead(); }
    tray::hover::leave(hwnd);
    InvalidateRect(hwnd, null(), 0);
    if fly::any_open() {
        return title::slide(hwnd, h);
    }
    let Some(cell) = cell(hwnd, h).filter(|_| h != SPEED) else { return }; // the speed says itself what it is
    let icon = usize::try_from(h - TAPP - 1).ok().and_then(|k| tray::bar_idx().get(k).copied()).filter(|_| h < TAPP + 100);
    tray::hover::start(hwnd, icon, if icon.is_none() { h } else { NONE }, cell);
}

unsafe fn press(hwnd: HWND, h: i32) {
    STATE.with_borrow_mut(|s| s.press = (h, now_ms()));
    InvalidateRect(hwnd, null(), 0);
}

unsafe fn press_at(hwnd: HWND, x: i32, left: bool) {
    let h = hit(hwnd, x);
    HELD.set(None);
    if h == NONE {
        if left && fly::any_open() { return fly::close(); }
        if left { title::empty(hwnd, x); }
        return;
    }
    press(hwnd, h);
    if title::is(h) { return title::press(hwnd, h, left); }
    // a tray icon's click waits for the release, as on the dock
    if let Some(key) = tray_key(h).filter(|_| left) {
        if fly::any_open() { fly::close(); }
        return HELD.set(Some(key));
    }
    if left && unread::click(h) {
        if fly::any_open() { fly::close(); }
        return;
    }
    let cx = barmon::left() + x;
    if h == SPEED || unread::is(h) {

        if left { fly::toggle(fly::Kind::Net); } else { fly::menu_on(hwnd, cx, true, || fly::context_menu(cx)); }
    } else if h != LOGO {
        fly::menu_on(hwnd, cx, true, || click(h, left, !left));
    } else if fly::is_open(fly::Kind::Menu) {
        fly::close(); // a second click closes it
    } else if left {
        fly::menu_on(hwnd, cx, true, || left::menu(cx));
    }
}

unsafe fn right_click(hwnd: HWND, x: i32) {
    let (h, cx) = (hit(hwnd, x), barmon::left() + x);
    if h != NONE {
        press(hwnd, h);
    }
    if title::right(hwnd, h) { return; }
    fly::menu_on(hwnd, cx, true, || match h {
        h if h == NONE || title::is(h) || h == SPEED || unread::is(h) => fly::context_menu(cx),
        LOGO => start_menu(cx),
        BELL => bell_menu(cx),
        CLOCK => clock_menu(cx),
        _ => click(h, false, false),
    });
}

pub(super) unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let x = (lp & 0xffff) as i16 as i32;
    if matches!(msg, WM_MOUSELEAVE | WM_LBUTTONDOWN | WM_MBUTTONDOWN | WM_RBUTTONDOWN) {
        tray::hover::leave(hwnd);
    }
    if matches!(msg, WM_LBUTTONDOWN | WM_MBUTTONDOWN | WM_RBUTTONDOWN) { thumbs::hide_preview(); }
    match msg {
        WM_PAINT => draw::paint(hwnd),
        WM_ERASEBKGND => return 1,
        WM_MOUSEACTIVATE => return 3, // MA_NOACTIVATE: the app in use keeps the focus
        WM_TIMER if wp == FRAME_TIMER => {
            KillTimer(hwnd, wp);
            InvalidateRect(hwnd, null(), 0);
        }
        WM_TIMER if wp == WALL_TIMER => refresh(hwnd),
        WM_SETTINGCHANGE if wp == 0x14 => _ = SetTimer(hwnd, WALL_TIMER, 700, None), // the wallpaper, once it is on screen
        WM_DISPLAYCHANGE => refresh(hwnd),
        WM_MOUSEMOVE if title::drag() => {}
        WM_MOUSEMOVE => {
            let mut tme = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
            TrackMouseEvent(&mut tme);
            hover(hwnd, hit(hwnd, x));
        }
        WM_MOUSELEAVE => {
            STATE.with_borrow_mut(|s| s.hot = NONE);
            InvalidateRect(hwnd, null(), 0);
        }
        WM_LBUTTONDOWN | WM_MBUTTONDOWN => press_at(hwnd, x, msg == WM_LBUTTONDOWN),
        WM_LBUTTONUP => {
            let h = hit(hwnd, x);
            if title::release(h) { return 0; }
            if HELD.take().is_some_and(|k| tray_key(h) == Some(k)) {
                click(h, true, false);
            }
        }
        WM_RBUTTONDOWN => right_click(hwnd, x),
        WM_MOUSEWHEEL => {
            let steps = bar_input::wheel_notches(NONE, wp);
            if steps != 0 {
                add_volume(2 * steps);
                press(hwnd, VOL_I);
            }
        }
        _ => return DefWindowProcW(hwnd, msg, wp, lp),
    }
    0
}
