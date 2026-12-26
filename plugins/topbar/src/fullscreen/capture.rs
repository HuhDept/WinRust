//! Screen-capture overlay detection shared by fullscreen detection and work-area drift correction.

use super::*;

/// Screen-capture tools that keep their own full-screen overlay up while the selection is made (portable builds
/// rename the exe, so Sniplite is matched by its file-name prefix in `is_capture_exe`).
const CAPTURE_EXES: [&str; 11] = [
    "snippingtool.exe", "screenclippinghost.exe", "snipaste.exe", "pixpin.exe", "fscapture.exe",
    "greenshot.exe", "sharex.exe", "screentogif.exe", "flameshot.exe", "winshuncapture.exe",
    "picpick.exe",
];

pub(super) fn is_capture_exe(file: &str) -> bool {
    file.starts_with("sniplite") || CAPTURE_EXES.contains(&file)
}

/// The lower-case file name of the executable that owns `w`, cached per window: this runs on the UI thread's timer,
/// and resolving the process path every tick is wasteful when the foreground window has not changed.
pub(super) unsafe fn exe_file(w: HWND) -> String {
    thread_local!(static LAST: RefCell<(isize, String)> = const { RefCell::new((0, String::new())) });
    LAST.with(|last| {
        let mut last = last.borrow_mut();
        if last.0 != w as isize || last.0 == 0 {
            let exe = exe_of(w).to_lowercase();
            *last = (w as isize, exe.rsplit('\\').next().unwrap_or("").to_string());
        }
        last.1.clone()
    })
}

/// A borderless overlay without `WS_EX_APPWINDOW` is a screen-capture overlay rather than a fullscreen
/// game or video: either a topmost tool/layered/DirectComposition (`WS_EX_NOREDIRECTIONBITMAP`) window
/// (including Chromium/Electron overlays like QQ's), or a non-activatable tool backdrop (`WS_EX_TOOLWINDOW
/// | WS_EX_NOACTIVATE`, which some capture tools show before promoting it to topmost).
pub(super) fn is_capture_overlay(ex: u32) -> bool {
    if ex & WS_EX_APPWINDOW != 0 {
        return false;
    }
    (ex & WS_EX_TOPMOST != 0 && ex & (WS_EX_TOOLWINDOW | WS_EX_LAYERED | WS_EX_NOREDIRECTIONBITMAP) != 0)
        || (ex & WS_EX_TOOLWINDOW != 0 && ex & WS_EX_NOACTIVATE != 0)
}

/// True while a full-screen capture overlay owns the foreground (Windows Snipping Tool / ScreenClippingHost, Snipaste,
/// PixPin, QQ's screenshot overlay and the other tools listed in `CAPTURE_EXES`). `fg_covers` lets the bar stay
/// visible under them; the work area they reset in the meantime is not drift to fight, or the correction budget would
/// be spent before they close.
pub(crate) unsafe fn capture_overlay_fullscreen() -> bool {
    let fg = GetForegroundWindow();
    if fg.is_null() || IsWindowVisible(fg) == 0 {
        return false;
    }
    let mut r: RECT = zeroed();
    let mut mi: MONITORINFO = zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    if GetWindowRect(fg, &mut r) == 0 || GetMonitorInfoW(MonitorFromWindow(fg, MONITOR_DEFAULTTONEAREST), &mut mi) == 0 {
        return false;
    }
    let m = mi.rcMonitor;
    if r.left > m.left || r.top > m.top || r.right < m.right || r.bottom < m.bottom {
        return false;
    }
    let exs = GetWindowLongW(fg, GWL_EXSTYLE) as u32;
    is_capture_overlay(exs) || is_capture_exe(&exe_file(fg))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capture_overlay_matches_tool_layered_and_directcomp_topmost_windows() {
        assert!(is_capture_overlay(WS_EX_TOPMOST | WS_EX_TOOLWINDOW));
        assert!(is_capture_overlay(WS_EX_TOPMOST | WS_EX_LAYERED));
        assert!(is_capture_overlay(WS_EX_TOPMOST | WS_EX_NOREDIRECTIONBITMAP));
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
