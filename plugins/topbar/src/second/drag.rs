//! Secondary bar drag-to-reorder for taskbar app buttons and per-monitor tray icons.

use super::*;
use super::layout::*;
use super::layout::{hit, monitor_of};
use super::wnd::press_button;

struct SecButtonDrag {
    hwnd: HWND,
    button: DragButton,
    new_instance: bool,
    start_x: i32,
    start_y: i32,
    moved: bool,
    grab: i32,
    cur_axis: i32,
}

struct SecTrayDrag {
    hwnd: HWND,
    key: String,
    start_x: i32,
    start_y: i32,
    moved: bool,
}

thread_local! {
    static BTN_DRAG: RefCell<Option<SecButtonDrag>> = const { RefCell::new(None) };
    static TRAY_DRAG: RefCell<Option<SecTrayDrag>> = const { RefCell::new(None) };
}

pub(crate) fn dragging() -> bool {
    BTN_DRAG.with_borrow(|d| d.is_some()) || TRAY_DRAG.with_borrow(|d| d.is_some()) || super::dock_mouse::dock_dragging()
}

/// The dragged button and its leading edge along the bar axis when actively moving on `hwnd`.
pub(super) fn lifted(hwnd: HWND) -> Option<(DragButton, i32)> {
    BTN_DRAG.with_borrow(|d| d.as_ref().filter(|d| d.hwnd == hwnd && d.moved).map(|d| (d.button.clone(), d.cur_axis - d.grab)))
}

/// Pure hit-target for button dragging on a secondary bar: maps `axis` to the BTNS index of the app button
/// whose slot should receive the dragged button, skipping Start (`0`) and Search (`SEARCH_SLOT`).
pub(super) fn target_index(axis: i32, slots: &[(i32, i32)], list: &[usize], gap: i32) -> Option<usize> {
    let mut apps = slots.iter().zip(list).filter(|&(_, &i)| i > 0 && i != search::SEARCH_SLOT);
    let first = apps.next()?;
    let mut last = first;
    let mut count = 1usize;
    if axis < first.0.0 + first.0.1 + gap / 2 {
        return apps.next().map(|_| *first.1);
    }
    for item in apps {
        count += 1;
        last = item;
        if axis < item.0.0 + item.0.1 + gap / 2 {
            return Some(*item.1);
        }
    }
    (count >= 2).then_some(*last.1)
}

unsafe fn bar_axis_len(hwnd: HWND) -> i32 {
    let mut r: RECT = zeroed();
    GetClientRect(hwnd, &mut r);
    if vert() { r.bottom } else { r.right }
}

unsafe fn target_button(hwnd: HWND, axis: i32) -> Option<DragButton> {
    at_monitor(hwnd, || {
        let len = bar_axis_len(hwnd);
        let list = shown(hwnd);
        let (side, _) = right(hwnd);
        let s = slots(len, &list, side.width());
        target_index(axis, &s, &list, sc(BTN_GAP)).and_then(|i| button_key(i as i32))
    })
}

unsafe fn tray_key_at(hwnd: HWND, h: i32) -> Option<(String, usize)> {
    if !(TAPP..TAPP + 64).contains(&h) {
        return None;
    }
    let k = (h - TAPP) as usize;
    let &idx = right(hwnd).1.get(k)?;
    TAPPS.with_borrow(|t| t.get(idx).map(|x| (x.key.clone(), idx)))
}

/// Moves `key` to `target`'s place among `monitor`'s entries in topbar-tray-monitors.txt, leaving other monitors untouched.
pub(super) fn reorder_kept(file: &str, monitor: [i32; 4], key: &str, target: &str) -> String {
    if key == target {
        return file.to_string();
    }
    let id = format!("{},{}\t", monitor[0], monitor[1]);
    let mut mine: Vec<String> = kept(file, monitor);
    let (Some(from), Some(to)) = (mine.iter().position(|k| k == key), mine.iter().position(|k| k == target)) else {
        return file.to_string();
    };
    let item = mine.remove(from);
    mine.insert(to, item);
    let mut iter = mine.into_iter();
    file.lines()
        .map(|l| if l.starts_with(&id) { format!("{id}{}", iter.next().unwrap_or_default()) } else { l.to_string() })
        .collect::<Vec<_>>()
        .join("\n")
}

