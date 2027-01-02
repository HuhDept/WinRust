//! Main Win32 window procedure (`proc`) handling paint, timers, input, gestures, and async notifications.

use crate::*;
use std::ptr::null;
use windows_sys::Win32::{
    Foundation::*,
    Graphics::Gdi::*,
    NetworkManagement::WiFi::wlan_notification_acm_connection_complete,
    UI::{Input::KeyboardAndMouse::*, WindowsAndMessaging::*},
};
thread_local! {
    static PAUSED_POLL: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
}

pub(crate) unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        match msg {
            WM_ENDSESSION if wp != 0 => winrust_common::night_light::shutdown(),
            WM_DISPLAYCHANGE | WM_DEVICECHANGE | WM_SETTINGCHANGE => frame::forget_rate(),
            WM_SIZE if !mini::active() && wp as u32 == SIZE_MINIMIZED => {
                // There may be no final paint to stop the animation thread.
                // Leave the display rollback countdown and operation timeouts alone.
                frame::set_animating(hwnd, 60, false);
                KillTimer(hwnd, 2);
                bt::stop(); // nobody sees what it finds; the list stays for when the window is back
                PAUSED_POLL.set(true);
            }
            WM_SIZE if !mini::active() && PAUSED_POLL.replace(false) => {
                // Refresh once after restore. The handler restores its 4 s interval.
                SetTimer(hwnd, 2, 50, None);
            }
            _ => {}
        }
        if matches!(msg, WM_LBUTTONDOWN | WM_KEYDOWN | WM_MOUSEWHEEL | winrust_common::touch::WM_GESTURE) { find::let_go(); }
        if let Some(r) = mini::message(hwnd, msg, wp, lp) { return r; }
        if let Some(r) = chrome::message(hwnd, msg, wp, lp) {
            return r;
        }
        let r = handle(hwnd, msg, wp, lp);
        if !quiet(msg, wp) { stale(); }
        r
    }
}

// A read-only probe between the wheel and WM_PAINT must not evict the rows or the retained frame.
// The refresh timer and WM_NET compare the page with that frame and drop it themselves (`show_page`).
fn should_close_nav_on_killfocus(source: HWND, current: HWND, focused: HWND, text_len: i32) -> bool {
    !source.is_null() && source == current && focused != source && text_len == 0
}

fn quiet(msg: u32, wp: WPARAM) -> bool {
    matches!(msg, WM_NULL | WM_GETTEXT | WM_GETTEXTLENGTH | WM_GETICON | WM_PRINT | WM_PRINTCLIENT |
        WM_PAINT | WM_ERASEBKGND | WM_MOUSEMOVE | WM_MOUSELEAVE | WM_MOUSEWHEEL | WM_SETCURSOR |
        WM_CTLCOLOREDIT | frame::WM_ANIM_TICK | netdata::WM_NET) || (msg == WM_TIMER && (wp == 2 || wp == 4 || wp == FILL_TIMER || wp == LIST_TIMER))
}

