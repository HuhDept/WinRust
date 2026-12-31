//! Both sizes of Search ask the same providers. Only the local fallback needs the field geometry (#5016).
use super::*;

const LAUNCH_TIMER: usize = 0x5016;
thread_local! {
    static WAITING: Cell<Option<(HWND, HWND, u64)>> = const { Cell::new(None) };
}

#[derive(Debug, PartialEq, Eq)]
enum Request { Opened, Waiting, Fallback, Cancelled }

/// On the initial click, wait only if the launcher could be started. Subsequent ticks use the deadline.
fn request(cancelled: bool, open: impl FnOnce() -> bool, wait: impl FnOnce() -> bool) -> Request {
    if cancelled { Request::Cancelled }
    else if open() { Request::Opened }
    else if wait() { Request::Waiting }
    else { Request::Fallback }
}

/// A second click cancels a pending request. A cold launcher creates a hidden window and waits for
/// WM_HOTKEY, so starting the process alone would make the first click do nothing.
pub(crate) unsafe fn search_click(bar: HWND) {
    let main = BAR.load(Relaxed) as HWND;
    if WAITING.take().is_some() {
        KillTimer(main, LAUNCH_TIMER);
        return;
    }
    let action = request(false, || open_launcher(), || {
        let exe = PathBuf::from(i18n::launch::program_files_dir()).join(r"rs-search\rs-launcher.exe");
        exe.is_file() && i18n::launch::program(&exe.to_string_lossy())
            && SetTimer(main, LAUNCH_TIMER, 50, Some(wait_for_launcher)) != 0
    });
    if action == Request::Fallback {
        fallback(bar);
    } else {
        if fly::any_open() { fly::close_now(); }
        if action == Request::Waiting {
            WAITING.set(Some((bar, GetForegroundWindow(), now_ms() + 2000)));
        }
    }
}

unsafe extern "system" fn wait_for_launcher(main: HWND, _: u32, id: usize, _: u32) {
    let Some((bar, fg, deadline)) = WAITING.get() else { return };
    let cancelled = GetForegroundWindow() != fg || fly::any_open() || (bar != main && !second::is_bar(bar));
    let action = request(cancelled, || open_launcher(), || now_ms() < deadline);
    if action == Request::Waiting { return; }
    KillTimer(main, id);
    WAITING.set(None);
    if action == Request::Fallback { fallback(bar); }
}

/// Win+S is Explorer's own command here. Topbar skips its tagged input. Never turn a held Shift
/// into a screen snip, or send a shortcut into an Explorer-less session.
fn native_search(explorer: bool, mods: u32, blocked: impl FnOnce() -> bool, send: impl FnOnce(&[u16]) -> bool) -> bool {
    explorer && mods == 0 && !blocked() && send(&[VK_LWIN, b'S' as u16])
}

unsafe fn fallback(bar: HWND) {
    use winrust_common::shell_block as shell;
    let blocked = || shell::debugger(shell::search_host_exe(i18n::windows_build()))
        .is_some_and(|d| shell::is_search_block_debugger(&d));
    if native_search(!find_other("Shell_TrayWnd").is_null(), i18n::shortcuts::current_mods(), blocked, |chord| try_keys(chord)) {
        if fly::any_open() { fly::close_now(); }
        return;
    }
    // Without an external provider keep Start's app search, anchored to the bar that was clicked (#228).
    fly::toggle_click(fly::Kind::Start);
    if !fly::is_open(fly::Kind::Start) { return; }
    if bar != BAR.load(Relaxed) as HWND {
        second::position_search_fallback(bar);
    } else if search_slots() > 1 {
        let (mut r, mut c): (RECT, RECT) = (zeroed(), zeroed());
        GetWindowRect(bar, &mut r);
        GetClientRect(bar, &mut c);
        if let Some(x) = layout(c.right).lead_pos(SEARCH) {
            fly::move_over_pill(r.left + x);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn running_launcher_wins_and_a_cold_start_waits_for_its_window() {
        assert_eq!(request(false, || true, || panic!()), Request::Opened);
        assert_eq!(request(false, || false, || true), Request::Waiting);
        assert_eq!(request(false, || false, || false), Request::Fallback);
        assert_eq!(request(true, || panic!(), || panic!()), Request::Cancelled);
    }

    #[test]
    fn explorer_search_uses_the_system_chord_and_falls_back_on_input_failure() {
        for sent in [true, false] {
            assert_eq!(native_search(true, 0, || false, |keys| {
                assert_eq!(keys, [VK_LWIN, b'S' as u16]);
                sent
            }), sent);
        }
    }

    #[test]
    fn local_app_search_survives_missing_explorer_blocked_search_and_held_modifiers() {
        assert!(!native_search(false, 0, || panic!(), |_| panic!()));
        assert!(!native_search(true, 0, || true, |_| panic!()));
        for mods in [MOD_SHIFT, MOD_CONTROL, MOD_ALT, MOD_WIN] {
            assert!(!native_search(true, mods, || panic!(), |_| panic!()));
        }
    }
}
