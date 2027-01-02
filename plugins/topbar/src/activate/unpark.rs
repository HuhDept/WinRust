//! topbar: detecting windows parked off all monitors and choosing how to bring them back (#4134, #4835).

use super::*;

/// Minimum usable normal-restore dimensions: smaller rectangles are empty, shrunk fullscreen placeholders (1x1,
/// #3496), or Windows' minimized-titlebar strip (~160x28 at 100% DPI / ~237x39 at 150% DPI / ~390x62 at 250% DPI)
/// and must not be forced onto a monitor via `SetWindowPlacement` (#4835).
pub(super) const MIN_NORMAL_W: i32 = 120;
pub(super) const MIN_NORMAL_H: i32 = 64;

/// A window parked off every monitor: Windows minimizes this way, and WPF apps (Visual Studio) do it without
/// WS_MINIMIZE while leaving WS_MAXIMIZE and WPF_RESTORETOMAXIMIZED set.
pub(crate) unsafe fn parked(w: HWND) -> bool {
    let mut r: RECT = zeroed();
    GetWindowRect(w, &mut r) != 0 && r.right > r.left && r.bottom > r.top && MonitorFromRect(&r, MONITOR_DEFAULTTONULL).is_null()
}

/// Whether a window is minimized, either by Windows' flag or by being parked off all monitors.
pub(crate) unsafe fn needs_restore(w: HWND) -> bool { IsIconic(w) != 0 || parked(w) }

/// Whether `r` is empty or collapsed into a tiny/minimized-strip rect that must not be forced onto screen (#4835).
pub(super) fn is_degenerate_rect(r: RECT) -> bool {
    (r.right - r.left) < MIN_NORMAL_W || (r.bottom - r.top) < MIN_NORMAL_H
}

/// Whether a window is currently a shrunk, bare fullscreen game (#3496, e.g. a captionless `WS_POPUP` game shrunk
/// to 1x1 at `(-32000, -32000)` without `WS_MINIMIZE`). Framed apps like Visual Studio or Chrome keep `WS_CAPTION`
/// or `WS_THICKFRAME` and normal sizes even after exiting fullscreen once (`was_fullscreen` stays sticky per HWND).
pub(super) fn is_shrunk_fullscreen(was_fullscreen: bool, bare_style: bool, rect: RECT) -> bool {
    was_fullscreen && bare_style && is_degenerate_rect(rect)
}

/// Captures on the bar UI thread whether `w` is currently a shrunk, bare fullscreen game (#3496).
pub(super) unsafe fn shrunk_fullscreen(w: HWND) -> bool {
    if !crate::fullscreen::was_fullscreen(w) {
        return false;
    }
    let style = GetWindowLongW(w, GWL_STYLE) as u32;
    let mut r: RECT = zeroed();
    GetWindowRect(w, &mut r) != 0 && is_shrunk_fullscreen(true, crate::fullscreen::bare(style), r)
}

/// Keeps a parked or disconnected-monitor window's normal rectangle inside the nearest monitor's work area.
pub(super) unsafe fn clamp_placement(r: &mut RECT) {
    if r.right > r.left && r.bottom > r.top {
        let mut mi: MONITORINFO = zeroed();
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(MonitorFromRect(r, MONITOR_DEFAULTTONEAREST), &mut mi) != 0 {
            clamp_rect(r, workspace(mi.rcWork, mi.rcMonitor));
        }
    }
}

/// Normal-restore rectangle for a maximized parked window whose `rcNormalPosition` is off all monitors: preserves a
/// valid rect clamped into `work`, or substitutes a centered 80% workspace rect when `r` is a degenerate strip (#4835).
pub(super) fn sane_maximized_normal(mut r: RECT, work: RECT) -> RECT {
    if !is_degenerate_rect(r) {
        clamp_rect(&mut r, work);
        return r;
    }
    let ww = (work.right - work.left).max(1);
    let wh = (work.bottom - work.top).max(1);
    let nw = (ww * 4 / 5).max(MIN_NORMAL_W.min(ww));
    let nh = (wh * 4 / 5).max(MIN_NORMAL_H.min(wh));
    let x = work.left + (ww - nw) / 2;
    let y = work.top + (wh - nh) / 2;
    RECT { left: x, top: y, right: x + nw, bottom: y + nh }
}

