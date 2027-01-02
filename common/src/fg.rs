//! Bringing our own popup (Start, the search card) to the front with the keyboard focus. Windows refuses the foreground to a
//! process that did not get the last input: the popup then shows, but typing goes to the old window (#72). Used by topbar
//! and rs-launcher; call it on the thread that owns `h`.
//!
//! The trick used to be synthetic input: tap Alt with `SendInput`, which makes Windows treat us as the last-input process and
//! let `SetForegroundWindow` through. That keystroke lands in whichever window is in front at that moment, and Chromium-based
//! apps (Edge, Chrome, installed web apps) switch into their menu / keyboard-capture state on it. Combined with the
//! asynchronous activation `SwitchToThisWindow` performs, the injected Alt arrived while the restored window was not ready for
//! input, and Edge hung. Nothing here injects keys any more: when sharing the input queue is not enough, the window asks for
//! the foreground from inside its own message loop (`WM_FORCE`), which Windows grants without any keystroke.
use windows_sys::Win32::{
    Foundation::HWND,
    Graphics::Dwm::{DWMWA_TRANSITIONS_FORCEDISABLED, DwmSetWindowAttribute},
    System::Threading::{AttachThreadInput, GetCurrentThreadId},
    UI::{
        Input::KeyboardAndMouse::SetFocus,
        WindowsAndMessaging::{
            BringWindowToTop, GetForegroundWindow, GetWindowThreadProcessId, IsHungAppWindow, IsIconic, SMTO_ABORTIFHUNG, SW_RESTORE, SendMessageTimeoutW, SetForegroundWindow, ShowWindow, ShowWindowAsync, SwitchToThisWindow,
        },
    },
};

/// Sent to a window of ours: take the foreground from inside its own message loop. Only our own windows understand it.
pub const WM_FORCE: u32 = 0x0400 + 0x51; // WM_APP + 0x51

/// Whether it is safe and useful to attach our input queue to the foreground thread `ft`.
/// Skipping hung foreground windows avoids blocking the caller until Windows' hung-app timeout.
fn should_attach(me: u32, ft: u32, fg_hung: bool) -> bool {
    ft != 0 && ft != me && !fg_hung
}

pub fn force(h: HWND) {
    if h.is_null() {
        return;
    }
    unsafe {
        // a click on our own window already gives us the right; attaching while its button is down would hand it back
        if SetForegroundWindow(h) != 0 && GetForegroundWindow() == h {
            SetFocus(h);
            return;
        }
        let me = GetCurrentThreadId();
        // 1) share the input queue of the foreground thread for a moment: while attached we may set the foreground
        let fg = GetForegroundWindow();
        let ft = if fg.is_null() { 0 } else { GetWindowThreadProcessId(fg, std::ptr::null_mut()) };
        let fg_hung = !fg.is_null() && IsHungAppWindow(fg) != 0;
        let attach = should_attach(me, ft, fg_hung) && AttachThreadInput(me, ft, 1) != 0;
        BringWindowToTop(h);
        SetForegroundWindow(h);
        if attach {
            AttachThreadInput(me, ft, 0);
        }
        if GetForegroundWindow() == h {
            SetFocus(h); // detaching drops this thread's keyboard focus; without it the window gets no typing
            return;
        }
        // 2) still not in front (an elevated window, a fullscreen app): a window of ours asks for it itself
        if GetWindowThreadProcessId(h, std::ptr::null_mut()) == me {
            let mut r: usize = 0;
            SendMessageTimeoutW(h, WM_FORCE, 0, 0, SMTO_ABORTIFHUNG, 60, &mut r);
        }
        SetFocus(h);
    }
}

/// Asks DWM to skip the minimize/maximize/restore transition for `h` while this guard lives.
/// Do not apply this to foreign windows during restore: toggling `DWMWA_TRANSITIONS_FORCEDISABLED` across another
/// process's restore disrupts DirectComposition/WebView2/Chromium frame presentation (#4835, #4912). Reserve it
/// for our own windows when suppressing DWM transitions is explicitly required.
pub struct NoTransitions {
    h: HWND,
    active: bool,
}

impl NoTransitions {
    pub fn new(h: HWND) -> Self {
        let mut active = false;
        if !h.is_null() {
            unsafe {
                let on: u32 = 1;
                active = DwmSetWindowAttribute(h, DWMWA_TRANSITIONS_FORCEDISABLED as u32, (&on as *const u32).cast(), size_of::<u32>() as u32) == 0;
            }
        }
        Self { h, active }
    }
}

impl Drop for NoTransitions {
    fn drop(&mut self) {
        if self.active {
            unsafe {
                let off: u32 = 0;
                let _ = DwmSetWindowAttribute(self.h, DWMWA_TRANSITIONS_FORCEDISABLED as u32, (&off as *const u32).cast(), size_of::<u32>() as u32);
            }
        }
    }
}

/// Whether `target_tid` belongs to the calling thread `me`.
fn is_own_thread(me: u32, target_tid: u32) -> bool {
    target_tid != 0 && target_tid == me
}

/// Fallback restore action after `SwitchToThisWindow` when activation did not immediately settle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum FallbackRestore {
    None,
    Sync,
    Async,
}

