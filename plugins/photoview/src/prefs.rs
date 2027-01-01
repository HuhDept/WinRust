//! Per-user PhotoView preferences stored in HKCU\Software\WinRust\PhotoView.
use winrust_common::reg;

const KEY: &str = r"HKCU\Software\WinRust\PhotoView";
const SINGLE_INSTANCE: &str = "SingleInstance";
const DBLCLICK_FULLSCREEN: &str = "DoubleClickFullscreen";

pub(crate) fn single_instance() -> bool {
    reg::get_dword(KEY, SINGLE_INSTANCE).unwrap_or(0) != 0
}

pub(crate) fn toggle_single_instance() -> bool {
    let next = !single_instance();
    reg::set_dword(KEY, SINGLE_INSTANCE, u32::from(next));
    next
}

pub(crate) fn dblclick_fullscreen() -> bool {
    reg::get_dword(KEY, DBLCLICK_FULLSCREEN).unwrap_or(0) != 0
}

pub(crate) fn toggle_dblclick_fullscreen() -> bool {
    let next = !dblclick_fullscreen();
    reg::set_dword(KEY, DBLCLICK_FULLSCREEN, u32::from(next));
    next
}
