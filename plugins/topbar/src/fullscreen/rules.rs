//! When a fullscreen window counts as left, with no Windows call.

use windows_sys::Win32::UI::WindowsAndMessaging::{
    WS_CAPTION, WS_EX_APPWINDOW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP,
    WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_EX_TRANSPARENT, WS_POPUP, WS_THICKFRAME,
};

const FRONT_STABLE_MS: u64 = 200;

/// A full screen window that is minimized or hidden while another program's window holds the front has been left (Win key,
/// Win+D, the game stepped aside): no game mode switch looks like that, so the bar need not wait out the settling time.
/// `stable_ms` is how long that other window has held the front.
pub(crate) fn left_for_real(minimized: bool, other_program_in_front: bool, stable_ms: u64) -> bool {
    minimized && other_program_in_front && stable_ms >= FRONT_STABLE_MS
}

/// Telegram Desktop's fullscreen media viewer closes by hiding its window and giving the front back to the chat window of
/// the same process (#2003): the viewer still exists and the foreground window is no other program, so neither the "gone"
/// nor the "another program" rule fires and the bar waited out the whole settling time. A hidden fullscreen window with a
/// shown, not minimized, not fullscreen window of its own program in front is the user back in that app: no wait. A game
/// switching modes keeps its window shown, or brings up a fullscreen window of its own.
pub(crate) fn back_to_own_window(hidden: bool, same_process: bool, fg_shown: bool, fg_minimized: bool, fg_fullscreen: bool) -> bool {
    hidden && same_process && fg_shown && !fg_minimized && !fg_fullscreen
}

/// Foreground-window facts that can change when a window enters or leaves fullscreen without a new foreground handle
/// (Alt+Enter switches `WS_POPUP`/rect, a display-mode change moves the monitor rect).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct FgSample {
    pub(crate) fg: isize,
    pub(crate) style: u32,
    pub(crate) rect: [i32; 4],
    pub(crate) monitor: [i32; 4],
}

/// Whether the foreground window changed enough to ask the kernel for exclusive display ownership again.
pub(crate) fn fg_needs_exclusive_sample(prev: Option<FgSample>, cur: FgSample) -> bool {
    prev != Some(cur)
}

/// Shell hook notifications that can signal a fullscreen transition without changing the foreground window (#3148):
/// HSHELL_WINDOWACTIVATED (4), HSHELL_RUDEAPPACTIVATED (0x8004), or HSHELL_WINDOWDESTROYED (2) for the tracked window.
pub(crate) fn shell_hook_checks_fullscreen(wp: usize, w: isize, fs_wnd: isize) -> bool {
    matches!(wp, 4 | 0x8004) || (wp == 2 && w != 0 && w == fs_wnd)
}

/// DWMWA_CLOAKED flag set by the Windows shell when a window lives on another virtual desktop.
pub(crate) const DWM_CLOAKED_SHELL: u32 = 2;

/// A fullscreen window cloaked by the shell has moved off the active virtual desktop (#3990):
/// a display-mode switch never sets DWM_CLOAKED_SHELL, so the bar can return without waiting out the settling window.
pub(crate) fn cloaked_on_other_desktop(cloaked: u32) -> bool {
    cloaked & DWM_CLOAKED_SHELL != 0
}

/// Clears the tracked fullscreen window when it was destroyed, restored with a window frame,
/// or cloaked onto another virtual desktop so stale handles never keep the bar hidden (#5193).
pub(crate) fn should_clear_fs_wnd(is_valid_window: bool, same_fg_with_frame: bool, cloaked_other_desktop: bool) -> bool {
    !is_valid_window || same_fg_with_frame || cloaked_other_desktop
}

/// Whether a `QUNS_RUNNING_D3D_FULL_SCREEN` (3) report should mark the foreground window's monitor fullscreen (#5409).
/// Windows can leave QUNS stuck at 3 after a fullscreen game exits. Tool windows without `WS_EX_APPWINDOW` and minimized
/// windows are always rejected here without querying the kernel (minimized fullscreen windows keep their saved monitor via
/// the `iconic` branch below). Other foreground windows pass if they cover a monitor or hold kernel exclusive ownership.
pub(crate) fn quns_d3d_trusts_fg(
    has_covered_monitor: bool,
    iconic: bool,
    ex: u32,
    kernel_exclusive: impl FnOnce() -> bool,
) -> bool {
    if iconic || (ex & WS_EX_TOOLWINDOW != 0 && ex & WS_EX_APPWINDOW == 0) {
        return false;
    }
    has_covered_monitor || kernel_exclusive()
}