/// What pre-emptive placement a non-maximized restore entails (#4134, #4835): `(call SetWindowPlacement, clamp)`.
/// Ordinary minimized (`iconic`) windows, currently shrunk bare fullscreen games (#3496), and windows whose
/// `rcNormalPosition` is degenerate/tiny skip pre-emptive `SetWindowPlacement` so Windows restores naturally.
pub(super) fn placement_action(
    iconic: bool,
    off_screen: bool,
    placed: bool,
    normal_off_screen: bool,
    normal_usable: bool,
    shrunk_fullscreen: bool,
) -> (bool, bool) {
    let unpark = placed && !iconic && off_screen && normal_usable && !shrunk_fullscreen;
    (unpark, unpark && normal_off_screen)
}

/// Whether a parked window was maximized before it was minimized (#4134): WPF keeps showCmd=3 even when
/// the placement flags were lost.
pub(super) fn parked_was_max(remembered: bool, flags: u32, show_cmd: u32, placed: bool) -> bool {
    const RESTORE_TO_MAX: u32 = 0x0002; // WPF_RESTORETOMAXIMIZED
    remembered || (placed && (flags & RESTORE_TO_MAX != 0 || show_cmd == 3))
}

/// ShowWindowAsync command when SetWindowPlacement failed or is not needed.
pub(super) fn card_fallback_cmd(was_max: bool) -> i32 { if was_max { SW_SHOWMAXIMIZED } else { SW_RESTORE } }

/// Whether a minimize happened since `epoch` was captured, cancelling a pending unpark fallback.
pub(super) fn minimize_since(epoch: u64) -> bool { super::focus::minimize_epoch() != epoch }

/// Re-applies the window's normal placement after a non-iconic parked window ignored SW_RESTORE, clamped onto the
/// nearest monitor (#4134). For maximized restores, replaces a degenerate off-monitor strip with a sane rect (#4835).
pub(super) unsafe fn place_parked(w: HWND, show_cmd: u32) {
    let mut wp: WINDOWPLACEMENT = zeroed();
    wp.length = size_of::<WINDOWPLACEMENT>() as u32;
    if GetWindowPlacement(w, &mut wp) != 0 {
        if MonitorFromRect(&wp.rcNormalPosition, MONITOR_DEFAULTTONULL).is_null() {
            if show_cmd == 3 && is_degenerate_rect(wp.rcNormalPosition) {
                let mut mi: MONITORINFO = zeroed();
                mi.cbSize = size_of::<MONITORINFO>() as u32;
                if GetMonitorInfoW(MonitorFromRect(&wp.rcNormalPosition, MONITOR_DEFAULTTONEAREST), &mut mi) != 0 {
                    wp.rcNormalPosition = sane_maximized_normal(wp.rcNormalPosition, workspace(mi.rcWork, mi.rcMonitor));
                }
            } else {
                clamp_placement(&mut wp.rcNormalPosition);
            }
        }
        wp.showCmd = show_cmd;
        SetWindowPlacement(w, &wp);
    }
}

/// SetWindowPlacement can succeed while a WPF window stays parked (#4134). Check once the async placement has
/// settled and, if the window is still off all monitors, run ShowWindow(SW_RESTORE) followed by its show command.
/// Aborts on a new minimize, but not on switch invalidation from "Restore all" restoring the rest of the batch.
pub(super) unsafe fn unpark_later(w: HWND, max: bool) {
    let raw = w as usize;
    let epoch = super::focus::minimize_epoch();
    let _ = crate::shared::spawn(move || unsafe {
        let w = raw as HWND;
        for _ in 0..12 {
            std::thread::sleep(std::time::Duration::from_millis(10));
            if IsWindow(w) == 0 || IsIconic(w) != 0 || !parked(w) || minimize_since(epoch) { return; }
        }
        if minimize_since(epoch) || IsWindow(w) == 0 || IsIconic(w) != 0 || !parked(w) { return; }
        if IsHungAppWindow(w) != 0 {
            ShowWindowAsync(w, card_fallback_cmd(max));
            return;
        }
        ShowWindow(w, SW_RESTORE);
        if parked(w) {
            // A non-iconic parked window ignores SW_RESTORE: place it on the nearest monitor (#4134).
            place_parked(w, if max { 3 } else { 1 }); // SW_SHOWMAXIMIZED / SW_SHOWNORMAL
        }
        ShowWindow(w, if max { SW_SHOWMAXIMIZED } else { SW_SHOW });
    });
}

