//! topbar: tray icon click forwarding and right-click foreground handoff.

use super::*;
use windows_sys::Win32::System::Threading::{AttachThreadInput, GetCurrentThreadId};

const ASFW_ANY: u32 = u32::MAX;

thread_local! {
    static LAST_CLICK: Cell<(usize, u32, u32)> = const { Cell::new((0, 0, 0)) }; // (icon window, icon id, tick) of the last left click
}

pub(super) fn packed_position(pt: POINT) -> usize {
    ((pt.x as u32 & 0xffff) | (pt.y as u32) << 16) as usize
}

pub(super) unsafe fn post_icon_at(hwnd: HWND, uid: u32, cb: u32, ver: u32, ev: u32, pt: POINT) {
    if ver >= 4 {
        PostMessageW(hwnd, cb, packed_position(pt), (ev | (uid & 0xffff) << 16) as isize);
    } else {
        PostMessageW(hwnd, cb, uid as usize, ev as isize);
    }
}

/// Callback event sequence Explorer sends for a tray click: raw button messages always, plus
/// `NIN_SELECT` / `WM_CONTEXTMENU` from version 3 on (Steam and other apps rely on button-up / dblclk, #115).
pub(super) fn click_events(left: bool, ver: u32, double: bool) -> &'static [u32] {
    match (left, ver >= 3, double) {
        (true, false, false) => &[WM_LBUTTONDOWN, WM_LBUTTONUP],
        (true, false, true) => &[WM_LBUTTONDOWN, WM_LBUTTONUP, WM_LBUTTONDBLCLK],
        (true, true, false) => &[WM_LBUTTONDOWN, WM_LBUTTONUP, 0x400], // NIN_SELECT
        (true, true, true) => &[WM_LBUTTONDOWN, WM_LBUTTONUP, 0x400, WM_LBUTTONDBLCLK],
        (false, false, _) => &[WM_RBUTTONDOWN, WM_RBUTTONUP],
        (false, true, _) => &[WM_RBUTTONDOWN, WM_RBUTTONUP, WM_CONTEXTMENU],
    }
}

/// Keeps left-clicks scoped to `owner_pid`, and grants `ASFW_ANY` on right-clicks so helper processes
/// that display the icon's menu (#1001, #5127) can take foreground.
pub(super) fn allow_fg_target(left: bool, owner_pid: u32) -> u32 {
    if left { owner_pid } else { ASFW_ANY }
}

/// Whether `tray_click` should give foreground to the icon's callback window before posting messages.
/// Never runs on left-clicks, visible windows (would raise the app frame), non-top-level windows
/// (`HWND_MESSAGE`/child), our own process, or hung owners. For `ver >= 3` (including Qt 5.15
/// `NOTIFYICON_VERSION_4`, which calls `SetForegroundWindow(m_hwnd)` on its hidden message window in
/// `WM_CONTEXTMENU`, #5127), foreground is handed off even if `AllowSetForegroundWindow` returned true;
/// for legacy `ver < 3`, only when `AllowSetForegroundWindow` failed.
#[allow(clippy::too_many_arguments)]
pub(super) fn should_focus_hidden_owner(
    left: bool,
    ver: u32,
    allow_ok: bool,
    owner_visible: bool,
    owner_top_level: bool,
    owner_hung: bool,
    owner_pid: u32,
    own_pid: u32,
) -> bool {
    !left
        && owner_pid != 0
        && owner_pid != own_pid
        && !owner_visible
        && owner_top_level
        && !owner_hung
        && (ver >= 3 || !allow_ok)
}

pub(super) unsafe fn is_top_level_window(hwnd: HWND) -> bool {
    let desktop = GetDesktopWindow();
    !desktop.is_null() && GetAncestor(hwnd, GA_PARENT) == desktop
}

/// Hands foreground to a hidden top-level tray owner window before `WM_CONTEXTMENU` is posted (#5127).
/// Uses `AttachThreadInput` only if direct `SetForegroundWindow` fails and the current foreground window
/// is responsive. Never calls `BringWindowToTop` or `SetFocus`, and never injects keystrokes.
unsafe fn focus_hidden_tray_owner(hwnd: HWND) {
    if SetForegroundWindow(hwnd) != 0 && GetForegroundWindow() == hwnd {
        return;
    }
    let me = GetCurrentThreadId();
    let fg = GetForegroundWindow();
    let ft = if fg.is_null() { 0 } else { GetWindowThreadProcessId(fg, null_mut()) };
    let fg_hung = !fg.is_null() && IsHungAppWindow(fg) != 0;
    let attach = winrust_common::fg::should_attach(me, ft, fg_hung) && AttachThreadInput(me, ft, 1) != 0;
    SetForegroundWindow(hwnd);
    if attach {
        AttachThreadInput(me, ft, 0);
    }
}

/// Identifies the tray icon kept on the bar at hit-test `h` by `(hwnd, uid, guid)` so duplicate-exe Qt icons (#3372)
/// and distinct GUID icons sharing `(hwnd, 0)` stay distinct.
pub(crate) fn tray_owner(h: i32) -> Option<(usize, u32, [u8; 16])> {
    let slot = usize::try_from(h - TAPP).ok().filter(|s| (1..100).contains(s))?;
    bar_idx().get(slot - 1).and_then(|&i| TAPPS.with_borrow(|t| t.get(i).map(|x| (x.hwnd as usize, x.uid, x.guid))))
}

