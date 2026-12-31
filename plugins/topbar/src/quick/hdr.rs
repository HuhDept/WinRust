//! The HDR shortcut (#2480): switches on a thread of its own, then the bar says above the taskbar how it went.

use super::*;
use crate::BAR;
use windows_sys::Win32::Foundation::HWND;
use winrust_common::hdr::{Toggled, toggle};

/// From the keyboard hook. Displays go dark for a moment while they switch: presses in between are dropped.
pub(crate) fn hdr_key() {
    static BUSY: AtomicBool = AtomicBool::new(false);
    crate::shared::spawn_one(&BUSY, || {
        let done = match toggle() {
            Toggled::Off => 0,
            Toggled::On => 1,
            Toggled::NoDisplay => 2,
            Toggled::Refused => 3,
        };
        unsafe { PostMessageW(BAR.load(Relaxed) as HWND, crate::HDR_DONE, done, 0) };
    });
}

fn hdr_text(done: usize) -> &'static str {
    match done {
        0 => tr!("topbar.hdr_is_off"),
        1 => tr!("topbar.hdr_is_on"),
        2 => tr!("topbar.no_display_supports_hdr"),
        _ => tr!("topbar.windows_did_not_switch_hdr"),
    }
}

pub(crate) unsafe fn hdr_notice(bar: HWND, done: usize) {
    crate::shot::forget_notice(); // the tip is no picture notice: a click on it opens nothing
    crate::shot::say(bar, hdr_text(done).to_string());
}

#[cfg(test)]
mod tests {
    use super::hdr_text;

    #[test]
    fn every_outcome_says_something_else() {
        let texts: std::collections::HashSet<&str> = (0..4).map(hdr_text).collect();
        assert_eq!(texts.len(), 4);
    }
}
