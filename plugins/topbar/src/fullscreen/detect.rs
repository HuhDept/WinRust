use super::*;
use super::geom::{all_monitors, bare, covers_own_monitor, desktop_class, is_desktop_class, window_covered_monitors, window_covers_monitor, with_own_monitor};
use super::rules::{back_to_own_window, cloaked_on_other_desktop, is_capture_window, left_for_real, quns_d3d_trusts_fg, should_clear_fs_wnd};
#[cfg(test)]
use super::rules::is_capture_overlay;
use windows_sys::Win32::Graphics::Dwm::DWMWA_CLOAKED;

unsafe fn dwm_cloaked(w: HWND) -> u32 {
    let mut cloaked = 0u32;
    if DwmGetWindowAttribute(w, DWMWA_CLOAKED as u32, &mut cloaked as *mut _ as *mut _, 4) == 0 { cloaked } else { 0 }
}

/// How long `fg` has held the front, when it is an ordinary shown window of another program than `w`.
unsafe fn front_of_another_program(w: HWND, fg: HWND) -> Option<u64> {
    let now = now_ms();
    let (was, since) = FS_FRONT.get();
    let since = if was == fg as isize {
        since
    } else {
        FS_FRONT.set((fg as isize, now));
        now
    };
    let (mut mine, mut theirs) = (0u32, 0u32);
    GetWindowThreadProcessId(w, &mut mine);
    GetWindowThreadProcessId(fg, &mut theirs);
    (!fg.is_null() && IsWindowVisible(fg) != 0 && IsIconic(fg) == 0 && theirs != mine).then(|| now.saturating_sub(since))
}

/// True while WinRust's own snipping overlay is open or an external fullscreen screen-capture overlay holds focus.
pub(crate) unsafe fn capture_overlay_active() -> bool {
    if crate::clip::running() {
        return true;
    }
    let fg = GetForegroundWindow();
    if fg.is_null() || IsWindowVisible(fg) == 0 || IsIconic(fg) != 0 || dwm_cloaked(fg) != 0 {
        return false;
    }
    let mut mi: MONITORINFO = zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    if GetMonitorInfoW(MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST), &mut mi) == 0 {
        return false;
    }
    let style = GetWindowLongW(fg, GWL_STYLE) as u32;
    if !window_covers_monitor(fg, mi.rcMonitor, style, IsZoomed(fg) != 0) {
        return false;
    }
    let exs = GetWindowLongW(fg, GWL_EXSTYLE) as u32;
    let exe = exe_of(fg);
    is_capture_window(&exe, style, exs, || !GetWindow(fg, GW_OWNER).is_null())
}

/// True when the foreground window covers whole the monitor of the bar (game, F11 video, presentation).
/// A maximized window does not: the bar's reserved strip keeps it below the bar.
pub(crate) unsafe fn fullscreen_now(bar: HWND) -> bool {
    fullscreen_monitors(bar).iter().any(|&m| m == crate::barmon::rect())
}

/// Working on another screen leaves a fullscreen game in place, but Alt+Esc can lower it without minimizing it.
pub(crate) fn keeps_fullscreen(is_fg: bool, fg_is_desktop: bool, fg_on_its_monitor: bool, covered: bool) -> bool {
    is_fg || (!covered && (fg_is_desktop || !fg_on_its_monitor))
}

fn counts_as_cover(
    desktop_class: bool, owned_by_held: bool, same_process_as_bar: bool,
    ex: u32, held_topmost: bool, width: i32, height: i32,
) -> bool {
    if desktop_class {
        return width > 0 && height > 0;
    }
    // Overlays can stay above the game even when it hasn't moved in the Z-order.
    !owned_by_held && !same_process_as_bar
        && (ex & WS_EX_TOPMOST == 0 || held_topmost)
        && ex & (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT) == 0
        && width >= 32 && height >= 32
}