unsafe fn handle(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        if msg == winrust_common::style::msg() {
            winrust_common::style::reload(); // the style or UI font changed: repaint in it
            frame(hwnd);
            winrust_common::icons::apply(hwnd, 1);
            if look::colors::sync() | look::caelestia::sync() {
                clamp_scroll(hwnd, 0);
                fx::FX.with_borrow_mut(|f| f.jump());
            }
            sync_ui_font_row(hwnd);
            display::sync_fields(hwnd);
            return 0;
        }
        if msg == winrust_common::shortcuts::msg() {
            winrust_common::shortcuts::reload();
            InvalidateRect(hwnd, null(), 0);
            return 0;
        }
        match msg {
            WM_ACTIVATE if wp & 0xffff == WA_INACTIVE as usize => {
                if APP.with_borrow_mut(|a| a.pick.take().is_some()) { InvalidateRect(hwnd, null(), 0); }
                DefWindowProcW(hwnd, msg, wp, lp)
            }
            WM_PAINT => {
                paint(hwnd);
                0
            }
            WM_ERASEBKGND => 1,
            winrust_common::fg::WM_FORCE => {
                winrust_common::fg::take_foreground(hwnd);
                0
            }
            winrust_common::night_light::SETTINGS_CHANGED => {
                overview::refresh_night();
                InvalidateRect(hwnd, null(), 0);
                0
            }
            WM_KILLFOCUS | WM_CANCELMODE => {
                cancel_night_drag(hwnd);
                DefWindowProcW(hwnd, msg, wp, lp)
            }
            overview::WM_SNAP => {
                overview::take(APP.with_borrow(|a| a.drag.is_some()));
                InvalidateRect(hwnd, null(), 0);
                0
            }
            WM_DISPLAYCHANGE => {
                overview::read_display();
                InvalidateRect(hwnd, null(), 0);
                0
            }
            WM_SIZE | WM_SETTINGCHANGE | WM_SYSCOLORCHANGE | WM_THEMECHANGED => {
                if msg != WM_SIZE {
                    accessibility::refresh();
                    frame(hwnd);
                }
                display::fit_text(hwnd);
                APP.with_borrow_mut(|a| a.pick = None);
                clamp_scroll(hwnd, 0);
                place_edits(hwnd, APP.with_borrow(|a| a.dpi));
                InvalidateRect(hwnd, null(), 0); // a changed theme repaints in it
                0
            }
            WM_COMMAND if wp & 0xffff == APP_SEARCH as usize && wp >> 16 == EN_CHANGE as usize && lp != 0 && GetDlgItem(hwnd, APP_SEARCH) == lp as HWND => {
                if fields::setting_app_search() {
                    return 0;
                }
                let text = edit_text(lp);
                APP.with_borrow_mut(|a| filter_apps(a, &text));
                refresh_page(hwnd);
                0
            }
            WM_COMMAND if wp & 0xffff == sidebar::NAV_SEARCH as usize && lp != 0 && GetDlgItem(hwnd, sidebar::NAV_SEARCH) == lp as HWND => {
                match (wp >> 16) as u32 {
                    EN_CHANGE => {
                        let text = edit_text(lp);
                        if !text.is_empty() && APP.with_borrow(|a| a.nav_query.is_empty()) { topbar_opts::refresh_index(); }
                        APP.with_borrow_mut(|a| (a.nav_query, a.nav_scroll, a.nav_hover) = (text, 0, None));
                        InvalidateRect(hwnd, null(), 0);
                    }
                    // left empty: the hint comes back (tag source HWND so stale killfocus cannot close a new search box)
                    EN_KILLFOCUS if GetWindowTextLengthW(lp as HWND) == 0 => _ = PostMessageW(hwnd, WM_NAV_KEY, VK_ESCAPE as usize, lp),
                    _ => {}
                }
                0
            }
            WM_NAV_KEY => {
                if lp != 0 {
                    let src = lp as HWND;
                    let current = GetDlgItem(hwnd, sidebar::NAV_SEARCH);
                    let len = if !src.is_null() && src == current { GetWindowTextLengthW(src) } else { 0 };
                    if !should_close_nav_on_killfocus(src, current, GetFocus(), len) {
                        return 0;
                    }
                }
                sidebar::key(hwnd, wp as u16);
                0
            }
            WM_CTLCOLOREDIT => {
                let t = theme();
                SetTextColor(wp as HDC, t.fg);
                let bg = if GetDlgCtrlID(lp as HWND) == PROMPT_EDIT { t.banner_field() } else { t.field() };
                SetBkColor(wp as HDC, bg);
                SetDCBrushColor(wp as HDC, bg);
                GetStockObject(DC_BRUSH) as LRESULT
            }
            WM_EDIT_KEY => {
                if lp == 0 || !APP.with_borrow(|a| a.edit == lp) { return 0; }
                if wp == VK_RETURN as usize {
                    submit_prompt(hwnd);
                } else {
                    close_prompt(hwnd);
                    APP.with_borrow_mut(|a| a.msg = None);
                    InvalidateRect(hwnd, null(), 0);
                }
                0
            }
            wifi::WM_WIFI => {
                if wp as i32 == wlan_notification_acm_connection_complete && lp != 0 {
                    let (reason, profile) = *Box::from_raw(lp as *mut (u32, String));
                    // only the connection this window started: Windows also reports its own automatic ones
                    if let Some((ssid, prof, new)) = APP.with_borrow_mut(|a| a.connecting.take_if(|c| c.1 == profile)) {
                        KillTimer(hwnd, 3);
                        let m = (reason != 0).then(|| {
                            if new {
                                wifi::forget(&prof); // a wrong password is not kept: the next click asks again
                            }
                            trf!("rust_settings.could_not_connect_to_2", ssid, wifi::reason_text(reason))
                        });
                        APP.with_borrow_mut(|a| a.msg = m);
                    }
                }
                if APP.with_borrow(|a| a.page == NET_PAGE) {
                    refresh_page(hwnd);
                }
                0
            }
            WM_NOTE => {
                let m = *Box::from_raw(lp as *mut String);
                APP.with_borrow_mut(|a| a.msg = Some(m));
                SetTimer(hwnd, MSG_TIMER, MSG_MS, None);
                wall::lock::sync_row();
                refresh_page(hwnd);
                0
            }
            netdata::WM_NET => {
                net_arrived(hwnd);
                0
            }
            // one page a tick: input and painting go on in between
            WM_TIMER if wp == FILL_TIMER => {
                let next = APP.with_borrow(|a| (0..a.pages.len()).find(|&i| a.pages[i].rows.is_empty() && !matches!(i, APPS_PAGE | DEFAULT_APPS_PAGE) && !a.filled.contains(&i)));
                match next {
                    Some(i) => {
                        APP.with_borrow_mut(|a| a.filled.push(i)); // one that stays empty is not asked again
                        fill(i);
                    }
                    None => {
                        KillTimer(hwnd, FILL_TIMER);
                        export::soon(hwnd);
                    }
                }
                0
            }
            WM_TIMER if wp == LIST_TIMER => {
                KillTimer(hwnd, LIST_TIMER);
                export::save();
                0
            }
            WM_REFRESH => {
                if let Some(m) = bt::take_note() {
                    APP.with_borrow_mut(|a| a.msg = Some(m));
                    SetTimer(hwnd, MSG_TIMER, MSG_MS, None);
                }
                wall::lock::sync_row();
                refresh_page(hwnd);
                if wp == 0 { // see `ping_page`
                    overview::refresh();
                }
                0
            }
            frame::WM_ANIM_TICK => {
                if frame::ack_tick() { draw::invalidate_scroll(hwnd); }
                0
            }
            WM_TIMER if wp == MSG_TIMER => {
                if bt::pin_shown() {
                    return 0;
                }
                KillTimer(hwnd, MSG_TIMER);
                let cleared = APP.with_borrow_mut(|a| a.prompt.is_none() && a.connecting.is_none() && a.msg.take().is_some());
                if cleared {
                    InvalidateRect(hwnd, null(), 0);
                }
                0
            }
            WM_TIMER if wp == 3 => {
                KillTimer(hwnd, 3);
                if let Some((ssid, ..)) = APP.with_borrow_mut(|a| a.connecting.take()) {
                    APP.with_borrow_mut(|a| a.msg = Some(trf!("rust_settings.did_not_answer_in_30_s", ssid)));
                    InvalidateRect(hwnd, null(), 0);
                }
                0
            }
            WM_TIMER if wp == 4 => {
                if APP.with_borrow(|a| a.pick.as_ref().is_none_or(|pk| pk.t0.elapsed().as_millis() > u128::from(popup::OPEN_MS + 40))) {
                    KillTimer(hwnd, 4);
                } else {
                    winrust_common::frames::next(hwnd, 4);
                }
                InvalidateRect(hwnd, null(), 0);
                0
            }
            WM_MOUSEWHEEL => on_wheel(hwnd, wp, lp),
            winrust_common::touch::WM_GESTURENOTIFY => {
                winrust_common::touch::allow_vertical_pan(hwnd);
                DefWindowProcW(hwnd, msg, wp, lp)
            }
            winrust_common::touch::WM_GESTURE => on_gesture(hwnd, wp, lp),
            WM_TIMER if wp == 2 => on_refresh_timer(hwnd),
            WM_TIMER if wp == 1 => {
                // the countdown of an unconfirmed display change: at 0 it goes back by itself
                if APP.with_borrow_mut(|a| (a.pending > 0).then(|| a.pending -= 1).is_some_and(|_| a.pending == 0)) {
                    finish_confirm(hwnd, false);
                } else {
                    InvalidateRect(hwnd, null(), 0);
                }
                0
            }
            WM_MOUSEMOVE => on_mousemove(hwnd, lp),
            WM_MOUSELEAVE => {
                let back = fx::FX.with_borrow_mut(|f| std::mem::take(&mut f.back_hover));
                let (cleared, nav) = APP.with_borrow_mut(|a| (a.hover.take().is_some(), a.nav_hover.take().is_some()));
                if cleared || back {
                    InvalidateRect(hwnd, null(), 0);
                } else if nav {
                    let mut rc = RECT::default();
                    GetClientRect(hwnd, &mut rc);
                    draw::invalidate_sidebar(hwnd, rc);
                }
                0
            }
            WM_LBUTTONUP => on_lbuttonup(hwnd),
            WM_CAPTURECHANGED => on_capture_lost(hwnd),
            WM_LBUTTONDOWN => on_lbuttondown(hwnd, lp),
            WM_RBUTTONUP => {
                wifi_menu(hwnd, (lp & 0xFFFF) as i16 as i32, (lp >> 16) as i16 as i32);
                0
            }
            WM_KEYDOWN if lp & (1 << 30) != 0 && matches!(wp as u16, VK_SPACE | VK_RETURN)
                && APP.with_borrow(|a| !a.home && a.page == MENU_PAGE) => 0,
            WM_KEYDOWN => on_keydown(hwnd, wp),
            // Alt+Left and the back button of a mouse or keyboard go back like Backspace, as in the Settings of Windows
            WM_SYSKEYDOWN if wp == VK_LEFT as usize => on_keydown(hwnd, VK_BACK as usize),
            WM_APPCOMMAND if goes_back(lp) => {
                on_keydown(hwnd, VK_BACK as usize);
                1
            }
            WM_CHAR => { pick_keys::letter(hwnd, wp); 0 }
            WM_DPICHANGED => display::dpi_changed(hwnd, wp, lp),
            WM_ASK_DIALOG => {
                rows::handle_ask_dialog(hwnd);
                0
            }
            WM_DESTROY => {
                rows::drain_ask_dialogs();
                winrust_common::window_memory::save(hwnd, "settings");
                frame::shutdown();
                KillTimer(hwnd, 4);
                draw::clear_caches();
                // closed during the countdown: nobody confirmed the new display settings
                if APP.with_borrow(|a| a.pending > 0) {
                    display::revert();
                }
                PostQuitMessage(0);
                0
            }
            _ => DefWindowProcW(hwnd, msg, wp, lp),
        }
    }
}

