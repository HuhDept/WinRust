//! Secondary bar tray, status, and clock tooltip hover anchor dispatch.

use crate::*;
use crate::second::{at_monitor, dock, floats, layout::{CHEV, right_with_footer, tray_icon_bounds}};
use super::is_tray_hit;

/// Starts a tray/status/clock hover tooltip over the exact cell measured at `hwnd`'s monitor scale.
pub(super) unsafe fn start(hwnd: HWND, hit: i32) {
    if floats(hwnd) && is_tray_hit(hit) {
        // the dock's own slots: the chevron first, then the main bar's icons
        if let Some((index, cell)) = dock::tray_cell(hwnd, hit) {
            let rect = index.and_then(|i| dock::tray_rect(hwnd, i)).unwrap_or(cell);
            tray::hover::start(hwnd, index, if index.is_none() { TAPP } else { NONE }, rect);
        }
        return;
    }
    if !(is_tray_hit(hit) || matches!(hit, CLOCK | CHEV | LANG | WIFI_I | VOL_I | BAT_I)) {
        return;
    }
    at_monitor(hwnd, || {
        let mut cr = RECT::default();
        GetClientRect(hwnd, &mut cr);
        let (side, shown, foot) = right_with_footer(hwnd);
        if matches!(hit, LANG | WIFI_I | VOL_I | BAT_I) {
            let cell = foot.and_then(|f| f.status.rect_of(hit)).unwrap_or(cr);
            tray::hover::start(hwnd, None, hit, cell);
        } else if matches!(hit, CLOCK | CHEV) {
            let cell = match (hit, foot) {
                (CLOCK, Some(f)) => f.clock.unwrap_or(cr),
                (_, Some(f)) => f.tray.bounds(f.tray_top, 0),
                (CLOCK, None) => RECT { left: cr.right - side.clock_w, right: cr.right - sc(6), ..cr },
                (_, None) => { let left = side.tray_x(cr.right, 0); RECT { left, right: left + side.cell, ..cr } }
            };
            tray::hover::start(hwnd, None, if hit == CHEV { TAPP } else { CLOCK }, cell);
        } else {
            let slot = (hit - TAPP) as usize;
            let size = sc(tray::tray_px());
            let cell = foot.map_or_else(|| tray_icon_bounds(cr, &side, slot, size), |f| f.tray.icon(f.tray_top, slot + 1, size));
            tray::hover::start(hwnd, shown.get(slot).copied(), NONE, cell);
        }
    });
}