/// WinEvent notifications that require a fullscreen re-check for the tracked fullscreen window (#3990):
/// EVENT_OBJECT_CLOAKED (0x8017) fires as soon as Windows cloaks a fullscreen window on a virtual desktop switch.
pub(crate) fn win_event_checks_fullscreen(ev: u32, w: isize, fs_wnd: isize) -> bool {
    ev == 0x8017 && w != 0 && w == fs_wnd
}

/// Keep the 250 ms watch running while auto-hide, dock, desktop-hide, active fullscreen, or exit-settling needs it.
pub(crate) fn needs_fs_poll(autohide: bool, dock: bool, desk_hide: bool, fullscreen: bool, fs_off_pending: bool) -> bool {
    autohide || dock || desk_hide || fullscreen || fs_off_pending
}

/// A borderless overlay without `WS_EX_APPWINDOW` is a screen-capture overlay rather than a fullscreen
/// game or video: either a topmost tool/layered/DirectComposition (`WS_EX_NOREDIRECTIONBITMAP`) window
/// (including Chromium/Electron overlays like QQ's), or a non-activatable tool backdrop (`WS_EX_TOOLWINDOW
/// | WS_EX_NOACTIVATE`, which some capture tools show before promoting it to topmost).
pub(super) fn is_capture_overlay(ex: u32) -> bool {
    if ex & WS_EX_APPWINDOW != 0 {
        return false;
    }
    (ex & WS_EX_TOPMOST != 0 && ex & (WS_EX_TOOLWINDOW | WS_EX_LAYERED | WS_EX_NOREDIRECTIONBITMAP | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE) != 0)
        || (ex & WS_EX_TOOLWINDOW != 0 && ex & WS_EX_NOACTIVATE != 0)
}

/// True when the foreground window is a screen-capture overlay rather than a fullscreen game or video.
/// Matches known capture tools first (portable builds rename Sniplite, so it is matched by prefix) and
/// generic capture overlay styles (`is_capture_overlay`). QQ (#2566) keeps its broader topmost rule,
/// while WeChat 4.x (`Weixin.exe`) and 3.x (`WeChat.exe`) are limited to frameless topmost `WS_POPUP` overlays.
pub(super) fn is_capture_window(file: &str, style: u32, ex: u32, has_owner: impl FnOnce() -> bool) -> bool {
    let name = file.rsplit(['\\', '/']).next().unwrap_or(file);
    const CAPTURE_EXES: [&str; 11] = [
        "snippingtool.exe", "screenclippinghost.exe", "snipaste.exe", "pixpin.exe", "fscapture.exe",
        "greenshot.exe", "sharex.exe", "screentogif.exe", "flameshot.exe", "winshuncapture.exe", "picpick.exe",
    ];
    let known = name.get(..8).is_some_and(|p| p.eq_ignore_ascii_case("sniplite"))
        || CAPTURE_EXES.iter().any(|&c| name.eq_ignore_ascii_case(c));
    if known || is_capture_overlay(ex) {
        return true;
    }
    if ex & WS_EX_TOPMOST == 0 || ex & WS_EX_APPWINDOW != 0 {
        return false;
    }
    if name.eq_ignore_ascii_case("qq.exe") {
        return style & WS_CAPTION != WS_CAPTION || has_owner();
    }
    (name.eq_ignore_ascii_case("weixin.exe") || name.eq_ignore_ascii_case("wechat.exe"))
        && style & WS_POPUP != 0
        && style & WS_CAPTION != WS_CAPTION
        && style & WS_THICKFRAME == 0
}

/// Start brings the bar over a fullscreen game, and a menu opened from that bar keeps it: Start closes as the menu takes its
/// place, and hiding the bar then closed the menu at once, so a game could not be closed from its button. A menu on another
/// monitor's bar does not bring the main bar over the game.
pub(crate) fn flyout_holds_bar(open: Option<crate::fly::Kind>, on_bar_monitor: bool) -> bool {
    open == Some(crate::fly::Kind::Start) || (open == Some(crate::fly::Kind::Menu) && on_bar_monitor)
}