unsafe fn reorder_tray(hwnd: HWND, key: &str, target: &str) {
    let monitor = monitor_of(hwnd);
    let new = reorder_kept(&kept_file(), monitor, key, target);
    let _ = std::fs::write(tray_file(), &new);
    KEPT.set(Some(new));
    invalidate();
}

unsafe fn repaint_bars(hwnd: HWND) {
    InvalidateRect(hwnd, null(), 0);
    let main_bar = BAR.load(Relaxed) as HWND;
    if !main_bar.is_null() {
        InvalidateRect(main_bar, null(), 0);
    }
}

/// Starts a button or tray-icon drag on `WM_LBUTTONDOWN`. Returns `true` when the press is captured.
pub(super) unsafe fn on_down(hwnd: HWND, x: i32, y: i32, wp: WPARAM) -> bool {
    let axis = if vert() { y } else { x };
    let (h, grab) = at_monitor(hwnd, || {
        let h = hit(hwnd, axis);
        if h <= 0 {
            return (h, 0);
        }
        let len = bar_axis_len(hwnd);
        let list = shown(hwnd);
        let (side, _) = right(hwnd);
        let s = slots(len, &list, side.width());
        let grab = list.iter().position(|&i| i as i32 == h).and_then(|slot| s.get(slot)).map_or(0, |&(pos, slen)| (axis - pos).clamp(0, slen));
        (h, grab)
    });
    if let Some(button) = button_key(h) {
        if fly::any_open() { fly::close(); }
        BTN_DRAG.set(Some(SecButtonDrag {
            hwnd,
            button,
            new_instance: shift_click(WM_LBUTTONDOWN, wp),
            start_x: x,
            start_y: y,
            moved: false,
            grab,
            cur_axis: axis,
        }));
        SetCapture(hwnd);
        crate::thumbs::hide_preview();
        InvalidateRect(hwnd, null(), 0);
        return true;
    }
    if GetAsyncKeyState(VK_CONTROL as i32) >= 0 {
        if let Some((key, _)) = tray_key_at(hwnd, h) {
            if fly::any_open() { fly::close(); }
            TRAY_DRAG.set(Some(SecTrayDrag { hwnd, key, start_x: x, start_y: y, moved: false }));
            SetCapture(hwnd);
            InvalidateRect(hwnd, null(), 0);
            return true;
        }
    }
    false
}

/// Tracks an active drag on `WM_MOUSEMOVE`. Returns `true` when dragging consumed the event.
pub(super) unsafe fn on_move(hwnd: HWND, x: i32, y: i32) -> bool {
    let axis = if vert() { y } else { x };
    let moving = at_monitor(hwnd, || {
        let thresh = sc(4);
        BTN_DRAG.with_borrow_mut(|slot| {
            let d = slot.as_mut().filter(|d| d.hwnd == hwnd)?;
            d.cur_axis = axis;
            if !d.moved && ((x - d.start_x).abs() >= thresh || (y - d.start_y).abs() >= thresh) {
                d.moved = true;
            }
            Some(d.moved.then(|| d.button.clone()))
        })
    });
    if let Some(moved_btn) = moving {
        if let Some(from) = moved_btn {
            if !arrange::locked() {
                if let Some(to) = target_button(hwnd, axis) {
                    reorder_buttons(from, to);
                }
            }
            crate::thumbs::hide_preview();
            repaint_bars(hwnd);
        }
        return true;
    }
    at_monitor(hwnd, || {
        let thresh = sc(4);
        TRAY_DRAG.with_borrow_mut(|slot| {
            let Some(d) = slot.as_mut().filter(|d| d.hwnd == hwnd) else { return false };
            if !d.moved && ((x - d.start_x).abs() >= thresh || (y - d.start_y).abs() >= thresh) {
                d.moved = true;
            }
            true
        })
    })
}

