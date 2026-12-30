//! topbar flyouts: mouse and wheel message handling.

use super::*;

/// Opens the menu of a power button of Start over the click at `at`: beside the bar of the monitor Start is on.
unsafe fn power_menu_at(hw: HWND, mut at: POINT, open: impl FnOnce(i32)) {
    let monitor = MonitorFromWindow(hw, MONITOR_DEFAULTTONEAREST);
    let bar = crate::second::bars().into_iter().map(|(b, _)| b).find(|&b| !crate::second::is_extra(b) && MonitorFromWindow(b, MONITOR_DEFAULTTONEAREST) == monitor);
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
    if k == Kind::Start && start_drag::active(hw) && matches!(msg, WM_MOUSEMOVE | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_RBUTTONUP) {
        return 0;
    }
    match msg {
        WM_MOUSEMOVE => {
            if k == Kind::Start && start_drag::mouse_move(hw, wp & 1 != 0, (x, y)) {
                return 0;
            }
            if k == Kind::Start && ime::mouse_dragging() {
                if wp & 1 != 0 {
                    ime::mouse_move(x);
                    InvalidateRect(hw, null(), 0);
                } else {
                    ime::mouse_up();
                    if GetCapture() == hw { ReleaseCapture(); }
                }
                return 0;
            }
            if start_bar::drag(hw, y, wp & 1 != 0) {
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
                    let started = !d.active && drag_crossed(d.down, d.cur, None);
                    if started {
                        d.active = true;
                    }
                    if d.active {
                        live_pin_drag(hw, &mut d);
                    }
                    PIN_DRAG.set(Some(d));
                    if started && GetCapture() != hw {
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
                } else if DRAG.get() == DRAG_DISPLAY {
                    displays::drag_move(x)
                } else {
                    let want = match DRAG.get() { 1 => Act::VolSlide, DRAG_NIGHT => Act::NightSlide, _ => Act::BrightSlide };
                    rects(k).into_iter().find(|(_, a)| *a == want).is_some_and(|(rc, a)| slide(k, a, x, rc))
                };
                if changed {
                    InvalidateRect(hw, null(), 0);
                }
            } else if !PIN_DRAG.get().is_some_and(|d| d.active) && (k == Kind::Cal || now_ms().saturating_sub(T0.get()) >= 220) {
                if matches!(k, Kind::Cal | Kind::Start) {
                    let mut track = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hw, dwHoverTime: 0 };
                    TrackMouseEvent(&mut track);
                }
                let hit_move = act_at(k, x, y);
                let o = hit_move.map(|a| a.1);
                let old = OVER.replace(o);
                if k == Kind::Start && crate::start_xp() {
                    let mut pt = POINT { x, y };
                    ClientToScreen(hw, &mut pt);
                    let ap_rc = hit_move.filter(|(_, a)| *a == Act::AllPrograms).map(|(rc, _)| rc);
                    xp::on_root_move(
                        hw,
                        o == Some(Act::AllPrograms),
                        ap_rc,
                        old != o && o == Some(Act::AllPrograms),
                        winrust_common::ui_metrics::PhysPoint { x: pt.x, y: pt.y },
                    );
                }
                if old != o {
                    if o == Some(Act::StartScroll) {
                        start_bar::entered(hw);
                    }
                    hover_changed(hw, k, old, o);
                }
            }
        }
        WM_MOUSELEAVE => {
            if k == Kind::Start {
                start_bar::left(hw);
                if crate::start_xp() {
                    xp::on_root_leave(hw);
                }
            }
            if matches!(k, Kind::Cal | Kind::Start) && OVER.take().is_some() {
                InvalidateRect(hw, null(), 0);
            }
        }
        WM_LBUTTONDOWN => {
            let hit = act_at(k, x, y);
            if k == Kind::Start && crate::start_xp() && !matches!(hit, Some((_, Act::AllPrograms))) {
                xp::hide_all();
            }
            if k == Kind::Cal && hit.is_none() && quick_time::dismiss() {
                InvalidateRect(hw, null(), 0);
                return 0;
            }
            if k == Kind::Start && start_letters_active() && !matches!(hit, Some((_, Act::JumpLetter(_)))) {
                close_start_letters(); // a click beside the letter grid closes it
            }
            if k == Kind::Start {
                let (w, h) = size(Kind::Start);
                if start_search_rect(w, h).is_some_and(|rc| x >= rc.left && x < rc.right && y >= rc.top && y < rc.bottom) {
                    if needs_focus_on_start_click(GetFocus(), hw, PREVIEW.load(Relaxed)) { crate::force_fg(hw); }
                    ime::mouse_down(x);
                    SetCapture(hw);
                    InvalidateRect(hw, null(), 0);
                    return 0;
                }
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
                } else if k == Kind::Start && start_drag::press(hw, a, (x, y)) {
                    return 0;
                } else if let Act::PinItem(idx) = a {
                    if crate::start_win7() || crate::start_xp() || crate::start_metro() {
                        run_act(a, rc, x);
                    } else {
                        PIN_DRAG.set(Some(PinDrag { src: PinDragSrc::Top(idx), down: (x, y), cur: (x, y), active: false, dirty: false, pending_reorder: None }));
                    }
                } else if let Act::Fav(ai) = a {
                    if let Some(pin_idx) = mac_fav_pin_index(ai) {
                        PIN_DRAG.set(Some(PinDrag { src: PinDragSrc::MacFav { ai, pin_idx }, down: (x, y), cur: (x, y), active: false, dirty: false, pending_reorder: None }));
                    } else {
                        run_act(a, rc, x);
                    }
                } else if let Act::PinGroupMember(member) = a {
                    commit_group_rename(hw);
                    if let Some(og) = OPEN_PIN_GROUP.get() {
                        PIN_DRAG.set(Some(PinDrag { src: PinDragSrc::Member { group: og.idx, member }, down: (x, y), cur: (x, y), active: false, dirty: false, pending_reorder: None }));
                    }
                } else {
                    if let Act::StartLetter(i) = a { start_bar::press_letter(hw, i, rc); }
                    run_act(a, rc, x);
                }
            } else if k == Kind::Start && needs_focus_on_start_click(GetFocus(), hw, PREVIEW.load(Relaxed)) {
                // Search is painted by Start itself. No edit control takes focus when the user clicks the field.
                crate::force_fg(hw);
            }
            if FLY.get().is_some() {
                if k == Kind::Cal && refresh_calendar() { hover_calendar(hw); }
                InvalidateRect(hw, null(), 0);
            }
        }
        WM_RBUTTONUP => {
            match (k, act_at(k, x, y)) {
                (Kind::Mixer, _) => mixer::context::show(hw, x, y),
                (Kind::Start, Some((_, Act::App(i)))) => app_menu(hw, i, x, y),
                (Kind::Start, Some((_, Act::Fav(ai)))) => app_menu_of(hw, ai, x, y), // a tile has the menu of its app
                (Kind::Start, Some((_, Act::PinItem(idx)))) => {
                    let path = lock_pins().items.get(idx).and_then(|it| match it {
                        crate::start_pins::StartItem::App(p) => Some(p.clone()),
                        crate::start_pins::StartItem::Group { .. } => None,
                    });
                    if let Some(path) = path {
                        app_menu_path(hw, &path, x, y);
                    }
                }
                (Kind::Start, Some((_, Act::PinGroupBackdrop))) => {
                    close_pin_group(hw, true);
                }
                (Kind::Start, Some((_, Act::PinGroupMember(m)))) => {
                    commit_group_rename(hw);
                    let path = OPEN_PIN_GROUP.get().and_then(|og| {
                        lock_pins().items.get(og.idx).and_then(|it| match it {
                            crate::start_pins::StartItem::Group { apps, .. } => apps.get(m).cloned(),
                            _ => None,
                        })
                    });
                    if let Some(path) = path {
                        app_menu_path(hw, &path, x, y);
                    }
                }
                (Kind::Start, Some((_, Act::Power(1)))) if !crate::start_win7() && !crate::start_metro() => {
                    power_menu_at(hw, POINT { x, y }, |x| crate::sleep_menu(x));
                    return 0;
                }
                (Kind::Start, Some((_, Act::Power(2)))) if !crate::start_win7() && !crate::start_metro() => {
                    power_menu_at(hw, POINT { x, y }, |x| crate::restart_menu(x));
                    return 0;
                }
                (Kind::Wifi, Some((_, Act::Net(_) | Act::NetOff(_) | Act::Portal))) if PASS.with_borrow(|p| p.is_none()) => {
                    let i = if let Some((_, Act::Net(i) | Act::NetOff(i))) = act_at(k, x, y) { i } else { NETS.with_borrow(|n| n.iter().position(|n| n.connected)).unwrap_or(0) };
                    open_ctx(i, x, y);
                }
                (Kind::Start, _) if start_letters_active() => { close_start_letters(); }
                _ => {}
            }
            InvalidateRect(hw, null(), 0);
        }
        // a middle click on a window's row closes that window, as on a bar button (#401)
        WM_MBUTTONUP if k == Kind::Menu => {
            if let Some((rc, Act::Menu(i) | Act::MenuClose(i))) = act_at(k, x, y)
                && MITEMS.with_borrow(|m| m.get(i as usize).is_some_and(|it| it.close)) {
                    run_act(Act::MenuClose(i), rc, x);
                }
        }
        WM_LBUTTONUP => {
            if k == Kind::Start && start_drag::release(hw, (x, y)) {
                return 0;
            }
            if k == Kind::Start && ime::mouse_dragging() {
                ime::mouse_up();
                if GetCapture() == hw { ReleaseCapture(); }
                InvalidateRect(hw, null(), 0);
                return 0;
            }
            let letter = start_bar::held_letter().is_some();
            if start_bar::release(hw) {
                if letter { OVER.set(act_at(k, x, y).map(|(_, a)| a)); }
                return 0;
            }
            end_group_rename_drag();
            if let Some(d) = PIN_DRAG.take() {
                finish_pin_drag(hw, d, x, y);
            }
            if let Some(g) = TILE_GRAB.take() {
                ReleaseCapture();
                match tile_under(x, y) {
                    // not moved: a click (a drag that came back to its own place does nothing)
                    Some(i) if i == g.0 && !dragging((g.0, g.1, (x, y))) => {
                        if let Some(rc) = tile_rect(i) {
                            run_act(Act::Tile(i), rc, x);
                        }
                    }
                    Some(i) if i != g.0 => set_order(moved(order(), g.0, i)),
                    _ => {}
                }
                if FLY.get().is_some() {
                    InvalidateRect(hw, null(), 0);
                }
            }
            let d = DRAG.replace(0);
            if d != 0 {
                // ReleaseCapture synchronously cancels any remaining drag in WM_CAPTURECHANGED.
                match d {
                    3 => mixer::drag_end(),
                    DRAG_DISPLAY => displays::drag_end(),
                    DRAG_NIGHT => winrust_common::night_light::end_drag(),
                    _ => {}
                }
                ReleaseCapture();
                if d == 2 {
                    displays::set_all(BRIGHT.get());
                } else if d == 1 {
                    read_volume();
                }
                // the volume slider let go: a short sound at the new level, so it can be heard (the Default Beep of the
                // sound scheme, at the system sounds level; none when muted or at 0, or with the "No Sounds" scheme)
                if d == 1 && VOL.get().0 > 0 && !VOL.get().1 {
                    use windows::Win32::Media::Audio::{PlaySoundW, SND_ALIAS, SND_ASYNC, SND_NODEFAULT, SND_SYSTEM};
                    let name: Vec<u16> = ".Default\0".encode_utf16().collect();
                    let _ = PlaySoundW(windows::core::PCWSTR(name.as_ptr()), None, SND_ALIAS | SND_ASYNC | SND_NODEFAULT | SND_SYSTEM);
                }
            }
        }
        WM_MOUSEWHEEL => {
            let delta = (wp >> 16) as i16;
            if k == Kind::Cal {
                if !cal_wheel::month_wheel(hw, POINT { x, y }, wp) { wheel_notes(hw, POINT { x, y }, delta); }
            } else if k == Kind::Volume {
                let steps = crate::bar::input::wheel_notches(i32::MIN, wp);
                if steps != 0 { add_volume(2 * steps); InvalidateRect(hw, null(), 0); repaint_bar(); }
            } else if k == Kind::Mixer {
                mixer::wheel(hw, delta);
            } else if k == Kind::Brightness {
                displays::wheel(hw, delta);
            } else if k == Kind::Start && start_bar::held_letter().is_none() {
                wheel_start(hw, delta);
            }
        }
        winrust_common::touch::WM_GESTURENOTIFY if matches!(k, Kind::Start | Kind::Mixer | Kind::Brightness) => {
            winrust_common::touch::allow_vertical_pan(hw);
            return DefWindowProcW(hw, msg, wp, lp);
        }
        winrust_common::touch::WM_GESTURE if k == Kind::Mixer => {
            if mixer::touch_pan(hw, lp) { return 0; }
            return DefWindowProcW(hw, msg, wp, lp);
        }
        winrust_common::touch::WM_GESTURE if k == Kind::Brightness => {
            if displays::touch_pan(hw, lp) { return 0; }
            return DefWindowProcW(hw, msg, wp, lp);
        }
        winrust_common::touch::WM_GESTURE if k == Kind::Start => {
            start_drag::cancel(hw);
            let step = crate::sc(28).max(1);
            if crate::start_mac() {
                if let Some(steps) = winrust_common::touch::vertical_pan_steps(hw, lp, step) {
                    if steps != 0 {
                        let st = if grid() { GRID_COLS } else { 2 };
                        let cur = SCROLL.get();
                        let next = if steps < 0 {
                            cur.saturating_sub(steps.unsigned_abs() as usize * st)
                        } else {
                            (cur + steps as usize * st).min(scroll_max())
                        };
                        SCROLL.set(next);
                        InvalidateRect(hw, null(), 0);
                    }
                    return 0;
                }
            } else if crate::start_xp() {
                if let Some(dy) = winrust_common::touch::vertical_pan_logical(hw, lp, crate::sc(96).max(96) as u32) {
                    if dy != 0 {
                        SCROLL_Y.set(SCROLL_Y.get().saturating_add(dy).clamp(0, xp_max_scroll()));
                        clear_tile_glide();
                        InvalidateRect(hw, null(), 0);
                    }
                    return 0;
                }
            } else if crate::start_win7() && !(OPEN_PIN_GROUP.get().is_some() && QUERY.with_borrow(|q| q.is_empty())) {
                if let Some(dy) = winrust_common::touch::vertical_pan_logical(hw, lp, crate::sc(96).max(96) as u32) {
                    if dy != 0 {
                        let max_y = win7_max_scroll();
                        SCROLL_Y.set(SCROLL_Y.get().saturating_add(dy).clamp(0, max_y));
                        clear_tile_glide();
                        InvalidateRect(hw, null(), 0);
                    }
                    return 0;
                }
            } else if crate::start_metro() && !(OPEN_PIN_GROUP.get().is_some() && QUERY.with_borrow(|q| q.is_empty())) {
                if let Some(dy) = winrust_common::touch::vertical_pan_logical(hw, lp, crate::sc(96).max(96) as u32) {
                    if dy != 0 {
                        let (w, h) = size(Kind::Start);
                        let max_y = metro::metro_max_scroll(w, h);
                        SCROLL_Y.set(SCROLL_Y.get().saturating_add(dy).clamp(0, max_y));
                        InvalidateRect(hw, null(), 0);
                    }
                    return 0;
                }
            } else if OPEN_PIN_GROUP.get().is_some() {
                if let Some(steps) = winrust_common::touch::vertical_pan_steps(hw, lp, step) {
                    let mut changed = false;
                    for _ in 0..steps.unsigned_abs().min(32) {
                        changed |= scroll_pin_group(steps < 0);
                    }
                    if changed { InvalidateRect(hw, null(), 0); }
                    return 0;
                }
            } else if start_letters_active() {
                return 0;
            } else if let Some(dy) = winrust_common::touch::vertical_pan_logical(hw, lp, crate::sc(96).max(96) as u32) {
                if dy != 0 {
                    let max_y = max_scroll_y(start_layout(phone::content_w(size(Kind::Start).0)).content_h);
                    SCROLL_Y.set(SCROLL_Y.get().saturating_add(dy).clamp(0, max_y));
                    clear_tile_glide();
                    InvalidateRect(hw, null(), 0);
                }
                return 0;
            }
            return DefWindowProcW(hw, msg, wp, lp);
        }
        _ => return DefWindowProcW(hw, msg, wp, lp),
    }
    0
}
