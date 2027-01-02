//! topbar: executing window restores and Alt+Tab activations (#4134, #4835, #4912, #5597).

use super::*;
use super::focus::{bring, force_fg, has_maximized, set_maximized, take_maximized, undo_cancelled_restore};
use super::switch;
use super::unpark::{
    CardSwitch, MaximizeStrategy, RestorePlan, card_fallback_cmd, card_switch_plan, clamp_placement,
    is_degenerate_rect, maximize_strategy, parked, parked_was_max, place_parked, placement_action,
    restore_plan, shrunk_fullscreen, unpark_later,
};

/// Activates (and restores, if needed) an Alt+Tab target through a single path so ordinary minimized windows never
/// race `ShowWindowAsync` against a second worker restore (#4835, #5597, #4134).
pub(crate) unsafe fn activate_card(target: HWND) {
    // Supersede any in-flight worker switch so it cannot steal foreground late or re-minimize `target`.
    switch::supersede(target as usize);
    let iconic = IsIconic(target) != 0;
    let non_iconic_parked = !iconic && parked(target);
    let hung = IsHungAppWindow(target) != 0;
    let shrunk_fs = non_iconic_parked && shrunk_fullscreen(target);
    let mut wp: WINDOWPLACEMENT = zeroed();
    wp.length = size_of::<WINDOWPLACEMENT>() as u32;
    let placed = (iconic || non_iconic_parked) && GetWindowPlacement(target, &mut wp) != 0;
    let remembered = (iconic || non_iconic_parked) && has_maximized(target);
    match card_switch_plan(iconic, non_iconic_parked, hung, shrunk_fs, remembered, placed, wp.flags, wp.showCmd) {
        CardSwitch::Foreground => {
            if SetForegroundWindow(target) == 0 {
                bring(target);
            }
        }
        CardSwitch::SwitchNative => {
            if remembered { set_maximized(target, false); }
            SwitchToThisWindow(target, 1);
        }
        CardSwitch::AsyncShow { maximize } => {
            ShowWindowAsync(target, card_fallback_cmd(maximize));
            if SetForegroundWindow(target) == 0 {
                bring(target);
            } else if remembered {
                set_maximized(target, false);
            }
        }
        CardSwitch::BringWorker => {
            let _ = SetForegroundWindow(target);
            bring(target);
        }
    }
}

pub(crate) unsafe fn restore_card(w: HWND) {
    const RESTORE_TO_MAX: u32 = 0x0002;
    let mut wp: WINDOWPLACEMENT = zeroed(); wp.length = size_of::<WINDOWPLACEMENT>() as u32;
    let placed = GetWindowPlacement(w, &mut wp) != 0;
    let remembered = take_maximized(w);
    // A WPF window parked off-screen without WS_MINIMIZE needs placement back on a monitor (#4134); ordinary
    // minimized windows and currently shrunk bare fullscreen games keep the non-blocking ShowWindowAsync path.
    let parked_card = placed && IsIconic(w) == 0 && parked(w) && !shrunk_fullscreen(w);
    let was_max = if parked_card { parked_was_max(remembered, wp.flags, wp.showCmd, placed) } else { remembered || (placed && wp.flags & RESTORE_TO_MAX != 0) };
    if parked_card {
        let normal_off = MonitorFromRect(&wp.rcNormalPosition, MONITOR_DEFAULTTONULL).is_null();
        if !is_degenerate_rect(wp.rcNormalPosition) {
            if normal_off { clamp_placement(&mut wp.rcNormalPosition); }
            wp.showCmd = if was_max { 3 } else { 1 }; // SW_SHOWMAXIMIZED / SW_SHOWNORMAL
            wp.flags |= 4; // WPF_ASYNCWINDOWPLACEMENT: a busy app must not stall the bar
            // SetWindowPlacement can succeed while WPF stays parked (#4134).
            if SetWindowPlacement(w, &wp) == 0 { ShowWindowAsync(w, card_fallback_cmd(was_max)); } else { unpark_later(w, was_max); }
        } else {
            // Do not force a degenerate/tiny normal rect onto screen up front (#4835): ask the app to restore
            // first and only run the parked fallback if it remains off all monitors.
            ShowWindowAsync(w, card_fallback_cmd(was_max));
            unpark_later(w, was_max);
        }
    } else {
        ShowWindowAsync(w, card_fallback_cmd(was_max));
    }
}

