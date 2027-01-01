//! Explorer process watching, stale `EXPLORER_GONE` filtering, and tray host recovery.

use super::*;

thread_local! {
    static WATCHED: Cell<u32> = const { Cell::new(0) }; // explorer PID watched by `watch_explorer`
    static HOST_WAIT: Cell<(u64, bool)> = const { Cell::new((0, false)) }; // host gone: deadline (ms), explorer ready last tick
}

/// Clears the currently watched Explorer PID (called when releasing our tray host).
pub(super) fn clear_watch() {
    WATCHED.set(0);
}

/// Ignores stale `EXPLORER_GONE` posts after closing starts, when a newer Explorer is already live, or for an unwatched PID.
pub(super) fn should_ignore_explorer_gone(closing: bool, watched_pid: u32, gone_pid: u32, live_pid: u32) -> bool {
    closing
        || (gone_pid != 0 && live_pid != 0 && live_pid != gone_pid)
        || (watched_pid != 0 && gone_pid != watched_pid)
        || (watched_pid == 0 && gone_pid != 0 && live_pid != 0)
}

/// Posts `EXPLORER_GONE` to `bar` when the process owning Explorer's taskbar `tray` exits.
pub(crate) unsafe fn watch_explorer(bar: HWND, tray: HWND) {
    let pid = if tray.is_null() { 0 } else { window_pid(tray) };
    if pid == 0 || WATCHED.get() == pid {
        return;
    }
    use windows_sys::Win32::System::Threading::{INFINITE, PROCESS_SYNCHRONIZE, WaitForSingleObject};
    let p = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
    if p.is_null() {
        return;
    }
    WATCHED.set(pid);
    let (p, bar) = (p as usize, bar as usize);
    let started = crate::shared::spawn(move || unsafe {
        WaitForSingleObject(p as HANDLE, INFINITE);
        CloseHandle(p as HANDLE);
        PostMessageW(bar as HWND, EXPLORER_GONE, pid as WPARAM, 0);
    });
    if !started {
        CloseHandle(p as HANDLE);
        WATCHED.set(0); // retried by `ensure_watched` on the 1 s timer
    }
}

/// True when `ensure_watched` should attach a process watcher for `live_pid`.
pub(super) fn should_retry_watch(closing: bool, watched_pid: u32, live_pid: u32) -> bool {
    !closing && live_pid != 0 && live_pid != watched_pid
}

/// Retries attaching `watch_explorer` after a transient `OpenProcess` or thread-spawn failure, or Explorer PID swap.
pub(crate) unsafe fn ensure_watched(bar: HWND) {
    if bar.is_null() {
        return;
    }
    let tray = find_other("Shell_TrayWnd");
    let live_pid = if tray.is_null() { 0 } else { window_pid(tray) };
    if should_retry_watch(CLOSING.load(Relaxed), WATCHED.get(), live_pid) {
        watch_explorer(bar, tray);
    }
}

/// Explorer's process ended, and Winlogon starts a new one at once. That one becomes the shell only in part when it finds
/// our Shell_TrayWnd before its own: windows opened from then on got no virtual desktop (GetWindowDesktopId failed with
/// TYPE_E_ELEMENTNOTFOUND) and showed on every desktop. Like at sign-in (wait_for_explorer), the host is gone until the new
/// Explorer is the shell with its taskbar up, or 15 s have passed; at once when no Explorer is coming (rs-shell lent it).
pub(crate) unsafe fn explorer_gone(bar: HWND, gone_pid: u32) {
    let closing = CLOSING.load(Relaxed);
    let cur = find_other("Shell_TrayWnd");
    let live_pid = if cur.is_null() { 0 } else { window_pid(cur) };
    if should_ignore_explorer_gone(closing, WATCHED.get(), gone_pid, live_pid) {
        if !closing && live_pid != 0 && live_pid != gone_pid {
            if WATCHED.get() == gone_pid {
                WATCHED.set(0);
            }
            // Only drop the exited PID's direct slots; keep LAST_APPBAR and our live tray host intact.
            if gone_pid != 0 {
                placement::explorer_appbar::on_explorer_gone(gone_pid);
            }
            watch_explorer(bar, cur);
        }
        return;
    }
    WATCHED.set(0);
    placement::on_explorer_gone(gone_pid);
    argus::release(bar);
    let host = HOST.replace(null_mut());
    HOST_HWND.store(0, Relaxed);
    if host.is_null() {
        return;
    }
    DestroyWindow(host); // and its TrayNotifyWnd child
    NOTIFY.set(null_mut());
    HOST_RECT.set(None);
    NOTIFY_RECT.set(None);
    appbar::clear();
    if !winrust_common::settings::explorer_comes() {
        crate::startup::ensure_hide_minimized();
        crate::startup::claim_taskman(bar);
        create_host();
        announce();
        return;
    }
    HOST_WAIT.set((now_ms() + 15_000, false));
    SetTimer(bar, HOST_TIMER, 500, None);
}

/// `HOST_TIMER`: brings our tray host back once the new Explorer stays ready for two ticks in a row (or after 15 s).
pub(crate) unsafe fn host_back(bar: HWND) {
    if CLOSING.load(Relaxed) {
        KillTimer(bar, HOST_TIMER);
        return;
    }
    let (due, was) = HOST_WAIT.get();
    let ready = winrust_common::settings::explorer_ready();
    HOST_WAIT.set((due, ready));
    if !(ready && was) && now_ms() < due {
        return;
    }
    KillTimer(bar, HOST_TIMER);
    if !ready {
        crate::startup::ensure_hide_minimized();
        crate::startup::claim_taskman(bar);
    }
    create_host();
    announce();
}

#[cfg(test)]
mod tests {
    use super::{should_ignore_explorer_gone, should_retry_watch};

    #[test]
    fn explorer_gone_ignores_closing_stale_and_replaced_pids() {
        assert!(should_ignore_explorer_gone(false, 0, 100, 200));
        assert!(should_ignore_explorer_gone(false, 100, 100, 200));
        assert!(!should_ignore_explorer_gone(false, 100, 100, 0));
        assert!(should_ignore_explorer_gone(false, 200, 100, 0));
        assert!(should_ignore_explorer_gone(true, 100, 100, 0));
        assert!(should_ignore_explorer_gone(false, 0, 100, 100));
        assert!(!should_ignore_explorer_gone(false, 0, 100, 0));
    }

    #[test]
    fn retry_watch_tracks_live_replaced_explorer_pid() {
        assert!(should_retry_watch(false, 100, 200));
        assert!(should_retry_watch(false, 0, 200));
        assert!(!should_retry_watch(false, 200, 200));
        assert!(!should_retry_watch(true, 0, 200));
        assert!(!should_retry_watch(false, 100, 0));
    }
}
