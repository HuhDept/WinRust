//! topbar: Dynamic Island click-through toggling and sound-output switching.

use super::*;

/// Clicks go through the island (on) or reach it (off). They always go through one that rests while another is open.
pub(super) unsafe fn set_through(h: HWND, on: bool) {
    let active = ST.with_borrow_mut(|s| {
        s.through = on;
        s.active
    });
    screens::each(h, |h, _| {
        let ex = GetWindowLongW(h, GWL_EXSTYLE) as u32;
        let want = if on || !screens::takes(active, h) { ex | WS_EX_TRANSPARENT } else { ex & !WS_EX_TRANSPARENT };
        if want != ex {
            SetWindowLongW(h, GWL_EXSTYLE, want as i32);
        }
    });
}

/// The sound goes to the next output in the list (with two of them: to the other one).
pub(super) fn next_output() {
    let d = crate::fly::hidden_sound::offered(winrust_common::audio::devices(false));
    if d.len() > 1 {
        let cur = d.iter().position(|x| x.default).unwrap_or(0);
        winrust_common::audio::set_default(&d[(cur + 1) % d.len()].id);
    }
}