/// Whether `w` itself holds foreground, or `w` is unminimized and one of its owned popups/forms holds foreground
/// (for example a VCL `TForm` owned by its `TApplication` proxy, #3424).
unsafe fn is_foreground_or_owned(w: HWND) -> bool {
    let fg = GetForegroundWindow();
    !fg.is_null() && (fg == w || (IsIconic(w) == 0 && (GetWindow(fg, GW_OWNER) == w || GetAncestor(fg, GA_ROOTOWNER) == w)))
}

/// Activates and restores `w` via `SwitchToThisWindow` first, waiting briefly for activation and unminimize to
/// settle before falling back to `fallback_cmd` if `w` remained unfocused and iconic (#5597, #4912).
unsafe fn switch_restore(w: HWND, fallback_cmd: i32, fast: bool, epoch: Option<u64>) -> bool {
    use windows_sys::Win32::UI::Input::KeyboardAndMouse::SetFocus;
    let me = windows_sys::Win32::System::Threading::GetCurrentThreadId();
    if GetWindowThreadProcessId(w, null_mut()) == me {
        if IsIconic(w) != 0 {
            ShowWindow(w, fallback_cmd);
        }
        if GetForegroundWindow() == w {
            SetFocus(w);
        } else if switch::is_active(epoch) {
            force_fg(w);
        }
        return true;
    }
    SwitchToThisWindow(w, 1);
    if !fast {
        for _ in 0..12 {
            if !switch::is_active(epoch) { return false; }
            if IsIconic(w) == 0 && is_foreground_or_owned(w) {
                return true;
            }
            std::thread::sleep(std::time::Duration::from_millis(10));
        }
    }
    if !switch::is_active(epoch) {
        return false;
    }
    if !is_foreground_or_owned(w) {
        if !fast && IsIconic(w) != 0 {
            if IsHungAppWindow(w) != 0 {
                ShowWindowAsync(w, fallback_cmd);
            } else {
                ShowWindow(w, fallback_cmd);
            }
        }
        force_fg(w);
    }
    true
}

pub(super) unsafe fn bring_ex(w: HWND, fast: bool, shrunk_fs: bool, epoch: Option<u64>) {
    // queued on the switch thread, the window may have closed or been minimized/cancelled before its turn came
    if IsWindow(w) == 0 || !switch::is_active(epoch) {
        return;
    }
    let off_screen = parked(w);
    if IsHungAppWindow(w) != 0 {
        if IsIconic(w) != 0 || off_screen {
            let was_max = has_maximized(w);
            let cmd = card_fallback_cmd(was_max);
            switch::run_restore(epoch, || { ShowWindowAsync(w, cmd); }, || undo_cancelled_restore(w, was_max), || {}, || { SetForegroundWindow(w); });
        } else if switch::is_active(epoch) {
            SetForegroundWindow(w);
        }
        return;
    }
    let mut wp: WINDOWPLACEMENT = zeroed(); wp.length = size_of::<WINDOWPLACEMENT>() as u32;
    let placed = GetWindowPlacement(w, &mut wp) != 0;
    let iconic = IsIconic(w) != 0;
    if !switch::is_active(epoch) {
        return;
    }
    // Peek `WAS_MAX` instead of consuming up front so a second concurrent restore while `w` is still iconic/parked still sees it.
    let remembered = (iconic || off_screen) && has_maximized(w);
    let plan = restore_plan(iconic, off_screen, remembered, wp.flags, wp.showCmd, placed, shrunk_fs);
    let repaint = || {
        if remembered && !switch::is_cancelled(epoch) { set_maximized(w, false); }
        nudge_repaint(w);
    };
    match plan {
        RestorePlan::Maximize => {
            switch::run_restore(
                epoch,
                || restore_maximized(w, &mut wp, iconic, off_screen, placed, fast, epoch),
                || undo_cancelled_restore(w, true),
                repaint,
                || if !is_foreground_or_owned(w) { ensure_foreground(w, epoch); },
            );
        }
        RestorePlan::Restore => {
            switch::run_restore(
                epoch,
                || restore_normal(w, &mut wp, iconic, off_screen, placed, shrunk_fs, fast, epoch),
                || undo_cancelled_restore(w, remembered),
                repaint,
                || {},
            );
        }
        RestorePlan::Foreground => {
            if switch::is_active(epoch) {
                // Clear any stale `WAS_MAX` left over when `activate_card`'s `AsyncShow` finished before this fallback ran.
                if has_maximized(w) { set_maximized(w, false); }
                if !is_foreground_or_owned(w) {
                    ensure_foreground(w, epoch);
                }
            }
        }
    }
}