/// Posts the same messages explorer would for a click on the icon; the app shows its own window or menu.
pub(crate) unsafe fn tray_click(t: (HWND, u32, u32, u32), left: bool) {
    let (hwnd, uid, cb, ver) = t;
    if cb == 0 || hwnd.is_null() {
        return;
    }
    let mut pid = 0u32;
    GetWindowThreadProcessId(hwnd, &mut pid);
    if pid == 0 {
        return;
    }
    // Set menu grace before any foreground handoff or post so both main bar and overflow protect helper menus (#1001, #5127).
    if !left {
        popups::note_tray_menu(pid);
    }
    let allow_ok = AllowSetForegroundWindow(allow_fg_target(left, pid)) != 0;
    if !left {
        let visible = IsWindowVisible(hwnd) != 0;
        let top_level = !visible && is_top_level_window(hwnd);
        let hung = top_level && IsHungAppWindow(hwnd) != 0;
        if should_focus_hidden_owner(left, ver, allow_ok, visible, top_level, hung, pid, std::process::id()) {
            focus_hidden_tray_owner(hwnd);
        }
    }
    // Snapshot cursor coordinates once so every message in this click shares the exact same anchor.
    let mut pt = POINT::default();
    if ver >= 4 { GetCursorPos(&mut pt); }
    let post = |ev| post_icon_at(hwnd, uid, cb, ver, ev, pt);
    let now = windows_sys::Win32::System::SystemInformation::GetTickCount();
    let prev = if left { LAST_CLICK.replace((hwnd as usize, uid, now)) } else { (0, 0, 0) };
    let double = left && (prev.0, prev.1) == (hwnd as usize, uid) && now.wrapping_sub(prev.2) <= GetDoubleClickTime();
    if double {
        LAST_CLICK.set((0, 0, 0)); // a third click starts a new pair
    }
    for &ev in click_events(left, ver, double) {
        post(ev);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn click_events_preserve_button_and_version_sequences() {
        assert_eq!(click_events(true, 0, false), [WM_LBUTTONDOWN, WM_LBUTTONUP]);
        assert_eq!(click_events(true, 0, true), [WM_LBUTTONDOWN, WM_LBUTTONUP, WM_LBUTTONDBLCLK]);
        assert_eq!(click_events(true, 3, false), [WM_LBUTTONDOWN, WM_LBUTTONUP, 0x400]);
        assert_eq!(click_events(true, 4, true), [WM_LBUTTONDOWN, WM_LBUTTONUP, 0x400, WM_LBUTTONDBLCLK]);
        assert_eq!(click_events(false, 0, false), [WM_RBUTTONDOWN, WM_RBUTTONUP]);
        assert_eq!(click_events(false, 3, false), [WM_RBUTTONDOWN, WM_RBUTTONUP, WM_CONTEXTMENU]);
        assert_eq!(click_events(false, 4, true), [WM_RBUTTONDOWN, WM_RBUTTONUP, WM_CONTEXTMENU]);
    }

    #[test]
    fn allow_fg_target_scopes_left_click_and_broadens_right_click() {
        assert_eq!(allow_fg_target(true, 1234), 1234);
        assert_eq!(allow_fg_target(false, 1234), ASFW_ANY);
    }

    #[test]
    fn hidden_owner_focus_only_targets_responsive_foreign_hidden_top_level_windows() {
        // Qt 5.15 (ver 4) and ver 3 right-clicks focus hidden top-level foreign owners even if ASFW succeeded.
        assert!(should_focus_hidden_owner(false, 4, true, false, true, false, 42, 1));
        assert!(should_focus_hidden_owner(false, 3, true, false, true, false, 42, 1));
        assert!(should_focus_hidden_owner(false, 4, false, false, true, false, 42, 1));
        // Legacy ver < 3 focuses hidden owner only when AllowSetForegroundWindow failed.
        assert!(!should_focus_hidden_owner(false, 0, true, false, true, false, 42, 1));
        assert!(should_focus_hidden_owner(false, 0, false, false, true, false, 42, 1));
        // Never on left click, visible window, non-top-level window, hung owner, zero PID, or own process.
        assert!(!should_focus_hidden_owner(true, 4, false, false, true, false, 42, 1));
        assert!(!should_focus_hidden_owner(false, 4, false, true, true, false, 42, 1));
        assert!(!should_focus_hidden_owner(false, 4, false, false, false, false, 42, 1));
        assert!(!should_focus_hidden_owner(false, 4, false, false, true, true, 42, 1));
        assert!(!should_focus_hidden_owner(false, 4, false, false, true, false, 0, 1));
        assert!(!should_focus_hidden_owner(false, 4, false, false, true, false, 1, 1));
    }

    #[test]
    fn packed_position_preserves_signed_coordinates() {
        assert_eq!(packed_position(POINT { x: 100, y: 200 }), 100 | (200 << 16));
        assert_eq!(packed_position(POINT { x: -100, y: -200 }), 0xff38_ff9c);
    }

    #[test]
    fn top_level_check_accepts_hidden_popup_and_rejects_message_and_child_windows() {
        unsafe {
            let popup = CreateWindowExW(WS_EX_NOACTIVATE, wide("STATIC").as_ptr(), null(),
                WS_POPUP, -28000, -25100, 10, 10, null_mut(), null_mut(), GetModuleHandleW(null()), null());
            let msg_only = CreateWindowExW(0, wide("STATIC").as_ptr(), null(),
                0, 0, 0, 0, 0, HWND_MESSAGE, null_mut(), GetModuleHandleW(null()), null());
            let child = CreateWindowExW(0, wide("STATIC").as_ptr(), null(),
                WS_CHILD, 0, 0, 1, 1, popup, null_mut(), GetModuleHandleW(null()), null());
            assert!(!popup.is_null() && !msg_only.is_null() && !child.is_null());
            assert!(is_top_level_window(popup));
            assert!(!is_top_level_window(msg_only));
            assert!(!is_top_level_window(child));
            DestroyWindow(msg_only);
            DestroyWindow(popup);
        }
    }
}
