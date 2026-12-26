//! Where a tooltip, a notice or a readout stands over the bar.

use super::*;

/// Where a readout's top goes while the dock is down: right above the notch, or above the screen's bottom edge when
/// there is no notch either. None while the dock is up: the readout stands over its own symbol.
pub(crate) fn tip_resting_y(dock_up: bool, notch_top: Option<i32>, screen_h: i32, h: i32, gap: i32) -> Option<i32> {
    (!dock_up).then(|| notch_top.unwrap_or(screen_h) - h - gap)
}

/// A rounded popup `w`×`h` in place above the bar, centered on screen x `cx` (`rad`: the corner's diameter).
pub(super) unsafe fn place_tip(tw: HWND, w: i32, h: i32, cx: i32, rad: i32) {
    if mac() {
        SetWindowRgn(tw, null_mut(), 1);
    } else {
        SetWindowRgn(tw, CreateRoundRectRgn(0, 0, w + 1, h + 1, rr(rad), rr(rad)), 1);
    }
    mac_glass(tw);
    let (ml, mw, mt, mh) = (crate::barmon::left(), crate::barmon::width(), crate::barmon::top(), crate::barmon::height());
    if vert() {
        let y = (cx - h / 2).min(mt + mh - h - sc(4)).max(mt + sc(4));
        SetWindowPos(tw, HWND_TOPMOST, side_x(w), y, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        return;
    }
    // The dock is down (over an app that fills the screen, or a film): a readout over where its symbol would be hangs
    // in mid-air. It keeps to what is on screen then: the notch, or the screen's edge.
    let bar = BAR.load(Relaxed) as HWND;
    let up = !mac_dock() || (IsWindowVisible(bar) != 0 && BAR_P.get() > 0.0);
    if let Some(y) = tip_resting_y(up, shelf::top(), mt + mh, h, sc(6)) {
        SetWindowPos(tw, HWND_TOPMOST, ml + (mw - w) / 2, y, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
        return;
    }
    let x = (cx - w / 2).min(ml + mw - w - sc(4)).max(ml + sc(4));
    SetWindowPos(tw, HWND_TOPMOST, x, if at_top() { mt + bar_h() - bar_off() + sc(6) } else { bar_top() + bar_off() - h - sc(6) - mac::zoom::headroom() }, w, h, SWP_NOACTIVATE | SWP_SHOWWINDOW);
}

/// The label over a dock icon goes along with it.
pub(crate) unsafe fn tip_follow(cx: i32) {
    let tw = TIPWND.get();
    if IsWindowVisible(tw) == 0 || TIP_OSD.get().is_some() || shot::notice_on() {
        return;
    }
    let mut r: RECT = zeroed();
    GetWindowRect(tw, &mut r);
    let (w, ml) = (r.right - r.left, crate::barmon::left());
    let x = (cx - w / 2).min(ml + crate::barmon::width() - w - sc(4)).max(ml + sc(4));
    if x != r.left {
        SetWindowPos(tw, null_mut(), x, r.top, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
    }
}

/// The label just placed comes out of what it names: `at`, or the icon under it (over it, with the bar at the top).
pub(super) unsafe fn pop_label(tw: HWND, at: Option<POINT>) {
    let mut r: RECT = zeroed();
    GetWindowRect(tw, &mut r);
    let mid = (r.left + r.right) / 2;
    let (x, y) = match at {
        Some(p) => (p.x.clamp(r.left, r.right), if p.y < r.top { r.top - sc(6) } else { r.bottom + sc(6) }),
        None => (mid, if at_top() { r.top - sc(6) } else { r.bottom + sc(6) }),
    };
    liquid::pop::aim(tw, [x - sc(10), y - sc(3), x + sc(10), y + sc(3)].map(|v| v as f32));
}
