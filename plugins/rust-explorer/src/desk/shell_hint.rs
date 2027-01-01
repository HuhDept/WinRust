//! Tells Windows Explorer that `rs-desktop` is a desktop surface, not a fullscreen app (#5476).
//!
//! Without these hints Windows 11 treats the full-monitor borderless `Progman`/`rs-desktop`
//! window as a fullscreen application, clears `WS_EX_TOPMOST` on `Shell_TrayWnd`, and places
//! the native taskbar behind `rs-desktop` even when the user never pressed Start.
//!
//! Both signals apply only to `rs-desktop` itself:
//! - `NonRudeHWND` property set before showing (prevents demotion from the first frame and across Explorer restarts).
//! - `ITaskbarList2::MarkFullscreenWindow(hwnd, FALSE)` after showing and on `TaskbarCreated`.
//! Neither touches `Shell_TrayWnd`, auto-hide preferences, third-party taskbars, or real fullscreen apps.

use crate::w;
use std::sync::OnceLock;
use windows::Win32::Foundation::HWND as WinHwnd;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::UI::Shell::{ITaskbarList2, TaskbarList};
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::{RegisterWindowMessageW, RemovePropW, SetPropW};

const NON_RUDE_PROP: &str = "NonRudeHWND";

/// Marks `h` with `NonRudeHWND=1` before it is first shown so Explorer keeps `Shell_TrayWnd` topmost.
pub(crate) unsafe fn mark_desktop_non_rude(h: HWND) -> bool {
    if h.is_null() {
        return false;
    }
    unsafe { SetPropW(h, w(NON_RUDE_PROP).as_ptr(), 1isize as _) != 0 }
}

/// Removes the `NonRudeHWND` window property before `h` is destroyed.
pub(crate) unsafe fn clear_desktop_non_rude(h: HWND) {
    if !h.is_null() {
        unsafe { RemovePropW(h, w(NON_RUDE_PROP).as_ptr()) };
    }
}

/// Cached `TaskbarCreated` message ID so Explorer restarts re-apply `MarkFullscreenWindow(FALSE)`.
pub(crate) fn taskbar_created_msg() -> u32 {
    static MSG: OnceLock<u32> = OnceLock::new();
    *MSG.get_or_init(|| unsafe { RegisterWindowMessageW(w("TaskbarCreated").as_ptr()) })
}

/// Notifies the shell via `ITaskbarList2::MarkFullscreenWindow(FALSE)` that `rs-desktop` is not fullscreen.
/// Best-effort: returns `false` when COM or Explorer's taskbar interface is unavailable (e.g. `replace=true`).
pub(crate) unsafe fn mark_desktop_not_fullscreen(h: HWND) -> bool {
    if h.is_null() {
        return false;
    }
    let Ok(list) = (unsafe { CoCreateInstance::<_, ITaskbarList2>(&TaskbarList, None, CLSCTX_INPROC_SERVER) }) else {
        return false;
    };
    if unsafe { list.HrInit() }.is_err() {
        return false;
    }
    unsafe { list.MarkFullscreenWindow(WinHwnd(h.cast()), false) }.is_ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ptr;
    use windows_sys::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows_sys::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, GetPropW, WS_CLIPCHILDREN, WS_POPUP};

    #[test]
    fn non_rude_prop_sets_and_clears_on_window_handle() {
        let inst = unsafe { GetModuleHandleW(ptr::null()) };
        let h = unsafe {
            CreateWindowExW(
                0,
                w("STATIC").as_ptr(),
                ptr::null(),
                WS_POPUP | WS_CLIPCHILDREN,
                0,
                0,
                16,
                16,
                ptr::null_mut(),
                ptr::null_mut(),
                inst,
                ptr::null(),
            )
        };
        assert!(!h.is_null());
        assert!(unsafe { GetPropW(h, w(NON_RUDE_PROP).as_ptr()) }.is_null());
        assert!(unsafe { mark_desktop_non_rude(h) });
        assert_eq!(unsafe { GetPropW(h, w(NON_RUDE_PROP).as_ptr()) } as isize, 1);
        unsafe { clear_desktop_non_rude(h) };
        assert!(unsafe { GetPropW(h, w(NON_RUDE_PROP).as_ptr()) }.is_null());
        unsafe { DestroyWindow(h) };
    }

    #[test]
    fn taskbar_created_msg_is_nonzero_and_stable() {
        let first = taskbar_created_msg();
        assert_ne!(first, 0);
        assert_eq!(taskbar_created_msg(), first);
    }

    #[test]
    fn shell_hints_handle_null_hwnd_safely() {
        assert!(!unsafe { mark_desktop_non_rude(ptr::null_mut()) });
        unsafe { clear_desktop_non_rude(ptr::null_mut()) };
        assert!(!unsafe { mark_desktop_not_fullscreen(ptr::null_mut()) });
    }
}
