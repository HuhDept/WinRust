//! Brings back the windows a desktop hid when the bar is gone. Each hidden window carries a property naming the bar's
//! process, so `--restore`, the next bar and a small guard process find them without any file.

use super::*;
use windows_sys::Win32::System::Threading::{INFINITE, PROCESS_SYNCHRONIZE, WaitForSingleObject};

const PROP: &str = "WinRust.DesktopAway";
const FLAG: &str = "--desktop-guard";

thread_local! {
    static GUARDED: Cell<bool> = const { Cell::new(false) };
}

/// Marks `w` as hidden by this bar. False when it cannot be marked: such a window is left on screen.
pub(super) unsafe fn mark(w: HWND) -> bool {
    SetPropW(w, wide(PROP).as_ptr(), std::process::id() as usize as HANDLE) != 0
}

pub(super) unsafe fn unmark(w: HWND) {
    RemovePropW(w, wide(PROP).as_ptr());
}

/// Shows every window marked by `owner`, or by any bar that is gone when None.
pub(crate) unsafe fn recover(owner: Option<u32>) {
    unsafe extern "system" fn each(h: HWND, lp: LPARAM) -> i32 {
        let (prop, owner, running) = &*(lp as *const (Vec<u16>, Option<u32>, u32));
        let by = GetPropW(h, prop.as_ptr()) as usize as u32;
        if by != 0 && owner.map_or(by != *running, |o| o == by) {
            RemovePropW(h, prop.as_ptr());
            ShowWindowAsync(h, SW_SHOWNA);
        }
        1
    }
    let bar = FindWindowW(wide("topbar").as_ptr(), null());
    let ctx = (wide(PROP), owner, if bar.is_null() { 0 } else { pid_of(bar) });
    EnumWindows(Some(each), &ctx as *const _ as LPARAM);
}

/// Starts the guard once: it waits for this bar to end and shows what it left hidden.
pub(super) fn watch() {
    if GUARDED.get() { return; }
    let Ok(exe) = std::env::current_exe() else { return };
    let pid = std::process::id().to_string();
    const BREAKAWAY: u32 = 0x0100_0000; // CREATE_BREAKAWAY_FROM_JOB: outlive a job that ends with the bar
    let started = [NO_WINDOW | BREAKAWAY, NO_WINDOW].into_iter().any(|f| Command::new(&exe).args([FLAG, &pid]).creation_flags(f).spawn().is_ok());
    GUARDED.set(started);
}

/// `topbar --desktop-guard <pid>`: true when this process was the guard.
pub(crate) unsafe fn command_line(argv: &[String]) -> bool {
    let Some(i) = argv.iter().position(|a| a == FLAG) else { return false };
    let Some(pid) = argv.get(i + 1).and_then(|p| p.parse::<u32>().ok()) else { return true };
    let bar = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
    if bar.is_null() {
        if GetLastError() != ERROR_INVALID_PARAMETER { return true; } // still there, only out of reach
    } else {
        WaitForSingleObject(bar, INFINITE);
        CloseHandle(bar);
    }
    recover(Some(pid));
    true
}
