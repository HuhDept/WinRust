//! topbar flyouts: mouse and wheel message handling.

use super::*;

/// Opens the menu of a power button of Start over the click at `at`: beside the bar of the monitor Start is on.
unsafe fn power_menu_at(hw: HWND, mut at: POINT, open: impl FnOnce(i32)) {
    let monitor = MonitorFromWindow(hw, MONITOR_DEFAULTTONEAREST);
    let bar = crate::second::bars().into_iter().map(|(b, _)| b).find(|&b| MonitorFromWindow(b, MONITOR_DEFAULTTONEAREST) == monitor);
    match bar {
        Some(bar) => {
            crate::second::at_monitor(bar, || ClientToScreen(hw, &mut at));
            let anchor = if vert() { at.y } else { at.x };
            open(anchor);
            move_menu(anchor, bar, at_top());
        }
        None => {
            ClientToScreen(hw, &mut at);
            open(if vert() { at.y } else { at.x });
        }
    }
}

pub(super) unsafe fn on_mouse(hw: HWND, msg: u32, wp: WPARAM, lp: LPARAM, k: Kind, x: i32, y: i32) -> LRESULT {
    match msg {
        WM_MOUSEMOVE => {
            if start_bar::drag(hw, y) {
                return 0;
            }
            handle_group_rename_move(hw, wp, x);
            if let Some((t, down, _)) = TILE_GRAB.get() {
                TILE_GRAB.set(Some((t, down, (x, y))));
                InvalidateRect(hw, null(), 0);
            }
            if let Some(mut d) = PIN_DRAG.get() {
                if (wp & 1) == 0 /* MK_LBUTTON */ {
                    PIN_DRAG.set(None);
                    if d.active {
                        finish_pin_drag(hw, d, x, y);
                    }
                } else {
                    d.cur = (x, y);
                    let started = !d.active && drag_crossed(d.down, d.cur);
                    if started {
                        d.active = true;
                    }
                    if d.active {
                        live_pin_drag(&mut d);
                    }
                    PIN_DRAG.set(Some(d));
                    if started {
                        SetCapture(hw); // after PIN_DRAG.set so synchronous WM_CAPTURECHANGED is never overwritten
                    }
                    if d.active {
                        InvalidateRect(hw, null(), 0);
                    }
                }
            }
            if DRAG.get() != 0 {
                let changed = if DRAG.get() == 3 {
                    mixer::drag_move(x)
                } else {
                    let want = if DRAG.get() == 1 { Act::VolSlide } else { Act::BrightSlide };
                    rects(k).into_iter().find(|(_, a)| *a == want).is_some_and(|(rc, a)| slide(a, x, rc))
                };
                if changed {
                    InvalidateRect(hw, null(), 0);
                }
            } else if !PIN_DRAG.get().is_some_and(|d| d.active) && (k == Kind::Cal || now_ms().saturating_sub(T0.get()) >= 220) {
                if k == Kind::Cal {
                    let mut track = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hw, dwHoverTime: 0 };
                    TrackMouseEvent(&mut track);
                }
                let o = act_at(k, x, y).map(|a| a.1);
                let old = OVER.replace(o);
                if old != o {
                    if o == Some(Act::StartScroll) {
                        start_bar::entered(hw);
                    }
                    hover_changed(hw, k, old, o);
                }
            }
        }
        WM_MOUSELEAVE if k == Kind::Cal => {
            if OVER.take().is_some() { InvalidateRect(hw, null(), 0); }
        }
        WM_LBUTTONDOWN => {
            let hit = act_at(k, x, y);
            if k == Kind::Cal && hit.is_none() && quick_time::dismiss() {
                InvalidateRect(hw, null(), 0);
                return 0;
            }
            if k == Kind::Start && start_letters_active() && !matches!(hit, Some((_, Act::JumpLetter(_)))) {
                close_start_letters(); // a click beside the letter grid closes it
            }
            if CTX.with_borrow(|c| c.is_some()) && !matches!(hit, Some((_, Act::Ctx(_)))) {
                CTX.set(None); // a click beside the open menu only closes it
            } else if let Some((rc, a)) = hit {
                // a tile acts when the button comes up: until then it may be a drag
                if let Act::Tile(i) = a {
                    TILE_GRAB.set(Some((i, (x, y), (x, y))));
                    SetCapture(hw);
                } else if a == Act::StartScroll {
                    start_bar::press(hw, y);
                } else if let Act::PinItem(idx) = a {
                    if crate::start_win7() {
                        run_act(a, rc, x);
                    } else {
                        PIN_DRAG.set(Some(PinDrag { src: PinDragSrc::Top(idx), do