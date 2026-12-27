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

/// Windows that are the desktop, a bar or another shell surface, never a fullscreen capture overlay even when
/// they cover the monitor. Shared by `fg_covers` and `capture_overlay_fullscreen`.
pub(super) unsafe fn shell_foreground(fg: HWND) -> bool {
    let mut cls = [0u16; 64];
    let n = GetClassNameW(fg, cls.as_mut_ptr(), 64).max(0) as usize;
    matches!(String::from_utf16_lossy(&cls[..n]).as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd" | "RustExplorer" | "WinRustClip" | "WinRustBarSettings")
}

/// Whether the foreground window is a screen-capture overlay rather than a fullscreen game or video: a known
/// capture-tool exe (portable builds rename it, so Sniplite matches by its file-name prefix), a borderless topmost
/// tool/layered/DirectComposition overlay, or QQ's screenshot overlay and its layers. `file` is the lower-case
/// executable file name. Shared by `fg_covers` and `capture_overlay_fullscreen` so both classify it the same way.
pub(super) unsafe fn is_capture_foreground(fg: HWND, file: &str, style: u32, exs: u32) -> bool {
    let capture = is_capture_exe(file);
    // QQ's screenshot overlay and its layers: topmost, no taskbar button, styles change while selecting (#2566)
    let qq_shot = file == "qq.exe"
        && exs & WS_EX_TOPMOST != 0 && exs & WS_EX_APPWINDOW == 0
        && (exs & (WS_EX_TOOLWINDOW | WS_EX_LAYERED) != 0
            || !GetWindow(fg, GW_OWNER).is_null() || exs & 0x0020_0000 != 0 || style & WS_CAPTION != WS_CAPTION);
    capture || is_capture_overlay(exs) || qq_shot
}

/// True while a full-screen capture overlay owns the foreground (Windows Snipping Tool / ScreenClippingHost, Snipaste,
/// PixPin, QQ's screenshot overlay and the other tools listed in `CAPTURE_EXES`). `fg_covers` lets the bar stay
/// visible under them; the work area they reset in the meantime is not drift to fight, or the correction budget would
/// be spent before they close. Uses the same foreground predicate as `fg_covers`; a framed, maximized capture-tool
/// window is an ordinary app window, not an overlay.
pub(crate) unsafe fn capture_overlay_fullscreen() -> bool {
    let fg = GetForegroundWindow();
    if fg.is_null() || IsWindowVisible(fg) == 0 || shell_foreground(fg) {
        return false;
    }
    let style = GetWindowLongW(fg, GWL_STYLE) as u32;
    if IsZoomed(fg) != 0 && !bare(style) {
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
    let exe = exe_of(fg).to_lowercase();
    is_capture_foreground(fg, exe.rsplit('\\').next().unwrap_or(""), style, exs)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn capture_exe_matches_known_tools_and_sniplite_prefix() {
        assert!(CAPTURE_EXES.iter().all(|f| is_capture_exe(f)));
        assert!(is_capture_exe("snippingtool.exe"));
        assert!(is_capture_exe("snipaste.exe"));
        assert!(is_capture_exe("sharex.exe"));
        assert!(is_capture_exe("sniplite.exe"));
        assert!(is_capture_exe("sniplite64.exe"));
        assert!(!is_capture_exe("qq.exe"));
        assert!(!is_capture_exe("notepad.exe"));
        assert!(!is_capture_exe(""));
    }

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