unsafe fn covered_on_monitor(w: HWND, bar: HWND, monitor: RECT) -> bool {
    let bar_pid = tray::window_pid(bar);
    let held_topmost = GetWindowLongW(w, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST != 0;
    let mut seen = std::collections::HashSet::from([w]); // the Z-order can change during the walk
    let mut above = w;
    loop {
        above = GetWindow(above, GW_HWNDPREV);
        if above.is_null() || !seen.insert(above) {
            return false;
        }
        if above == bar || second::is_bar(above) || IsWindowVisible(above) == 0 || IsIconic(above) != 0 {
            continue;
        }
        // Use the visible frame so a resize border on the next screen does not count.
        let mut overlap: RECT = zeroed();
        if dwm_cloaked(above) != 0 || IntersectRect(&mut overlap, &snap::frame(above), &monitor) == 0 {
            continue;
        }
        let owned = GetWindow(above, GW_OWNER) == w || GetAncestor(above, GA_ROOTOWNER) == w;
        let ex = GetWindowLongW(above, GWL_EXSTYLE) as u32;
        let same_process_as_bar = bar_pid != 0 && tray::window_pid(above) == bar_pid;
        if counts_as_cover(desktop_class(above), owned, same_process_as_bar, ex, held_topmost,
            overlap.right - overlap.left, overlap.bottom - overlap.top) {
            return true;
        }
    }
}

/// Every monitor a fullscreen window covers: the foreground one's, and those of windows seen fullscreen that still are.
/// A window spanning several monitors (mstsc with "use all my monitors") counts on each monitor its rect covers whole,
/// not only on the one `MonitorFromWindow` names for it (#4317).
pub(crate) unsafe fn fullscreen_monitors(bar: HWND) -> Vec<[i32; 4]> {
    thread_local!(static HELD: RefCell<Vec<isize>> = const { RefCell::new(Vec::new()) });
    let now = fg_covers(bar);
    let fg = crate::switcher::effective_foreground();
    let desktop = fg.is_null() || fg == GetShellWindow() || desktop_class(fg);
    let fg_mon = MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST);
    let mut fmi: MONITORINFO = zeroed();
    fmi.cbSize = size_of::<MONITORINFO>() as u32;
    let fg_rect = (GetMonitorInfoW(fg_mon, &mut fmi) != 0).then_some([fmi.rcMonitor.left, fmi.rcMonitor.top, fmi.rcMonitor.right, fmi.rcMonitor.bottom]);
    let mons = all_monitors(fg_mon);
    let mut found: Vec<[i32; 4]> = now.iter().map(|m| [m.left, m.top, m.right, m.bottom]).collect();
    HELD.with_borrow_mut(|held| {
        if !now.is_empty() && !fg.is_null() && !held.contains(&(fg as isize)) {
            held.push(fg as isize);
        }
        held.retain(|&h| {
            let w = h as HWND;
            if IsWindow(w) == 0 || IsWindowVisible(w) == 0 || IsIconic(w) != 0 || dwm_cloaked(w) != 0 {
                return false;
            }
            let mut reported: Vec<[i32; 4]> = Vec::new();
            for cm in window_covered_monitors(w, &mons) {
                let on_fg = fg_rect == Some([cm.left, cm.top, cm.right, cm.bottom]);
                if keeps_fullscreen(w == fg, desktop, on_fg,
                    w != fg && (desktop || !on_fg) && covered_on_monitor(w, bar, cm)) {
                    reported.push([cm.left, cm.top, cm.right, cm.bottom]);
                }
            }
            found.extend(reported.iter().copied());
            !reported.is_empty()
        });
    });
    found
}