/// Which bars a flyout change raises: the main bar when the flyout holds it (Start, or a menu of its own bar), and
/// every secondary bar while Start or a menu is open (a menu may sit on a secondary bar).
pub(crate) fn raise_bars_for(open: Option<crate::fly::Kind>, on_bar_monitor: bool) -> (bool, bool) {
    let secondary = matches!(open, Some(crate::fly::Kind::Start) | Some(crate::fly::Kind::Menu));
    (flyout_holds_bar(open, on_bar_monitor), secondary)
}

/// Mode-aware variant of `raise_bars_for`: fullscreen Metro Start covers the full monitor above every taskbar, so
/// opening it must never re-raise the primary or secondary bars over the Start window. Compact Metro and other
/// Start styles keep the bar visible and raised as usual.
pub(crate) fn raise_bars_for_mode(open: Option<crate::fly::Kind>, on_bar_monitor: bool, metro_full: bool) -> (bool, bool) {
    if open == Some(crate::fly::Kind::Start) && metro_full {
        return (false, false);
    }
    raise_bars_for(open, on_bar_monitor)
}

#[cfg(test)]
mod tests {
    use super::{
        FgSample, cloaked_on_other_desktop, fg_needs_exclusive_sample, flyout_holds_bar,
        is_capture_window, needs_fs_poll, quns_d3d_trusts_fg, raise_bars_for, raise_bars_for_mode,
        shell_hook_checks_fullscreen, should_clear_fs_wnd, win_event_checks_fullscreen,
        WS_CAPTION, WS_EX_APPWINDOW, WS_EX_LAYERED, WS_EX_NOACTIVATE, WS_EX_NOREDIRECTIONBITMAP,
        WS_EX_TOOLWINDOW, WS_EX_TOPMOST, WS_POPUP, WS_THICKFRAME,
    };
    use crate::fly::Kind;
    use windows_sys::Win32::UI::WindowsAndMessaging::WS_EX_WINDOWEDGE;

    #[test]
    fn exclusive_sample_follows_foreground_style_rect_and_monitor_changes() {
        let base = FgSample { fg: 10, style: 0x00CF_0000, rect: [100, 100, 900, 700], monitor: [0, 0, 1920, 1080] };
        assert!(!fg_needs_exclusive_sample(Some(base), base)); // idle desktop: no kernel sample
        assert!(fg_needs_exclusive_sample(None, base));
        assert!(fg_needs_exclusive_sample(Some(base), FgSample { fg: 20, ..base })); // another foreground window
        assert!(fg_needs_exclusive_sample(Some(base), FgSample { style: 0x9400_0000, ..base })); // Alt+Enter: WS_POPUP
        assert!(fg_needs_exclusive_sample(Some(base), FgSample { rect: [0, 0, 1920, 1080], ..base })); // same HWND resized
        assert!(fg_needs_exclusive_sample(Some(base), FgSample { monitor: [0, 0, 2560, 1440], ..base })); // display mode
    }

    #[test]
    fn a_button_menu_keeps_the_bar_over_a_fullscreen_game() {
        assert!(flyout_holds_bar(Some(Kind::Start), true));
        assert!(flyout_holds_bar(Some(Kind::Start), false));
        assert!(flyout_holds_bar(Some(Kind::Menu), true));
        assert!(!flyout_holds_bar(Some(Kind::Menu), false)); // another monitor's bar: the game keeps this one
        assert!(!flyout_holds_bar(Some(Kind::Cal), true));
        assert!(!flyout_holds_bar(None, true));
    }

    #[test]
    fn a_menu_raises_its_bar_when_it_replaces_start() {
        assert_eq!(raise_bars_for(Some(Kind::Menu), true), (true, true));
        assert_eq!(raise_bars_for(Some(Kind::Menu), false), (false, true)); // raise only the secondary bar, not the game's main bar
        assert_eq!(raise_bars_for(Some(Kind::Start), false), (true, true));
        assert_eq!(raise_bars_for(Some(Kind::Cal), true), (false, false));
        assert_eq!(raise_bars_for(None, true), (false, false));
    }

