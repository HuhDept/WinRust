//! Alt+Esc out of a full screen window. Windows puts the next window in front without minimizing the game, so the bar
//! waited out the time meant for a game that only switches modes, and longer while Windows still reported a full screen
//! game. The key now counts as leaving, as a pick in the Alt+Tab switcher does (`FS_LEFT`).

use super::*;
use super::rules::{key_expired, left_by_key};

/// Posted by the keyboard hook: Alt+Esc was pressed.
pub(crate) const ALT_ESC: u32 = WM_APP + 60;

/// Esc going down with Alt held, and neither Ctrl nor Win: Windows' own Alt+Esc (Shift+Alt+Esc goes the other way).
pub(super) fn is_alt_esc(vk: u32, down: bool, alt: bool, ctrl: bool, win: bool) -> bool {
    down && vk == VK_ESCAPE as u32 && alt && !ctrl && !win
}

/// Called by the keyboard hook for every key. Alt+Esc is told to the bar and passed on to Windows all the same.
pub(crate) unsafe fn hook_key(vk: u32, down: bool, injected: bool) {
    if injected || SWITCHING.load(Relaxed) {
        return;
    }
    let held = |v: u16| GetAsyncKeyState(v as i32) < 0;
    if is_alt_esc(vk, down, held(VK_MENU), held(VK_CONTROL), held(VK_LWIN) || held(VK_RWIN)) {
        PostMessageW(BAR.load(Relaxed) as HWND, ALT_ESC, 0, 0);
    }
}

/// The bar got `ALT_ESC`.
pub(crate) unsafe fn on_alt_esc() {
    FS_LEFT.set(now_ms());
}

/// The user went from the full screen window to another program's window with the keys and is still there: Windows goes
/// on reporting some games as full screen for seconds after that.
pub(super) unsafe fn left_with_keys(fg: HWND) -> bool {
    let game = FS_WND.get() as HWND;
    if key_expired(FS_LEFT.get(), now_ms(), fg == game || IsWindow(game) == 0) {
        FS_LEFT.set(0);
    }
    left_by_key(FS_LEFT.get(), !game.is_null() && super::detect::front_of_another_program(game, fg).is_some())
}

#[cfg(test)]
mod tests {
    use super::is_alt_esc;
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::{VK_ESCAPE, VK_TAB};

    #[test]
    fn only_alt_esc_counts() {
        let esc = VK_ESCAPE as u32;
        assert!(is_alt_esc(esc, true, true, false, false));
        assert!(!is_alt_esc(esc, false, true, false, false)); // the release
        assert!(!is_alt_esc(esc, true, false, false, false)); // Esc alone
        assert!(!is_alt_esc(esc, true, true, true, false)); // Ctrl+Alt+Esc
        assert!(!is_alt_esc(esc, true, true, false, true)); // Win held
        assert!(!is_alt_esc(VK_TAB as u32, true, true, false, false)); // Alt+Tab has its own switcher
    }
}
