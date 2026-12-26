//! Secondary bar mouse-wheel handling (window actions, split brightness, and volume).

use super::*;
use super::HOT;
use super::wnd::wins_here;

pub(super) unsafe fn on_wheel(hwnd: HWND, x: i32, y: i32, wp: WPARAM) {
    let h = if HOT.get().0 == hwnd { HOT.get().1 } else { NONE };
    let wins = if h > 0 && crate::opt(crate::Opt::WheelWindow) != 0 { wins_here(hwnd, h) } else { Vec::new() };
    let split = crate::opt(crate::Opt::WheelBright) != 0;
    let mut r: RECT = zeroed();
    GetWindowRect(hwnd, &mut r);
    let target = crate::bar_wheel::wheel_target(x, y, r, vert(), split);
    let key = if !wins.is_empty() {
        h
    } else if target == crate::bar_wheel::WheelTarget::Brightness {
        crate::bar_wheel::WHEEL_BRIGHT_KEY
    } else {
        NONE
    };
    let steps = crate::bar_input::wheel_notches(key, wp);
    if steps == 0 {
        return;
    }
    if !wins.is_empty() {
        crate::wheel_window(&wins, steps);
    } else if target == crate::bar_wheel::WheelTarget::Brightness {
        crate::bar_wheel::add_brightness(hwnd, steps);
    } else if crate::bar_input::wheel_sets_volume(h, crate::opt(crate::Opt::WheelVolIcon) != 0) {
        crate::status::add_volume(2 * steps);
        let main_bar = BAR.load(Relaxed) as HWND;
        crate::island::volume_changed();
        if !crate::popups::show_vol_osd(main_bar) && !main_bar.is_null() && !fly::any_open() && show_tip(vol_tip(), tip_cx(&bar_layout(main_bar), VOL_I), false) {
            SetTimer(main_bar, 6, 1200, None);
        }
        if !main_bar.is_null() {
            crate::press(VOL_I);
            InvalidateRect(main_bar, null(), 0);
        }
        if fly::is_open(fly::Kind::Volume) || fly::is_open(fly::Kind::Quick) {
            fly::invalidate();
        }
    }
}
