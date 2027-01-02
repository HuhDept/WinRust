//! A setting another start of this program asks the open window for.

use super::*;
use windows_sys::Win32::System::DataExchange::COPYDATASTRUCT;

/// Sends `text` to the open window. False: it did not take it.
pub(super) unsafe fn send(old: HWND, kind: usize, text: &str) -> bool {
    let Ok(len) = u32::try_from(text.len()) else { return false };
    let cds = COPYDATASTRUCT { dwData: kind, cbData: len, lpData: text.as_ptr() as *mut _ };
    let mut res = 0usize;
    unsafe { SendMessageTimeoutW(old, WM_COPYDATA, 0, (&raw const cds) as LPARAM, SMTO_ABORTIFHUNG | SMTO_NORMAL, 1000, &mut res) != 0 && res != 0 }
}

/// The text of a WM_COPYDATA.
pub(super) unsafe fn text(cds: &COPYDATASTRUCT) -> Option<&str> {
    if cds.lpData.is_null() || !(1..=1024).contains(&cds.cbData) { return None; }
    std::str::from_utf8(unsafe { std::slice::from_raw_parts(cds.lpData as *const u8, cds.cbData as usize) }).ok()
}

/// Takes the setting and opens it with a message of our own: reading a page asks COM, which refuses while a sent message is answered.
pub(super) unsafe fn take(hwnd: HWND, line: Option<&str>) -> bool {
    let Some(hit) = line.and_then(export::wanted).filter(|_| unsafe { window::can_switch(hwnd) }) else { return false };
    WANTED.set(Some(hit));
    unsafe { PostMessageW(hwnd, OPEN_WANTED, 0, 0) != 0 }
}

pub(super) unsafe fn open(hwnd: HWND) {
    let Some(hit) = WANTED.take() else { return };
    unsafe {
        if !window::can_switch(hwnd) { return; }
        if active() { window::expand(hwnd, Some(hit.page)); } else { sidebar::close_search(hwnd); }
        find::open(hwnd, hit);
        if IsIconic(hwnd) == 0 && IsWindowVisible(hwnd) != 0 { motion::pulse(hwnd); }
    }
}