/// Restores a non-maximized iconic/parked window and confirms activation, exiting early if another switch or cancel supersedes `epoch`.
unsafe fn restore_normal(
    w: HWND,
    wp: &mut WINDOWPLACEMENT,
    iconic: bool,
    off_screen: bool,
    placed: bool,
    shrunk_fs: bool,
    fast: bool,
    epoch: Option<u64>,
) {
    let normal_off = placed && MonitorFromRect(&wp.rcNormalPosition, MONITOR_DEFAULTTONULL).is_null();
    let normal_usable = placed && !is_degenerate_rect(wp.rcNormalPosition);
    let (place, clamp) = placement_action(iconic, off_screen, placed, normal_off, normal_usable, shrunk_fs);
    if place {
        if clamp { clamp_placement(&mut wp.rcNormalPosition); }
        wp.showCmd = 1; // SW_SHOWNORMAL: a parked off-monitor window keeps that rect otherwise (#4134)
        if SetWindowPlacement(w, wp) == 0 { SwitchToThisWindow(w, 1); }
        if !switch::is_active(epoch) { return; }
    }
    if !switch_restore(w, SW_RESTORE, fast, epoch) {
        return;
    }
    if !iconic && off_screen && !shrunk_fs && switch::is_active(epoch) && parked(w) {
        ShowWindow(w, SW_RESTORE);
        // A non-iconic parked window ignores SW_RESTORE: place it on the nearest monitor (#4134).
        if parked(w) { place_parked(w, 1); } // SW_SHOWNORMAL
        ShowWindow(w, SW_SHOW);
    }
}

/// Try `force_fg` first, then best-effort `SwitchToThisWindow` if foreground lock kept another window on top.
unsafe fn ensure_foreground(w: HWND, epoch: Option<u64>) {
    force_fg(w);
    if !is_foreground_or_owned(w) && switch::is_active(epoch) && IsWindow(w) != 0 && IsIconic(w) == 0 {
        SwitchToThisWindow(w, 1);
    }
}

unsafe fn restore_maximized(
    w: HWND,
    wp: &mut WINDOWPLACEMENT,
    iconic: bool,
    off_screen: bool,
    placed: bool,
    fast: bool,
    epoch: Option<u64>,
) {
    let normal_off = placed && MonitorFromRect(&wp.rcNormalPosition, MONITOR_DEFAULTTONULL).is_null();
    let normal_usable = placed && !is_degenerate_rect(wp.rcNormalPosition);
    match maximize_strategy(iconic, off_screen, placed, wp.flags, normal_off, normal_usable) {
        MaximizeStrategy::SwitchNative => {
            let _ = switch_restore(w, SW_SHOWMAXIMIZED, fast, epoch);
        }
        MaximizeStrategy::ShowMaximized => {
            ShowWindow(w, SW_SHOWMAXIMIZED);
        }
        MaximizeStrategy::PlaceParked { clamp } => {
            if clamp { clamp_placement(&mut wp.rcNormalPosition); }
            wp.showCmd = 3; // SW_SHOWMAXIMIZED
            if SetWindowPlacement(w, wp) == 0 {
                ShowWindow(w, SW_SHOWMAXIMIZED);
            }
            if switch::is_active(epoch) && parked(w) {
                ShowWindow(w, SW_RESTORE);
                if parked(w) { place_parked(w, 3); }
                ShowWindow(w, SW_SHOWMAXIMIZED); // SetWindowPlacement can succeed while WPF stays parked (#4134)
            }
        }
        MaximizeStrategy::ShowParked => {
            ShowWindow(w, SW_SHOWMAXIMIZED);
            if switch::is_active(epoch) && parked(w) {
                ShowWindow(w, SW_RESTORE);
                if parked(w) { place_parked(w, 3); }
                ShowWindow(w, SW_SHOWMAXIMIZED);
            }
        }
    }
}

/// Chromium/CEF/WebView2 windows restored from minimized can come back unpainted (#1787, #4912):
/// asynchronously invalidate the window and its child surfaces without blocking on a hung app.
unsafe fn nudge_repaint(w: HWND) {
    use windows_sys::Win32::Graphics::Gdi::{RDW_ALLCHILDREN, RDW_INVALIDATE, RedrawWindow};
    if IsWindowVisible(w) != 0 && IsIconic(w) == 0 {
        RedrawWindow(w, std::ptr::null(), std::ptr::null_mut(), RDW_INVALIDATE | RDW_ALLCHILDREN);
    }
}