/// Every monitor the foreground window covers whole (a spanning window covers several, #4317).
pub(super) unsafe fn fg_covers(bar: HWND) -> Vec<RECT> {
    let fg = crate::switcher::effective_foreground();
    if fg.is_null() || fg == bar || IsWindowVisible(fg) == 0 || dwm_cloaked(fg) != 0 {
        return Vec::new();
    }
    let fg_mon = MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST);
    let mut mi: MONITORINFO = zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    if GetMonitorInfoW(fg_mon, &mut mi) == 0 { return Vec::new(); }
    let m = mi.rcMonitor;
    let mons = all_monitors(fg_mon);
    // A fullscreen game brought back with Alt+Tab gets the foreground while still minimized and only then switches the screen
    // over: if the bar stayed on top then, the game lost fullscreen again. The window that was fullscreen counts as such
    // while it comes back, and so does any Direct3D game Windows itself reports as fullscreen — unless the foreground
    // window is an ordinary framed app window (the shared QUNS decision in exclusive.rs, #4136): Electron/WebView2 apps
    // such as ChatGPT report D3D fullscreen / busy while merely maximized or starting, and trusting it hid the bar until
    // the app closed. A frameless popup (exclusive game, #723) and a bare window (browser fullscreen video) still count;
    // a framed window falls through to the geometry check below, which already exempts the maximized ones.
    let style = GetWindowLongW(fg, GWL_STYLE) as u32;
    let exs = GetWindowLongW(fg, GWL_EXSTYLE) as u32;
    let zoomed = IsZoomed(fg) != 0;
    let iconic = IsIconic(fg) != 0;
    let mut quns = 0;
    if windows_sys::Win32::UI::Shell::SHQueryUserNotificationState(&mut quns) >= 0 && quns == 3 && super::exclusive::quns_counts(quns, style, true) {
        let covered = window_covered_monitors(fg, &mons);
        if quns_d3d_trusts_fg(!covered.is_empty(), iconic, exs, || super::exclusive::sample_exclusive_on_fg(fg)) {
            let all = with_own_monitor(covered, m);
            FS_WND.set(fg as isize);
            FS_MON.with_borrow_mut(|v| *v = all.iter().map(|r| [r.left, r.top, r.right, r.bottom]).collect());
            if !all.is_empty() { super::shrunk::note_fullscreen(fg); }
            return all; // QUNS_RUNNING_D3D_FULL_SCREEN
        }
    }
    if iconic {
        // Not `m`: a minimized window is parked far off screen, so the monitor nearest to it is whichever lies that way.
        // And not a window that has left full screen since: minimizing an ordinary app hid the bar for a second.
        return if fg as isize == FS_WND.get() { FS_MON.with_borrow(|v| v.iter().map(|&a| second::rect(a)).collect()) } else { Vec::new() };
    }
    let mut cls = [0u16; 64];
    let n = GetClassNameW(fg, cls.as_mut_ptr(), 64).max(0) as usize;
    let cls_s = String::from_utf16_lossy(&cls[..n]);
    if is_desktop_class(&cls_s) || matches!(cls_s.as_str(), "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "RustExplorer" | "WinRustClip" | "WinRustBarSettings") {
        return Vec::new(); // the desktop itself is full size (rs-shell's desktop is a rust-explorer window; a file manager is never "fullscreen")
    }
    // a maximized window that fills the screen under the macOS dock is an app, not a game: the dock decides for itself.
    // Not one that dropped its whole frame, though: that is a browser's video or a player gone full screen
    let covered = window_covered_monitors(fg, &mons);
    let covered = if covered.is_empty()
        && crate::switcher::is_open()
        && fg as isize == FS_WND.get()
        && bare(style)
        && super::shrunk::was_fullscreen(fg)
    {
        FS_MON.with_borrow(|v| v.iter().map(|&a| second::rect(a)).collect())
    } else {
        covered
    };
    let fs = !covered.is_empty() && !(zoomed && mac_dock() && mac::floats() && !bare(style));
    // Screen-capture tools keep their own full-screen overlay (topmost, borderless, usually a tool window) up while
    // the selection is made: the bar sliding away under it flickered (#224) and, for overlays held for the whole
    // capture, the bar sat the capture out and only came back ~1.5 s after it. Keep the bar in place for them.
    // Known exes first (portable builds rename the exe, so Sniplite is matched by its file-name prefix), then any
    // borderless topmost tool/layered/DirectComposition window, then QQ (#2566) and WeChat 4.x/3.x topmost overlays:
    // a fullscreen game or video is none of these while covering the screen.
    let exe = if fs { exe_of(fg) } else { String::new() };
    if is_capture_window(&exe, style, exs, || !GetWindow(fg, GW_OWNER).is_null()) {
        return Vec::new();
    }
    if fs {
        FS_WND.set(fg as isize);
        FS_MON.with_borrow_mut(|v| *v = covered.iter().map(|r| [r.left, r.top, r.right, r.bottom]).collect());
        super::shrunk::note_fullscreen(fg);
    } else if fg as isize == FS_WND.get() && style & WS_CAPTION == WS_CAPTION {
        FS_MON.with_borrow_mut(|v| v.clear());
    }
    if fs { covered } else { Vec::new() }
}

/// A game switching into fullscreen leaves the screen without any foreground window for a moment, again and again until it
/// settles: the bar must not come back in that moment (it would land on top and knock the game out of fullscreen, which then
/// tries again, in a loop). So the bar returns only once fullscreen has been gone for 1.5 s without a break.
pub(super) unsafe fn fs_settled(now_fs: bool) -> bool {
    if now_fs {
        FS_OFF.set(0);
        return true;
    }
    if !FULLSCREEN.load(Relaxed) {
        return false;
    }
    if now_ms().saturating_sub(FS_LEFT.get()) < 1500 {
        FS_OFF.set(0);
        return false;
    }
    // Destroyed, back with a frame (video/game left fullscreen), or cloaked onto another desktop (#269, #3990, #5193):
    // clear stale tracking immediately so nothing keeps the bar hidden.
    let w = FS_WND.get() as HWND;
    let fg = crate::switcher::effective_foreground();
    if !w.is_null() {
        let valid = IsWindow(w) != 0;
        let same_fg_with_frame = valid && fg == w && IsIconic(w) == 0 && !bare(GetWindowLongW(w, GWL_STYLE) as u32);
        let cloaked = valid && cloaked_on_other_desktop(dwm_cloaked(w));
        if should_clear_fs_wnd(valid, same_fg_with_frame, cloaked) {
            FS_WND.set(0);
            FS_MON.with_borrow_mut(|v| v.clear());
            FS_OFF.set(0);
            return false;
        }
    }
    // minimized or hidden, and another program's window has held the front for a moment: the user left it, no waiting (a
    // game that only switches modes keeps its window shown)
    let w_hidden = !w.is_null() && IsWindowVisible(w) == 0;
    let front = front_of_another_program(w, fg);
    if !w.is_null() && left_for_real(IsIconic(w) != 0 || w_hidden, front.is_some(), front.unwrap_or(0)) {
        FS_WND.set(0);
        FS_MON.with_borrow_mut(|v| v.clear());
        FS_OFF.set(0);
        return false;
    }
    // Telegram's viewer hides and its chat window takes the front back inside the same process (#2003): no waiting
    if w_hidden && !fg.is_null() && fg != w {
        let (mut mine, mut theirs) = (0u32, 0u32);
        GetWindowThreadProcessId(w, &mut mine);
        GetWindowThreadProcessId(fg, &mut theirs);
        if mine != 0 && mine == theirs {
            let fg_ex = GetWindowLongW(fg, GWL_EXSTYLE) as u32;
            let tool = fg_ex & WS_EX_TOOLWINDOW != 0 && fg_ex & WS_EX_APPWINDOW == 0;
            if !tool && back_to_own_window(w_hidden, true, IsWindowVisible(fg) != 0, IsIconic(fg) != 0, covers_own_monitor(fg)) {
                FS_OFF.set(0);
                return false;
            }
        }
    }
    let now = now_ms();
    if FS_OFF.get() == 0 {
        FS_OFF.set(now);
    }
    if now.saturating_sub(FS_OFF.get()) < 1500 {
        return true;
    }
    FS_OFF.set(0);
    false
}

