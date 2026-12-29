//! Explorer's taskbar while it takes no messages. At a sign-in Explorer is busy for seconds, and a plain SHAppBarMessage or
//! ShowWindow waits for it: the bar was not on the screen until then. What could not be asked is asked by the bar's tick.
use super::*;

const WAIT_MS: u32 = 60;

thread_local! { static EARLY: Cell<bool> = const { Cell::new(false) }; } // something was not asked because Explorer was busy

unsafe fn answers(w: HWND) -> bool {
    let mut out = 0usize;
    w.is_null() || SendMessageTimeoutW(w, WM_NULL, 0, 0, SMTO_ABORTIFHUNG, WAIT_MS, &mut out) != 0 || IsWindow(w) == 0
}

/// Whether Explorer's taskbar (when there is one) takes messages.
unsafe fn tray_answers() -> bool { answers(find_other("Shell_TrayWnd")) }

/// Whether Explorer has to be asked later. Stays true until the tick has caught up, so the user's own taskbar mode is read
/// before anything changes it.
pub(crate) unsafe fn busy() -> bool {
    if !EARLY.get() && !tray_answers() {
        EARLY.set(true);
        winrust_common::startlog::mark("bar", "Explorer is busy: not waiting for it");
    }
    EARLY.get()
}

/// `SHAppBarMessage` that does not wait for a busy Explorer: 0 then.
pub(crate) unsafe fn ask_appbar(msg: u32, ab: &mut APPBARDATA) -> usize {
    if busy() { 0 } else { SHAppBarMessage(msg, ab) }
}

/// The bar's tick: once Explorer answers again, everything it was too busy for.
pub(crate) unsafe fn catch_up(bar: HWND) {
    if !EARLY.get() || !tray_answers() { return; }
    EARLY.set(false);
    OLD_STATE.set(remember_taskbar_state()); // first: hiding changes it
    appbar_new(bar);
    hide_taskbar();
    place(bar);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_window_whose_thread_is_busy_does_not_hold_the_bar_up() {
        let (tx, rx) = std::sync::mpsc::channel();
        let (go, wait) = std::sync::mpsc::channel::<()>();
        let other = thread::spawn(move || unsafe {
            let w = CreateWindowExW(WS_EX_NOACTIVATE, wide("STATIC").as_ptr(), null(), WS_POPUP, 0, 0, 1, 1, null_mut(), null_mut(), GetModuleHandleW(null()), null());
            tx.send(w as usize).unwrap();
            let _ = wait.recv(); // takes no messages until then
            DestroyWindow(w);
        });
        let w = rx.recv().unwrap() as HWND;
        let t = std::time::Instant::now();
        unsafe {
            assert!(!answers(w));
            assert!(t.elapsed() < std::time::Duration::from_secs(2));
            assert!(answers(null_mut())); // no Explorer: nothing to wait for
            go.send(()).unwrap();
            other.join().unwrap();
            assert!(answers(w)); // it has gone meanwhile
        }
    }
}
