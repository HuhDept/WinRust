//! Flyouts and menus beside a secondary bar on the left or right edge of its monitor.

use super::*;
use i18n::style::Side;

unsafe fn monitor(bar: RECT) -> (bool, MONITORINFO) {
    let mut mi: MONITORINFO = zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    let known = GetMonitorInfoW(MonitorFromRect(&bar, MONITOR_DEFAULTTONEAREST), &mut mi) != 0;
    (known, mi)
}

fn beside(bar: RECT, side: Side, w: i32) -> i32 {
    if side == Side::Left { bar.right + sc(8) } else { bar.left - sc(8) - w }
}

pub(super) unsafe fn panel(k: Kind, bar: RECT, side: Side) {
    let (known, mi) = monitor(bar);
    let m = mi.rcMonitor;
    BAR_ROOM.set(if known { (m.bottom - m.top - sc(16)).max(1) } else { 0 });
    let (w, h) = (sc(size(k).0), sc(size(k).1));
    let mut x = beside(bar, side, w);
    if known { x = x.min(m.right - w - sc(8)).max(m.left + sc(8)); }
    let mut y = if k == Kind::Start {
        if known { m.top + (m.bottom - m.top - h) / 2 } else { (bar.top + bar.bottom - h) / 2 }
    } else if known {
        m.bottom - sc(8) - h // the calendar and the quick panels sit near the clock, as on the main bar
    } else {
        bar.bottom - sc(8) - h
    };
    if known { y = y.min(m.bottom - h - sc(8)).max(m.top + sc(8)); }
    FIN.set((x, y));
    FIN_TOP.set(false);
    settle(x, y, w, h);
}

pub(super) unsafe fn menu(cx: i32, bar: RECT, side: Side) {
    let (known, mi) = monitor(bar);
    let m = mi.rcMonitor;
    let (w, h) = (sc(size(Kind::Menu).0), sc(size(Kind::Menu).1));
    let mut x = beside(bar, side, w);
    if known { x = x.min(m.right - w - sc(8)).max(m.left + sc(8)); }
    let mut y = cx - h / 2;
    if known { y = y.min(m.bottom - h - sc(8)).max(m.top + sc(8)); }
    FIN.set((x, y));
    FIN_TOP.set(false);
    settle(x, y, w, h);
}