#[test]
fn probes_preserve_the_frame_but_data_and_layout_changes_do_not() {
    for msg in [WM_MOUSEWHEEL, WM_GETTEXT, WM_GETTEXTLENGTH, WM_NULL, WM_GETICON,
                WM_PRINT, WM_PRINTCLIENT, WM_PAINT, frame::WM_ANIM_TICK, netdata::WM_NET] {
        assert!(quiet(msg, 0));
    }
    assert!(quiet(WM_TIMER, 2), "the refresh compares the page itself");
    for msg in [WM_COMMAND, WM_SIZE, WM_SETTINGCHANGE, WM_DISPLAYCHANGE, WM_DPICHANGED, WM_TIMER] {
        assert!(!quiet(msg, 1));
    }
}

#[test]
fn empty_nav_killfocus_ignores_stale_or_refocused_edit() {
    let old = 0x100usize as HWND;
    let fresh = 0x200usize as HWND;
    let parent = 0x300usize as HWND;
    assert!(should_close_nav_on_killfocus(old, old, parent, 0));
    assert!(!should_close_nav_on_killfocus(std::ptr::null_mut(), old, parent, 0));
    assert!(!should_close_nav_on_killfocus(old, std::ptr::null_mut(), parent, 0));
    assert!(!should_close_nav_on_killfocus(old, fresh, fresh, 0));
    assert!(!should_close_nav_on_killfocus(old, old, old, 0));
    assert!(!should_close_nav_on_killfocus(old, old, parent, 3));
}