/// What a click has to do to bring a window back, from the state Windows reports.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum RestorePlan { Foreground, Restore, Maximize }

pub(super) fn restore_plan(
    iconic: bool,
    off_screen: bool,
    remembered_max: bool,
    flags: u32,
    show_cmd: u32,
    placed: bool,
    shrunk_fullscreen: bool,
) -> RestorePlan {
    const RESTORE_TO_MAX: u32 = 0x0002; // WPF_RESTORETOMAXIMIZED
    let non_iconic_parked = !iconic && off_screen;
    if non_iconic_parked && shrunk_fullscreen {
        return RestorePlan::Restore;
    }
    let wants_max = remembered_max || (placed && (flags & RESTORE_TO_MAX != 0 || (non_iconic_parked && show_cmd == 3)));
    if wants_max && (iconic || (non_iconic_parked && placed)) {
        RestorePlan::Maximize
    } else if iconic || off_screen {
        RestorePlan::Restore
    } else {
        RestorePlan::Foreground
    }
}

/// How `restore_maximized` restores a maximized window without mutating `rcNormalPosition` on ordinary iconic apps.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum MaximizeStrategy {
    /// Ordinary minimized window with `WPF_RESTORETOMAXIMIZED`: restore + activate natively via `SwitchToThisWindow`.
    SwitchNative,
    /// Ordinary minimized window whose maximized state only `topbar` remembered (`#268`): `ShowWindow(SW_SHOWMAXIMIZED)`.
    ShowMaximized,
    /// Non-iconic parked WPF window (`#4134`) with a usable normal rect: `SetWindowPlacement(..., SW_SHOWMAXIMIZED)`.
    PlaceParked { clamp: bool },
    /// Non-iconic parked WPF window (`#4134`) whose normal rect is missing or degenerate: `ShowWindow(SW_SHOWMAXIMIZED)`
    /// first, then parked fallback if still off all monitors.
    ShowParked,
}

pub(super) fn maximize_strategy(
    iconic: bool,
    off_screen: bool,
    placed: bool,
    flags: u32,
    normal_off_screen: bool,
    normal_usable: bool,
) -> MaximizeStrategy {
    const RESTORE_TO_MAX: u32 = 0x0002; // WPF_RESTORETOMAXIMIZED
    if iconic {
        if placed && flags & RESTORE_TO_MAX != 0 {
            MaximizeStrategy::SwitchNative
        } else {
            MaximizeStrategy::ShowMaximized
        }
    } else if off_screen && placed && normal_usable {
        MaximizeStrategy::PlaceParked { clamp: normal_off_screen }
    } else {
        MaximizeStrategy::ShowParked
    }
}

/// Single-path Alt+Tab activation plan for `switch_to_card` (#4835, #5597, #4134).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum CardSwitch {
    /// Visible on-monitor window: `SetForegroundWindow`, falling back to `bring` only when refused.
    Foreground,
    /// Ordinary minimized window (with normal state or `WPF_RESTORETOMAXIMIZED`) or shrunk fullscreen game:
    /// restore and activate natively in one step via `SwitchToThisWindow`.
    SwitchNative,
    /// Hung window, or minimized window whose maximized state only `topbar` remembered: non-blocking `ShowWindowAsync`.
    AsyncShow { maximize: bool },
    /// Non-iconic window parked off all monitors (WPF / Visual Studio, #4134): unpark once on the switch worker.
    BringWorker,
}

