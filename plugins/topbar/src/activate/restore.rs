//! Ordinary taskbar clicks activate a minimized window before posting its restore command.
//! Leave the transition and the first paint to Windows and the application.
use super::*;

unsafe fn owner(w: HWND) -> (u32, u32) {
    let mut pid = 0;
    let tid = GetWindowThreadProcessId(w, &mut pid);
    (pid, tid)
}

// A corrected rectangle or a maximized state remembered only by Topbar (#268) needs SetWindowPlacement.
pub(super) fn can_maximize(flags: u32, clamped: bool) -> bool {
    !clamped && flags & WPF_RESTORETOMAXIMIZED != 0
}

/// True if handled or superseded. False asks the caller to use its existing restore fallback.
pub(super) unsafe fn start(w: HWND, epoch: u64) -> bool {
    let original = owner(w);
    let latest = || focus::is_newest(epoch) && owner(w) == original;
    if original.1 == 0 || !latest() { return true; }
    if GetForegroundWindow() != w {
        if SetForegroundWindow(w) == 0 && latest() && GetForegroundWindow() != w {
            focus::ensure_foreground(w, latest);
        }
        if !latest() { return true; }
        // Cross-thread activation is asynchronous. Give the window a chance to process it
        // before SC_RESTORE can overtake it in the posted-message queue (Old New Thing, 2016-11-18).
        SendMessageTimeoutW(w, WM_NULL, 0, 0, SMTO_ABORTIFHUNG | SMTO_ERRORONEXIT, 80, null_mut());
    }
    // Another switch or the app itself may have restored the window during activation.
    // Sending SC_RESTORE to an already maximized window would unmaximize it.
    if !latest() || IsIconic(w) == 0 { return true; }
    if PostMessageW(w, WM_SYSCOMMAND, SC_RESTORE as usize, 0) == 0 {
        return !latest();
    }
    // A successful post does not guarantee the app handled it. Give it the same confirmation
    // budget as fg::force_restore. Never reactivate a window the user has since left.
    for _ in 0..12 {
        if !latest() || IsIconic(w) == 0 || IsWindowVisible(w) == 0 { return true; }
        std::thread::sleep(std::time::Duration::from_millis(10));
    }
    !latest() || IsIconic(w) == 0 || IsWindowVisible(w) == 0 || GetForegroundWindow() != w
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_corrected_rectangle_or_lost_maximize_flag_still_uses_placement() {
        assert!(!can_maximize(0, false));
        assert!(!can_maximize(WPF_RESTORETOMAXIMIZED, true));
        assert!(can_maximize(WPF_RESTORETOMAXIMIZED, false));
    }

    #[test]
    fn restores_post_one_command_and_preserve_maximized_state() {
        use windows_sys::Win32::{System::{StationsAndDesktops::*, Threading::GetCurrentThreadId}, UI::Input::Ime::ImmDisableIME};

        unsafe extern "system" fn view(w: HWND, msg: u32, a: WPARAM, b: LPARAM) -> LRESULT {
            if msg == WM_SYSCOMMAND && a == SC_RESTORE as usize {
                SetWindowLongPtrW(w, GWLP_USERDATA, GetWindowLongPtrW(w, GWLP_USERDATA) + 1);
            }
            DefWindowProcW(w, msg, a, b)
        }

        unsafe {
            // Use a private desktop so tests never take focus on the user's desktop.
            let original = GetThreadDesktop(GetCurrentThreadId());
            let name = wide(&format!("WinRustRestoreTest-{}", std::process::id()));
            let desk = CreateDesktopW(name.as_ptr(), null(), null(), 0, DESKTOP_CREATEWINDOW | DESKTOP_READOBJECTS | DESKTOP_WRITEOBJECTS, null());
            assert!(!desk.is_null());
            assert_ne!(SetThreadDesktop(desk), 0);
            ImmDisableIME(GetCurrentThreadId());
            let hi = GetModuleHandleW(null());
            let class = wide("WinRustRestoreView");
            let wc = WNDCLASSW { lpfnWndProc: Some(view), hInstance: hi, lpszClassName: class.as_ptr(), ..zeroed() };
            assert_ne!(RegisterClassW(&wc), 0);
            let w = CreateWindowExW(0, class.as_ptr(), null(), WS_OVERLAPPEDWINDOW | WS_VISIBLE, 10, 10, 320, 200, null_mut(), null_mut(), hi, null());
            assert!(!w.is_null());
            let pump = || {
                let mut msg = zeroed();
                while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 { DispatchMessageW(&msg); }
            };
            for maximized in [false, true] {
                ShowWindow(w, if maximized { SW_SHOWMAXIMIZED } else { SW_NORMAL });
                ShowWindow(w, SW_MINIMIZE);
                assert_ne!(IsIconic(w), 0);
                let epoch = focus::new_switch();
                assert!(start(w, epoch - 1));
                pump();
                assert_ne!(IsIconic(w), 0);
                SetWindowLongPtrW(w, GWLP_USERDATA, 0);
                // Run the real worker while this thread services its activation and restore messages.
                let raw = (desk as usize, w as usize);
                let worker = std::thread::spawn(move || {
                    assert_ne!(SetThreadDesktop(raw.0 as _), 0);
                    start(raw.1 as HWND, epoch)
                });
                assert_eq!(GetWindowLongPtrW(w, GWLP_USERDATA), 0);
                while !worker.is_finished() {
                    pump();
                    std::thread::sleep(std::time::Duration::from_millis(1));
                }
                assert!(worker.join().unwrap());
                pump();
                assert_eq!(GetWindowLongPtrW(w, GWLP_USERDATA), 1);
                assert_eq!(IsIconic(w), 0);
                assert_eq!(IsZoomed(w) != 0, maximized);
            }
            DestroyWindow(w);
            UnregisterClassW(class.as_ptr(), hi);
            SetThreadDesktop(original);
            CloseDesktop(desk);
        }
    }
}
