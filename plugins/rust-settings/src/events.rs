//! Window messages: the wheel, touch, the periodic refresh, and the end of a drag.

use crate::*;
use std::ptr::null;
use winrust_common::touch::WM_GESTURE;

/// Never let Enter apply an invisible old selection after a wheel or touch scroll.
fn scroll_pick(pk: &mut Pick, steps: i32) {
    let max = pk.items.len().saturating_sub(pk.visible);
    let top = pk.top.saturating_add_signed(steps as isize).min(max);
    if top != pk.top {
        pk.hover = pk.hover.and_then(|i| i.checked_sub(pk.top)).filter(|&i| i < pk.visible).map(|i| top + i);
        pk.top = top;
    }
}

/// Scrolls the open list, the sidebar or the page.
pub(crate) unsafe fn on_wheel(hwnd: HWND, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        if APP.with_borrow(|a| a.pick.is_some()) {
            // the wheel scrolls an open list instead of the page
            let by = fx::FX.with_borrow_mut(|f| f.wheel_by((wp >> 16) as i16, 1));
            APP.with_borrow_mut(|a| {
                if let Some(pk) = a.pick.as_mut() {
                    scroll_pick(pk, by);
                }
            });
            InvalidateRect(hwnd, null(), 0);
            return 0;
        }
        let delta = (wp >> 16) as i16;
        let on_sidebar = {
            let mut pt = POINT { x: lp as i16 as i32, y: (lp >> 16) as i16 as i32 };
            ScreenToClient(hwnd, &mut pt);
            let dpi = APP.with_borrow(|a| a.dpi.max(1));
            pt.x >= 0 && pt.x < SIDE * dpi / 96
        };
        if on_sidebar {
            let mut rc: RECT = std::mem::zeroed();
            GetClientRect(hwnd, &mut rc);
            let step = fx::FX.with_borrow_mut(|f| f.wheel_by(delta, sidebar::NAV_STEP));
            APP.with_borrow_mut(|a| {
                let max = sidebar::max_scroll(&sidebar::entries(&a.pages, &a.nav_query), rc.bottom * 96 / a.dpi.max(1));
                a.nav_scroll = (a.nav_scroll + step).clamp(0, max);
                a.nav_hover = None;
            });
            draw::invalidate_sidebar(hwnd, rc);
        } else {
            let by = fx::FX.with_borrow_mut(|f| f.wheel(delta));
            APP.with_borrow_mut(|a| a.hover = None);
            clamp_scroll(hwnd, by);
            draw::invalidate_scroll(hwnd);
        }
        0
    }
}

/// A finger dragged over the open list or the page.
pub(crate) unsafe fn on_gesture(hwnd: HWND, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        if APP.with_borrow(|a| a.pick.is_some()) {
            let step = (PICK_ROW * APP.with_borrow(|a| a.dpi.max(96)) / 96).max(1);
            return if let Some(steps) = winrust_common::touch::vertical_pan_steps(hwnd, lp, step) {
                if steps != 0 {
                    APP.with_borrow_mut(|a| {
                        if let Some(pk) = a.pick.as_mut() {
                            scroll_pick(pk, steps);
                        }
                    });
                    InvalidateRect(hwnd, null(), 0);
                }
                0
            } else {
                DefWindowProcW(hwnd, WM_GESTURE, wp, lp)
            };
        }
        let dpi = APP.with_borrow(|a| a.dpi.max(96) as u32);
        if let Some(dy) = winrust_common::touch::vertical_pan_logical(hwnd, lp, dpi) {
            if dy != 0 {
                APP.with_borrow_mut(|a| a.hover = None);
                clamp_scroll(hwnd, dy);
                InvalidateRect(hwnd, null(), 0);
            }
            0
        } else {
            DefWindowProcW(hwnd, WM_GESTURE, wp, lp)
        }
    }
}

/// Whether the 4 s refresh timer should trigger a periodic Wi-Fi scan.
/// Only while the window is visible on the Network page (not minimized, not on Home), about every 32 s.
pub(crate) fn should_periodic_wifi_scan(iconic: bool, home: bool, page: usize, tick: u32) -> bool {
    !iconic && !home && page == NET_PAGE && tick.is_multiple_of(8)
}

/// Every 4 s: what changes by itself is read again.
pub(crate) unsafe fn on_refresh_timer(hwnd: HWND) -> LRESULT {
    unsafe {
        // KillTimer does not discard an already queued WM_TIMER.
        let iconic = IsIconic(hwnd) != 0;
        if iconic {
            KillTimer(hwnd, 2);
            return 0;
        }
        let (page, home, n) = APP.with_borrow_mut(|a| {
            a.ticks += 1;
            (a.page, a.home, a.ticks)
        });
        if should_periodic_wifi_scan(iconic, home, page, n) {
            wifi::scan(); // about every 32 s; the result arrives as an event
        }
        if (page == BT_PAGE && !home) || n % 8 == 0 {
            bt::poll(ping);
        }
        if page == NET_PAGE && !home && n % 2 == 0 {
            hotspot::poll(ping);
        }
        overview::refresh();
        if display::internal() {
            bright::refresh(ping); // the keys and the bar change it too; a monitor on a cable is not polled
        }
        // not in the middle of a scroll: reading the rows would stall a frame
        if page != APPS_PAGE && !home && !fx::FX.with_borrow(|f| f.moving()) {
            poll_page(hwnd); // the pages whose values change by themselves
        } else {
            stale();
        }
        SetTimer(hwnd, 2, 4000, None);
        0
    }
}

