//! SysShadow is a separate native window. Its reported rectangle can already
//! match the menu while a stale outline is still visible on the desktop.
//! Keep these shadows out of composition for the duration of our menu loop.
use super::*;
use windows_sys::Win32::{
    Graphics::Dwm::{DwmGetWindowAttribute, DwmSetWindowAttribute, DWMWA_CLOAK, DWMWA_CLOAKED},
    System::Threading::GetCurrentThreadId,
};

thread_local! {
    static HIDDEN: RefCell<Vec<HWND>> = const { RefCell::new(Vec::new()) };
    static DEPTH: Cell<usize> = const { Cell::new(0) };
    static BUSY: Cell<bool> = const { Cell::new(false) };
}

pub(super) struct Scope;

impl Scope {
    pub(super) fn enter() -> Self {
        DEPTH.set(DEPTH.get() + 1);
        trace("menu opened", None);
        Self
    }
}

impl Drop for Scope {
    fn drop(&mut self) {
        DEPTH.set(DEPTH.get() - 1);
        if DEPTH.get() == 0 {
            for hwnd in HIDDEN.take() {
                unsafe {
                    if is_shadow(hwnd) { cloak(hwnd, false); }
                }
            }
        }
        trace("menu closed", None);
    }
}

unsafe fn is_shadow(hwnd: HWND) -> bool {
    if hwnd.is_null() || GetWindowThreadProcessId(hwnd, ptr::null_mut()) != GetCurrentThreadId() { return false; }
    let mut name = [0u16; 16];
    let n = GetClassNameW(hwnd, name.as_mut_ptr(), name.len() as i32);
    n == 9 && name[..9].iter().copied().eq("SysShadow".encode_utf16())
}

unsafe fn cloak(hwnd: HWND, hide: bool) -> i32 {
    let value = i32::from(hide);
    DwmSetWindowAttribute(hwnd, DWMWA_CLOAK as u32, &value as *const _ as _, 4)
}

unsafe fn hide(hwnd: HWND) {
    if !is_shadow(hwnd) || HIDDEN.with_borrow(|v| v.contains(&hwnd)) { return; }
    let mut state = 0u32;
    if DwmGetWindowAttribute(hwnd, DWMWA_CLOAKED as u32, &mut state as *mut _ as _, 4) == 0 && state != 0 { return; }
    let hr = cloak(hwnd, true);
    if hr == 0 { HIDDEN.with_borrow_mut(|v| v.push(hwnd)); }
    trace("SysShadow cloak HRESULT", Some(hr));
}

pub(super) unsafe fn on_message(msg: &CWPSTRUCT) {
    if DEPTH.get() == 0 || BUSY.get() { return; }
    if msg.message == WM_NCDESTROY {
        HIDDEN.with_borrow_mut(|v| v.retain(|&h| h != msg.hwnd));
        return;
    }
    if !matches!(msg.message, WM_SHOWWINDOW | WM_WINDOWPOSCHANGING | WM_WINDOWPOSCHANGED | WM_PAINT) { return; }
    BUSY.set(true);
    hide(msg.hwnd);
    BUSY.set(false);
}

// Reused shadow windows can already exist by the first owner-draw callback.
pub(super) unsafe fn check_behind(menu: HWND) {
    if DEPTH.get() == 0 || BUSY.replace(true) { return; }
    hide(GetWindow(menu, GW_HWNDNEXT));
    BUSY.set(false);
}

// Diagnostic launcher only. No filenames, window titles or user content.
fn trace(label: &str, result: Option<i32>) {
    use std::io::Write;
    if std::env::var_os("WINRUST_V6_MENU_TRACE").as_deref() != Some(std::ffi::OsStr::new("1")) { return; }
    let Ok(exe) = std::env::current_exe() else { return };
    if let Ok(mut out) = std::fs::OpenOptions::new().append(true).create(true).open(exe.with_file_name("menu-v6.txt")) {
        match result {
            Some(hr) => { let _ = writeln!(out, "{label} {hr}"); }
            None => { let _ = writeln!(out, "{label}"); }
        }
    }
}