    #[test]
    fn metro_fullscreen_never_raises_bars_over_start() {
        // Fullscreen Metro Start sits above every taskbar on its monitor.
        assert_eq!(raise_bars_for_mode(Some(Kind::Start), true, true), (false, false));
        assert_eq!(raise_bars_for_mode(Some(Kind::Start), false, true), (false, false));
        // Compact Metro (metro_full = false) and other Start styles keep the taskbar visible and raised.
        assert_eq!(raise_bars_for_mode(Some(Kind::Start), true, false), (true, true));
        assert_eq!(raise_bars_for_mode(Some(Kind::Start), false, false), (true, true));
        // Context menus and non-Start flyouts keep their normal Z-order policy regardless of Metro fullscreen setting.
        assert_eq!(raise_bars_for_mode(Some(Kind::Menu), true, true), (true, true));
        assert_eq!(raise_bars_for_mode(Some(Kind::Menu), false, true), (false, true));
        assert_eq!(raise_bars_for_mode(Some(Kind::Cal), true, true), (false, false));
        assert_eq!(raise_bars_for_mode(None, true, true), (false, false));
    }

    #[test]
    fn shell_hook_triggers_fullscreen_check_on_activation_and_tracked_destroy() {
        assert!(shell_hook_checks_fullscreen(4, 100, 0));
        assert!(shell_hook_checks_fullscreen(0x8004, 100, 0));
        assert!(shell_hook_checks_fullscreen(2, 100, 100));
        assert!(!shell_hook_checks_fullscreen(2, 200, 100));
        assert!(!shell_hook_checks_fullscreen(2, 0, 0));
        assert!(!shell_hook_checks_fullscreen(0x8006, 100, 100));
    }

    #[test]
    fn fs_poll_stays_active_while_fullscreen_even_without_autohide() {
        assert!(needs_fs_poll(false, false, false, true, false));
        assert!(needs_fs_poll(false, false, false, false, true));
        assert!(needs_fs_poll(true, false, false, false, false));
        assert!(!needs_fs_poll(false, false, false, false, false));
    }

    #[test]
    fn stale_fs_wnd_clears_on_destroy_frame_or_cloak() {
        assert!(should_clear_fs_wnd(false, false, false));
        assert!(should_clear_fs_wnd(true, true, false));
        assert!(should_clear_fs_wnd(true, false, true));
        assert!(!should_clear_fs_wnd(true, false, false));
    }

    #[test]
    fn shell_cloak_exits_fullscreen_without_waiting() {
        assert!(!cloaked_on_other_desktop(0));
        assert!(!cloaked_on_other_desktop(1)); // DWM_CLOAKED_APP
        assert!(cloaked_on_other_desktop(2));  // DWM_CLOAKED_SHELL
        assert!(!cloaked_on_other_desktop(4)); // DWM_CLOAKED_INHERITED
        assert!(cloaked_on_other_desktop(1 | 2));
        assert!(cloaked_on_other_desktop(2 | 4));
    }

    #[test]
    fn win_event_triggers_fullscreen_check_on_tracked_cloak() {
        assert!(win_event_checks_fullscreen(0x8017, 100, 100));
        assert!(!win_event_checks_fullscreen(0x8017, 200, 100));
        assert!(!win_event_checks_fullscreen(0x8017, 0, 0));
        assert!(!win_event_checks_fullscreen(0x8018, 100, 100));
        assert!(!win_event_checks_fullscreen(0x8003, 100, 100));
    }

    #[test]
    fn capture_window_exempts_wechat_topmost_popup_overlays() {
        let popup_overlay = 0x9600_0000;
        let no_owner = || false;
        assert!(is_capture_window("Weixin.exe", popup_overlay, WS_EX_TOPMOST, no_owner));
        assert!(is_capture_window(r"C:\Program Files\Tencent\Weixin\Weixin.exe", popup_overlay, WS_EX_TOPMOST, no_owner));
        assert!(is_capture_window("C:/Program Files/Tencent/Weixin/Weixin.exe", popup_overlay, WS_EX_TOPMOST, no_owner));
        assert!(is_capture_window("WeChat.exe", WS_POPUP | 0x1000_0000, WS_EX_TOPMOST, no_owner));
    }