/// Finishes a drag or dispatches the deferred click on `WM_LBUTTONUP`. Returns `true` when handled.
pub(super) unsafe fn on_up(hwnd: HWND, x: i32, y: i32, wp: WPARAM) -> bool {
    let axis = if vert() { y } else { x };
    let tray = TRAY_DRAG.with_borrow_mut(|slot| slot.take_if(|d| d.hwnd == hwnd));
    if let Some(drag) = tray {
        ReleaseCapture();
        let h = at_monitor(hwnd, || hit(hwnd, axis));
        if let Some((target, idx)) = tray_key_at(hwnd, h) {
            if !drag.moved || target == drag.key {
                let t = TAPPS.with_borrow(|t| t.get(idx).map(|x| (x.hwnd, x.uid, x.cb, x.ver)));
                t.into_iter().for_each(|t| tray_click(t, true));
            } else {
                reorder_tray(hwnd, &drag.key, &target);
            }
            InvalidateRect(hwnd, null(), 0);
        }
        return true;
    }
    let btn = BTN_DRAG.with_borrow_mut(|slot| slot.take_if(|d| d.hwnd == hwnd));
    if let Some(drag) = btn {
        ReleaseCapture();
        if drag.moved {
            clear_toggle();
            if !arrange::locked() {
                if let Some(to) = target_button(hwnd, axis) {
                    reorder_buttons(drag.button, to);
                }
                save_button_order();
            }
        } else {
            let target = at_monitor(hwnd, || hit(hwnd, axis));
            if button_key(target).as_ref() == Some(&drag.button) {
                if drag.new_instance {
                    clear_toggle();
                    launch_instance(drag.button);
                } else {
                    press_button(hwnd, target, WM_LBUTTONDOWN, wp);
                }
            }
        }
        repaint_bars(hwnd);
        return true;
    }
    false
}

pub(super) unsafe fn on_capture_changed(hwnd: HWND) {
    TRAY_DRAG.with_borrow_mut(|slot| {
        slot.take_if(|d| d.hwnd == hwnd);
    });
    let moved = BTN_DRAG.with_borrow_mut(|slot| slot.take_if(|d| d.hwnd == hwnd).is_some_and(|d| d.moved));
    if moved {
        save_button_order();
        repaint_bars(hwnd);
    }
}

#[cfg(test)]
mod tests {
    use super::target_index;
    use super::super::search::SEARCH_SLOT;

    #[test]
    fn target_index_maps_axis_to_app_buttons_skipping_start_and_search() {
        let list = [0usize, SEARCH_SLOT, 1, 2, 3];
        let slots = [(10, 36), (48, 36), (86, 36), (124, 36), (162, 36)];
        assert_eq!(target_index(0, &slots, &list, 2), Some(1));
        assert_eq!(target_index(90, &slots, &list, 2), Some(1));
        assert_eq!(target_index(122, &slots, &list, 2), Some(1));
        assert_eq!(target_index(123, &slots, &list, 2), Some(2));
        assert_eq!(target_index(160, &slots, &list, 2), Some(2));
        assert_eq!(target_index(161, &slots, &list, 2), Some(3));
        assert_eq!(target_index(500, &slots, &list, 2), Some(3));
    }

    #[test]
    fn target_index_needs_at_least_two_app_buttons() {
        let one = [0usize, 1];
        let one_slots = [(10, 36), (48, 36)];
        assert_eq!(target_index(50, &one_slots, &one, 2), None);
        assert_eq!(target_index(50, &[], &[], 2), None);
    }

    #[test]
    fn reorder_kept_moves_only_this_monitors_tray_icons() {
        let (a, b) = ([-1920, 0, 0, 1080], [1920, 0, 3840, 1080]);
        let file = "-1920,0\tdiscord.exe\n1920,0\tsteam.exe\n-1920,0\tsteam.exe\n-1920,0\tayugram.exe";
        let next = super::reorder_kept(file, a, "ayugram.exe", "discord.exe");
        assert_eq!(super::kept(&next, a), ["ayugram.exe", "discord.exe", "steam.exe"]);
        assert_eq!(super::kept(&next, b), ["steam.exe"]);
    }
}