#[cfg(test)]
mod cover_tests {
    use super::*;

    #[test]
    fn topmost_overlay_only_counts_over_a_topmost_game() {
        assert!(!counts_as_cover(false, false, false, WS_EX_TOPMOST, false, 800, 600));
        assert!(counts_as_cover(false, false, false, WS_EX_TOPMOST, true, 800, 600));
    }

    #[test]
    fn game_popups_and_bar_windows_do_not_count() {
        assert!(!counts_as_cover(false, true, false, 0, false, 800, 600));
        assert!(!counts_as_cover(false, false, true, 0, false, 800, 600));
    }

    #[test]
    fn passive_windows_do_not_count() {
        for ex in [WS_EX_TOOLWINDOW, WS_EX_NOACTIVATE, WS_EX_TRANSPARENT] {
            assert!(!counts_as_cover(false, false, false, ex, false, 800, 600), "style {ex:#x}");
        }
    }

    #[test]
    fn ordinary_windows_need_at_least_32_pixels_on_both_axes() {
        assert!(!counts_as_cover(false, false, false, 0, false, 1, 1));
        assert!(!counts_as_cover(false, false, false, 0, false, 31, 600));
        assert!(!counts_as_cover(false, false, false, 0, false, 800, 31));
        assert!(counts_as_cover(false, false, false, 0, false, 32, 32));
    }

    #[test]
    fn progman_and_workerw_count_for_any_positive_overlap() {
        assert!(counts_as_cover(true, true, true, WS_EX_TOOLWINDOW | WS_EX_TOPMOST, false, 1, 1));
        assert!(!counts_as_cover(true, false, false, 0, false, 0, 600));
        assert!(!counts_as_cover(true, false, false, 0, false, 800, 0));
    }

    #[test]
    fn capture_overlay_matches_tool_layered_and_directcomp_topmost_windows() {
        assert!(is_capture_overlay(WS_EX_TOPMOST | WS_EX_TOOLWINDOW));
        assert!(is_capture_overlay(WS_EX_TOPMOST | WS_EX_LAYERED));
        assert!(is_capture_overlay(WS_EX_TOPMOST | WS_EX_NOREDIRECTIONBITMAP));
        assert!(is_capture_overlay(WS_EX_TOPMOST | WS_EX_TRANSPARENT));
        assert!(is_capture_overlay(WS_EX_TOPMOST | WS_EX_NOACTIVATE));
        assert!(is_capture_overlay(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE));
        // Normal Chromium/Electron/UWP windows are not topmost while fullscreen.
        assert!(!is_capture_overlay(WS_EX_NOREDIRECTIONBITMAP));
        assert!(!is_capture_overlay(WS_EX_NOREDIRECTIONBITMAP | WS_EX_WINDOWEDGE));
        // Explicit app windows and plain topmost games still count as fullscreen.
        assert!(!is_capture_overlay(WS_EX_TOPMOST | WS_EX_APPWINDOW | WS_EX_NOREDIRECTIONBITMAP));
        assert!(!is_capture_overlay(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_APPWINDOW));
        assert!(!is_capture_overlay(WS_EX_TOPMOST));
        assert!(!is_capture_overlay(WS_EX_TOOLWINDOW));
    }
}