pub(crate) unsafe fn cancel_night_drag(hwnd: HWND) {
    if APP.with_borrow(|a| a.drag.as_ref().is_some_and(|d| d.dial == Dial::Night)) {
        unsafe {
            on_capture_lost(hwnd);
            if GetCapture() == hwnd { ReleaseCapture(); }
        }
    }
}

/// The mouse went to another window in the middle of a drag (Alt+Tab, a message): the drag ends, and a display goes back.
pub(crate) unsafe fn on_capture_lost(hwnd: HWND) -> LRESULT {
    winrust_common::night_light::end_drag();
    let held = APP.with_borrow_mut(|a| [a.drag.take().is_some(), a.thumb.take().is_some(), a.nav_thumb.take().is_some(), a.arr.take().is_some()].contains(&true));
    if held {
        unsafe { InvalidateRect(hwnd, null(), 0) };
    }
    0
}

/// Lets go of a slider, the scroll thumb or a display of the arrangement picture.
pub(crate) unsafe fn on_lbuttonup(hwnd: HWND) -> LRESULT {
    winrust_common::night_light::end_drag();
    unsafe {
        let dropped = APP.with_borrow_mut(|a| {
            if a.nav_thumb.take().is_some() || a.drag.is_some() { InvalidateRect(hwnd, null(), 0); }
            (a.drag, a.thumb) = (None, None);
            a.arr.take().map(|d| (d, a.layout.clone()))
        });
        ReleaseCapture(); // sends WM_CAPTURECHANGED at once: what is dropped is taken before it
        if let Some((d, mons)) = dropped {
            let m = mons[d.idx];
            if d.moved {
                // flush against the nearest edge of another display; Windows refuses gaps and overlaps
                let others: Vec<_> = mons.iter().enumerate().filter(|(j, _)| *j != d.idx).map(|(_, m)| *m).collect();
                let (x, y) = display::snap(d.cur.0, d.cur.1, m.w, m.h, &others);
                if (x, y) != (m.x, m.y) && !display::move_monitor(d.idx, x, y) {
                    APP.with_borrow_mut(|a| a.msg = Some(tr!("rust_settings.windows_did_not_accept_that_arrangement").into()));
                }
            } else {
                if APP.with_borrow(|a| a.pending == 0) { display::select_monitor(d.idx); bright::refresh(ping); } // a click picks the display the rows below act on
            }
            refresh_page(hwnd);
            InvalidateRect(hwnd, null(), 0);
        }
        0
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn periodic_wifi_scan_only_when_visible_on_net_page_every_eighth_tick() {
        assert!(should_periodic_wifi_scan(false, false, NET_PAGE, 8));
        assert!(should_periodic_wifi_scan(false, false, NET_PAGE, 16));
        assert!(should_periodic_wifi_scan(false, false, NET_PAGE, 0));

        // Minimized window must not scan.
        assert!(!should_periodic_wifi_scan(true, false, NET_PAGE, 8));
        // Home/overview screen must not scan even when last visited page was Network.
        assert!(!should_periodic_wifi_scan(false, true, NET_PAGE, 8));
        assert!(!should_periodic_wifi_scan(true, true, NET_PAGE, 8));
        // Other pages must not scan.
        assert!(!should_periodic_wifi_scan(false, false, 0, 8));
        assert!(!should_periodic_wifi_scan(false, false, BT_PAGE, 8));
        assert!(!should_periodic_wifi_scan(false, false, APPS_PAGE, 8));
        // Non-multiple-of-8 ticks must not scan.
        for tick in [1, 2, 3, 4, 7, 9, 15, 17] {
            assert!(!should_periodic_wifi_scan(false, false, NET_PAGE, tick));
        }
    }
}

#[test]
fn scrolling_a_short_menu_never_confirms_an_invisible_item() {
    let mut pk = Pick { keyboard: true, op: Op::UiLang, row: 0, at: RECT::default(),
        items: vec![String::new(); 15], cur: Some(1), hover: Some(1), top: 0, visible: 4,
        t0: std::time::Instant::now() };
    scroll_pick(&mut pk, 30);
    assert_eq!((pk.top, pk.hover, pk.cur), (11, Some(12), Some(1)));
    scroll_pick(&mut pk, -30);
    assert_eq!((pk.top, pk.hover), (0, Some(1)));
}