pub(super) fn card_switch_plan(
    iconic: bool,
    non_iconic_parked: bool,
    hung: bool,
    shrunk_fullscreen: bool,
    remembered_max: bool,
    placed: bool,
    flags: u32,
    show_cmd: u32,
) -> CardSwitch {
    const RESTORE_TO_MAX: u32 = 0x0002; // WPF_RESTORETOMAXIMIZED
    if !iconic && !non_iconic_parked {
        return CardSwitch::Foreground;
    }
    if hung {
        let max = if non_iconic_parked {
            parked_was_max(remembered_max, flags, show_cmd, placed)
        } else {
            remembered_max || (placed && flags & RESTORE_TO_MAX != 0)
        };
        return CardSwitch::AsyncShow { maximize: max };
    }
    if iconic {
        if remembered_max && (!placed || flags & RESTORE_TO_MAX == 0) {
            CardSwitch::AsyncShow { maximize: true }
        } else {
            CardSwitch::SwitchNative
        }
    } else if shrunk_fullscreen {
        CardSwitch::SwitchNative
    } else {
        CardSwitch::BringWorker
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rect(l: i32, t: i32, w: i32, h: i32) -> RECT {
        RECT { left: l, top: t, right: l + w, bottom: t + h }
    }

    #[test]
    fn shrunk_fullscreen_matches_only_bare_degenerate_previously_fullscreen_windows() {
        // League of Legends shrunk to 1x1 at (-32000, -32000) without WS_CAPTION/WS_THICKFRAME (#3496)
        assert!(is_shrunk_fullscreen(true, true, rect(-32000, -32000, 1, 1)));
        // Visual Studio / Chrome that entered fullscreen once and later exited or parked still keep frame styles
        assert!(!is_shrunk_fullscreen(true, false, rect(-32000, -32000, 237, 39)));
        assert!(!is_shrunk_fullscreen(true, false, rect(0, 0, 1280, 720)));
        // A bare fullscreen window currently covering its monitor is not shrunk
        assert!(!is_shrunk_fullscreen(true, true, rect(0, 0, 1920, 1080)));
        // A bare 1x1 helper window that was never fullscreen is not a shrunk fullscreen game
        assert!(!is_shrunk_fullscreen(false, true, rect(-32000, -32000, 1, 1)));
    }

    #[test]
    fn degenerate_rect_catches_empty_shrunk_and_minimized_strips() {
        assert!(is_degenerate_rect(rect(0, 0, 0, 0)));
        assert!(is_degenerate_rect(rect(100, 100, -10, 200)));
        assert!(is_degenerate_rect(rect(-32000, -32000, 1, 1))); // shrunk fullscreen game (#3496)
        assert!(is_degenerate_rect(rect(-32000, -32000, 160, 28))); // 100% DPI minimized strip (#4835)
        assert!(is_degenerate_rect(rect(-32000, -32000, 237, 39))); // 150% DPI minimized strip (#4835)
        assert!(is_degenerate_rect(rect(-32000, -32000, 390, 62))); // 250% DPI minimized strip (#4835)
        assert!(is_degenerate_rect(rect(0, 0, 119, 400)));
        assert!(!is_degenerate_rect(rect(0, 0, 120, 64)));
        assert!(!is_degenerate_rect(rect(0, 0, 300, 200)));
        assert!(!is_degenerate_rect(rect(100, 100, 1280, 720)));
    }

    #[test]
    fn sane_maximized_normal_replaces_tiny_strip_and_clamps_valid_rect() {
        let work = RECT { left: 0, top: 0, right: 1920, bottom: 1040 };
        let strip = rect(-32000, -32000, 237, 39);
        let replaced = sane_maximized_normal(strip, work);
        assert!(!is_degenerate_rect(replaced));
        assert!(replaced.left >= work.left && replaced.right <= work.right);
        assert!(replaced.top >= work.top && replaced.bottom <= work.bottom);
        assert_eq!((replaced.right - replaced.left, replaced.bottom - replaced.top), (1536, 832));

        let valid_off = rect(-32000, -32000, 1000, 700);
        let clamped = sane_maximized_normal(valid_off, work);
        assert_eq!((clamped.left, clamped.top, clamped.right, clamped.bottom), (0, 0, 1000, 700));
    }

    #[test]
    fn maximize_strategy_keeps_iconic_windows_off_set_window_placement() {
        // Ordinary minimized window with WPF_RESTORETOMAXIMIZED: SwitchToThisWindow (#4835, #4912)
        assert_eq!(maximize_strategy(true, true, true, 0x0002, true, false), MaximizeStrategy::SwitchNative);
        assert_eq!(maximize_strategy(true, true, true, 0x0002, false, true), MaximizeStrategy::SwitchNative);
        // Ordinary minimized window remembered only in WAS_MAX (#268): ShowWindow(SW_SHOWMAXIMIZED)
        assert_eq!(maximize_strategy(true, true, true, 0, true, false), MaximizeStrategy::ShowMaximized);
        assert_eq!(maximize_strategy(true, true, false, 0, false, false), MaximizeStrategy::ShowMaximized);
        // Non-iconic parked WPF window (#4134)
        assert_eq!(maximize_strategy(false, true, true, 0x0002, false, true), MaximizeStrategy::PlaceParked { clamp: false });
        assert_eq!(maximize_strategy(false, true, true, 0x0002, true, true), MaximizeStrategy::PlaceParked { clamp: true });
        // Non-iconic parked window with degenerate normal rect: do not clamp tiny strip up front
        assert_eq!(maximize_strategy(false, true, true, 0x0002, true, false), MaximizeStrategy::ShowParked);
        assert_eq!(maximize_strategy(false, true, false, 0, true, false), MaximizeStrategy::ShowParked);
    }

    #[test]
    fn card_switch_plan_never_double_restores_minimized_or_fullscreen_windows() {
        // Visible on-monitor window: SetForegroundWindow only
        assert_eq!(card_switch_plan(false, false, false, false, false, true, 0, 1), CardSwitch::Foreground);
        // Ordinary minimized window (WeChat, pywebview, DayZ, Explorer): single SwitchToThisWindow (#4835, #4912, #5597)
        assert_eq!(card_switch_plan(true, false, false, false, false, true, 0, 2), CardSwitch::SwitchNative);
        // Minimized maximized window with WPF_RESTORETOMAXIMIZED: single SwitchToThisWindow
        assert_eq!(card_switch_plan(true, false, false, false, false, true, 0x0002, 2), CardSwitch::SwitchNative);
        assert_eq!(card_switch_plan(true, false, false, false, true, true, 0x0002, 2), CardSwitch::SwitchNative);
        // Minimized maximized window remembered only in WAS_MAX (#268): async SW_SHOWMAXIMIZED
        assert_eq!(card_switch_plan(true, false, false, false, true, true, 0, 2), CardSwitch::AsyncShow { maximize: true });
        assert_eq!(card_switch_plan(true, false, false, false, true, false, 0, 2), CardSwitch::AsyncShow { maximize: true });
        // Shrunk bare fullscreen game parked off-screen (#3496): single SwitchToThisWindow, never SetWindowPlacement
        assert_eq!(card_switch_plan(false, true, false, true, false, true, 0, 1), CardSwitch::SwitchNative);
        // Non-iconic WPF window parked off-screen (#4134), including one that previously entered fullscreen: single BringWorker
        assert_eq!(card_switch_plan(false, true, false, false, false, true, 0x0002, 3), CardSwitch::BringWorker);
        // Hung windows stay strictly non-blocking on the bar thread; hung maximized WPF honors showCmd=3
        assert_eq!(card_switch_plan(true, false, true, false, false, true, 0, 2), CardSwitch::AsyncShow { maximize: false });
        assert_eq!(card_switch_plan(true, false, true, false, false, true, 0, 3), CardSwitch::AsyncShow { maximize: false });
        assert_eq!(card_switch_plan(true, false, true, false, false, true, 0x0002, 2), CardSwitch::AsyncShow { maximize: true });
        assert_eq!(card_switch_plan(false, true, true, false, true, true, 0, 1), CardSwitch::AsyncShow { maximize: true });
        assert_eq!(card_switch_plan(false, true, true, false, false, true, 0, 3), CardSwitch::AsyncShow { maximize: true });
    }
}
