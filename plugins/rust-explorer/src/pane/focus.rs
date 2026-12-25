//! Moving keyboard focus and mode changes between a host and its embedded pane.
//! The two windows live in different GUI threads, so Win32 needs their input queues attached.

use super::*;
use windows_sys::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus;
use windows_sys::Win32::UI::WindowsAndMessaging::{GetWindowThreadProcessId, PostMessageW};

/// Move keyboard focus into another thread's window.
unsafe fn focus_across(target: HWND, other: HWND) {
    let me = GetCurrentThreadId();
    let other_thread = GetWindowThreadProcessId(other, ptr::null_mut());
    let attached = other_thread != 0 && other_thread != me && AttachThreadInput(me, other_thread, 1) != 0;
    SetFocus(target);
    if attached { AttachThreadInput(me, other_thread, 0); }
}

/// Host: F6 (or the toolbar button) moves focus to the embedded pane.
pub(crate) unsafe fn focus_child() {
    let Some(child) = child_hwnd() else { return };
    focus_across(child, child);
}

/// Host: the embedded pane asked for focus back.
pub(crate) unsafe fn focus_left() {
    let list = ST.with_borrow(|st| st.list);
    if list.is_null() { return; }
    if let Some(child) = child_hwnd() { focus_across(list, child); } else { SetFocus(list); }
}

/// Pane: F6 asks the host to move focus to its own left pane.
unsafe fn ask_host_focus() {
    if let Some(parent) = parent() {
        PostMessageW(parent, wm::WM_UI, UI_SWITCH_PANE, 0);
    }
}

/// F6 handling shared by both processes: the host enters its pane, the pane returns to the
/// host. In a host whose pane was closed, F6 starts a fresh pane on the folder shown.
pub(crate) unsafe fn switch_focus(host: HWND, dir: &Path) -> bool {
    if is_child() {
        ask_host_focus();
        return true;
    }
    if has_child() {
        focus_child();
        return true;
    }
    if desk() || host.is_null() { return false; }
    if !start(host, dir) { return true; } // the key belongs to the split view either way
    relayout(host);
    focus_child();
    true
}