/// Chooses the `SW_RESTORE` fallback after `SwitchToThisWindow`: only when the window neither took foreground
/// nor unminimized (a fullscreen game that already took focus may still be mid-mode-switch and must not be
/// disrupted, #5597). Uses `ShowWindowAsync` when the target is hung so callers on UI threads never stall.
fn fallback_restore_mode(fg_matched: bool, still_iconic: bool, hung: bool) -> FallbackRestore {
    if fg_matched || !still_iconic {
        FallbackRestore::None
    } else if hung {
        FallbackRestore::Async
    } else {
        FallbackRestore::Sync
    }
}

/// Restores a minimized window and brings it to the front. `SwitchToThisWindow` is what Alt+Tab and the taskbar
/// use: it activates and posts `SC_RESTORE` in one step. Calling `ShowWindow(SW_RESTORE)` first causes exclusive
/// fullscreen games to lose focus and minimize again (#5597), bypasses `SC_RESTORE` for WebView2/WinForms (#4912),
/// and un-maximizes already-visible maximized windows. `ShowWindow(SW_RESTORE)` and `force` run only as fallbacks
/// if the window stays behind and iconic.
pub fn force_restore(h: HWND) {
    if h.is_null() {
        return;
    }
    unsafe {
        let me = GetCurrentThreadId();
        let target_tid = GetWindowThreadProcessId(h, std::ptr::null_mut());
        if is_own_thread(me, target_tid) {
            if IsIconic(h) != 0 {
                ShowWindow(h, SW_RESTORE);
            }
            force(h);
            return;
        }
        SwitchToThisWindow(h, 1);
        // the activation and SC_RESTORE are asynchronous: wait for them, but never for more than ~120 ms
        for _ in 0..12 {
            if GetForegroundWindow() == h && IsIconic(h) == 0 {
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
        let fg_matched = GetForegroundWindow() == h;
        if fg_matched {
            return;
        }
        match fallback_restore_mode(fg_matched, IsIconic(h) != 0, IsHungAppWindow(h) != 0) {
            FallbackRestore::Sync => { ShowWindow(h, SW_RESTORE); }
            FallbackRestore::Async => { ShowWindowAsync(h, SW_RESTORE); }
            FallbackRestore::None => {}
        }
        force(h);
    }
}

/// `force_restore` without the wait: `SwitchToThisWindow` activates and posts `SC_RESTORE`, and `force` only
/// steps in at once when the window stayed behind. For a caller that cannot put its thread to sleep for up to
/// ~120 ms — the bar while a drag rests on one of its buttons (#265): the app has to come up that instant.
pub fn force_restore_async(h: HWND) {
    if h.is_null() {
        return;
    }
    unsafe {
        let me = GetCurrentThreadId();
        let target_tid = GetWindowThreadProcessId(h, std::ptr::null_mut());
        if is_own_thread(me, target_tid) {
            if IsIconic(h) != 0 {
                ShowWindow(h, SW_RESTORE);
            }
            if GetForegroundWindow() != h {
                force(h);
            }
            return;
        }
        SwitchToThisWindow(h, 1);
        if GetForegroundWindow() != h {
            force(h);
        }
    }
}

/// The receiving side of `WM_FORCE`, for a window proc: take the foreground, then let the caller continue.
pub fn take_foreground(h: HWND) {
    unsafe {
        SetForegroundWindow(h);
        BringWindowToTop(h);
        SetFocus(h);
    }
}

#[cfg(test)]
mod tests {
    use super::{FallbackRestore, fallback_restore_mode, is_own_thread, should_attach};

    #[test]
    fn wm_force_is_a_private_message() {
        assert_eq!(super::WM_FORCE, 0x0451);
    }

    #[test]
    fn should_attach_allows_responsive_other_thread() {
        assert!(should_attach(100, 200, false));
    }

    #[test]
    fn should_attach_skips_same_thread() {
        assert!(!should_attach(100, 100, false));
    }

    #[test]
    fn should_attach_skips_zero_thread() {
        assert!(!should_attach(100, 0, false));
        assert!(!should_attach(0, 0, false));
    }

    #[test]
    fn should_attach_skips_hung_foreground() {
        assert!(!should_attach(100, 200, true));
    }

    #[test]
    fn is_own_thread_matches_only_nonzero_same_tid() {
        assert!(is_own_thread(42, 42));
        assert!(!is_own_thread(42, 43));
        assert!(!is_own_thread(42, 0));
        assert!(!is_own_thread(0, 0));
    }

    #[test]
    fn restore_fallback_only_runs_when_unfocused_and_still_iconic() {
        // Exclusive fullscreen game already took foreground while re-entering fullscreen (#5597): never call SW_RESTORE.
        assert_eq!(fallback_restore_mode(true, true, false), FallbackRestore::None);
        assert_eq!(fallback_restore_mode(true, true, true), FallbackRestore::None);
        assert_eq!(fallback_restore_mode(true, false, false), FallbackRestore::None);
        // Visible (possibly maximized) window that did not take focus yet: never call SW_RESTORE (would un-maximize).
        assert_eq!(fallback_restore_mode(false, false, false), FallbackRestore::None);
        assert_eq!(fallback_restore_mode(false, false, true), FallbackRestore::None);
        // Genuinely stuck minimized window that ignored SwitchToThisWindow: sync if responsive, async if hung.
        assert_eq!(fallback_restore_mode(false, true, false), FallbackRestore::Sync);
        assert_eq!(fallback_restore_mode(false, true, true), FallbackRestore::Async);
    }
}