    #[test]
    fn capture_window_rejects_non_overlay_wechat_and_games() {
        let popup_overlay = 0x9600_0000;
        let no_owner = || false;
        assert!(!is_capture_window("WeChatAppEx.exe", popup_overlay, WS_EX_TOPMOST, no_owner));
        assert!(!is_capture_window("Weixin.exe", 0x1600_0000, WS_EX_TOPMOST, no_owner));
        assert!(!is_capture_window("Weixin.exe", popup_overlay | WS_THICKFRAME, WS_EX_TOPMOST, no_owner));
        assert!(!is_capture_window("Weixin.exe", popup_overlay | WS_CAPTION, WS_EX_TOPMOST, || true));
        assert!(!is_capture_window("WeChat.exe", popup_overlay | WS_CAPTION, WS_EX_TOPMOST, || true));
        for exe in ["Weixin.exe", "WeChat.exe", "QQ.exe"] {
            assert!(!is_capture_window(exe, popup_overlay, 0, no_owner), "{exe} ex=0");
            assert!(!is_capture_window(exe, popup_overlay, WS_EX_WINDOWEDGE, no_owner), "{exe} windowedge");
            assert!(!is_capture_window(exe, popup_overlay, WS_EX_TOPMOST | WS_EX_APPWINDOW, no_owner), "{exe} appwindow");
        }
        assert!(!is_capture_window("game.exe", popup_overlay, WS_EX_TOPMOST, no_owner));
    }

    #[test]
    fn capture_window_keeps_qq_and_generic_capture_rules() {
        let popup_overlay = 0x9600_0000;
        let no_owner = || false;
        assert!(is_capture_window("QQ.exe", popup_overlay | WS_CAPTION, WS_EX_TOPMOST, || true));
        assert!(is_capture_window("QQ.exe", popup_overlay, WS_EX_TOPMOST, no_owner));
        assert!(is_capture_window("QQ.exe", popup_overlay | WS_CAPTION, WS_EX_TOPMOST | WS_EX_LAYERED, no_owner));
        assert!(is_capture_window("QQ.exe", popup_overlay | WS_CAPTION, WS_EX_TOPMOST | WS_EX_NOREDIRECTIONBITMAP, no_owner));
        assert!(is_capture_window("Weixin.exe", WS_CAPTION, WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, no_owner));
        assert!(is_capture_window("game.exe", WS_CAPTION, WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE, no_owner));
        assert!(is_capture_window("SnippingTool.exe", popup_overlay, 0, no_owner));
        assert!(is_capture_window("ScreenClippingHost.exe", popup_overlay, 0, no_owner));
        assert!(is_capture_window("Sniplite-portable.exe", popup_overlay, 0, no_owner));
        assert!(!is_capture_window(r"C:\Tools\截图工具.exe", popup_overlay, WS_EX_TOPMOST, no_owner));
    }

    #[test]
    fn capture_window_queries_owner_lazily() {
        let panic_owner = || -> bool { panic!("owner must not be queried") };
        assert!(is_capture_window("Weixin.exe", 0x9600_0000, WS_EX_TOPMOST, panic_owner));
        assert!(!is_capture_window("game.exe", 0x9600_0000, WS_EX_TOPMOST, panic_owner));
        assert!(is_capture_window("QQ.exe", 0x9600_0000, WS_EX_TOPMOST, panic_owner));
    }

    #[test]
    fn quns_d3d_rejects_tool_windows_and_non_covering_popups_without_kernel_ownership() {
        let panic_kernel = || -> bool { panic!("kernel must not be queried") };
        // Tool windows without WS_EX_APPWINDOW and iconic windows defer without querying kernel.
        assert!(!quns_d3d_trusts_fg(false, false, WS_EX_TOOLWINDOW, panic_kernel));
        assert!(!quns_d3d_trusts_fg(true, false, WS_EX_TOOLWINDOW, panic_kernel));
        assert!(!quns_d3d_trusts_fg(false, true, 0, panic_kernel));
        // Real exclusive games covering a monitor pass without querying kernel.
        assert!(quns_d3d_trusts_fg(true, false, 0, panic_kernel));
        assert!(quns_d3d_trusts_fg(true, false, WS_EX_TOOLWINDOW | WS_EX_APPWINDOW, panic_kernel));
        // Small visible non-tool popup (or tool+appwindow not covering a monitor) falls back to kernel check.
        assert!(!quns_d3d_trusts_fg(false, false, 0, || false));
        assert!(quns_d3d_trusts_fg(false, false, 0, || true));
        assert!(!quns_d3d_trusts_fg(false, false, WS_EX_TOOLWINDOW | WS_EX_APPWINDOW, || false));
        assert!(quns_d3d_trusts_fg(false, false, WS_EX_TOOLWINDOW | WS_EX_APPWINDOW, || true));
    }
}
