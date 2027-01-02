//! Fullscreen monitor-coverage geometry and desktop-class helpers.

use super::*;

/// Pure class-name check for desktop shell windows: Explorer's own, `rust-explorer --desktop`, or a desktop fence.
pub(crate) fn is_desktop_class(cls: &str) -> bool {
    matches!(cls, "Progman" | "WorkerW" | "WinRustFence")
}

/// The desktop's window: Explorer's own, `rust-explorer --desktop`, or a desktop fence.
pub(crate) unsafe fn desktop_class(w: HWND) -> bool {
    let mut cls = [0u16; 16];
    let n = GetClassNameW(w, cls.as_mut_ptr(), 16).max(0) as usize;
    is_desktop_class(&String::from_utf16_lossy(&cls[..n]))
}

/// A window with no frame left at all, neither a title nor a sizing border. Maximized and as big as the monitor it is
/// an app in full screen: Chromium browsers and some players stay "maximized" when their video takes the screen,
/// and they take off both. An app that is frameless by design keeps the sizing border while it is merely maximized.
pub(crate) fn bare(style: u32) -> bool {
    style & WS_CAPTION != WS_CAPTION && style & WS_THICKFRAME == 0
}

/// Does `w` cover whole the monitor it is on (a fullscreen game, video or viewer)?
/// Fails closed (returns true) if monitor info cannot be queried during a display mode switch.
pub(crate) unsafe fn covers_own_monitor(w: HWND) -> bool {
    let mut mi: MONITORINFO = zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    if GetMonitorInfoW(MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST), &mut mi) == 0 { return true; }
    window_covers_monitor(w, mi.rcMonitor, GetWindowLongW(w, GWL_STYLE) as u32, IsZoomed(w) != 0)
}

/// Every monitor, in the caller's DPI context, like the one-monitor queries above; the `fallback` monitor if the
/// enumeration gives none (a display mode switch in flight), so detection never loses the monitor it had.
pub(super) unsafe fn all_monitors(fallback: HMONITOR) -> Vec<RECT> {
    let mut v: Vec<RECT> = crate::barmon::all().into_iter().map(|(_, m, _)| second::rect(m)).collect();
    if v.is_empty() {
        let mut mi: MONITORINFO = zeroed();
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(fallback, &mut mi) != 0 {
            v.push(mi.rcMonitor);
        }
    }
    v
}

/// Every monitor `w` covers whole, by its own rect and style: the per-monitor form of `window_covers_monitor`.
pub(super) unsafe fn window_covered_monitors(w: HWND, monitors: &[RECT]) -> Vec<RECT> {
    let style = GetWindowLongW(w, GWL_STYLE) as u32;
    let zoomed = IsZoomed(w) != 0;
    if zoomed && !bare(style) {
        return Vec::new();
    }
    let mut outer: RECT = zeroed();
    if GetWindowRect(w, &mut outer) == 0 {
        return Vec::new();
    }
    let mut client: RECT = zeroed();
    let mut origin = POINT { x: 0, y: 0 };
    let client = if GetClientRect(w, &mut client) == 0 || ClientToScreen(w, &mut origin) == 0 {
        None
    } else {
        Some(RECT { left: origin.x, top: origin.y, right: origin.x + client.right, bottom: origin.y + client.bottom })
    };
    covered_monitors(outer, style & WS_CAPTION == WS_CAPTION, zoomed, client, monitors)
}

pub(super) unsafe fn window_covers_monitor(w: HWND, monitor: RECT, style: u32, zoomed: bool) -> bool {
    if zoomed && !bare(style) {
        return false;
    }
    let mut outer: RECT = zeroed();
    if GetWindowRect(w, &mut outer) == 0 {
        return false;
    }
    covers_monitor(outer, monitor, style & WS_CAPTION == WS_CAPTION, zoomed, || {
        let mut client: RECT = zeroed();
        let mut origin = POINT { x: 0, y: 0 };
        if GetClientRect(w, &mut client) == 0 || ClientToScreen(w, &mut origin) == 0 {
            return None;
        }
        Some(RECT { left: origin.x, top: origin.y, right: origin.x + client.right, bottom: origin.y + client.bottom })
    })
}

/// A framed maximized window overhangs the monitor (#88), and a non-zoomed framed window filling `rcWork == rcMonitor`
/// under auto-hide has Win10 DWM side borders (`-7`/`-8`) with its title bar still on screen. A windowed game that
/// pushed its title bar above the screen overhangs the top more than the sides (`top_over > left_over`) and its client
/// area itself covers the monitor.
pub(crate) fn covers_monitor(outer: RECT, monitor: RECT, caption: bool, zoomed: bool, client: impl FnOnce() -> Option<RECT>) -> bool {
    let covers = |r: RECT| r.left <= monitor.left && r.top <= monitor.top && r.right >= monitor.right && r.bottom >= monitor.bottom;
    if !covers(outer) || (caption && zoomed) {
        return false;
    }
    if caption {
        let left_over = (monitor.left - outer.left).max(0);
        let top_over = (monitor.top - outer.top).max(0);
        if left_over > 1 || top_over > 1 {
            return top_over > left_over && client().is_some_and(covers);
        }
        return client().is_none_or(covers);
    }
    true
}

/// Every monitor in `monitors` that `outer` covers whole, judged per monitor by `covers_monitor`: a window spanning
/// two monitors counts on both, one leaving a strip uncovered on neither. An empty rect, or an empty monitor in the
/// list, covers nothing and is covered by nothing.
pub(super) fn covered_monitors(outer: RECT, caption: bool, zoomed: bool, client: Option<RECT>, monitors: &[RECT]) -> Vec<RECT> {
    if outer.right <= outer.left || outer.bottom <= outer.top {
        return Vec::new();
    }
    monitors.iter().copied()
        .filter(|&mon| mon.right > mon.left && mon.bottom > mon.top && covers_monitor(outer, mon, caption, zoomed, || client))
        .collect()
}

/// `covered` with the window's own (nearest) monitor `own` kept, once: an exclusive fullscreen window counts on its
/// own monitor even when its rect fully covers only a smaller adjacent one, as it did before per-monitor coverage.
pub(super) fn with_own_monitor(mut covered: Vec<RECT>, own: RECT) -> Vec<RECT> {
    if !covered.iter().any(|r| r.left == own.left && r.top == own.top && r.right == own.right && r.bottom == own.bottom) {
        covered.push(own);
    }
    covered
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn framed_non_zoomed_desktop_windows_under_autohide_are_not_fullscreen() {
        let m = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };
        let win10_max = RECT { left: -8, top: -8, right: 1928, bottom: 1088 };
        let win10_tiled = RECT { left: -7, top: 0, right: 1927, bottom: 1087 };
        assert!(!covers_monitor(win10_max, m, true, false, || Some(m)));
        assert!(!covers_monitor(win10_tiled, m, true, false, || Some(m)));
        assert!(!covers_monitor(m, m, true, false, || Some(RECT { left: 8, top: 31, right: 1912, bottom: 1072 })));
        let framed_game = RECT { left: -8, top: -31, right: 1928, bottom: 1088 };
        assert!(covers_monitor(framed_game, m, true, false, || Some(m)));
        let left_mon = RECT { left: -1920, top: 0, right: 0, bottom: 1080 };
        assert!(!covers_monitor(RECT { left: -1928, top: -8, right: 8, bottom: 1088 }, left_mon, true, false, || Some(left_mon)));
        assert!(covers_monitor(RECT { left: -1928, top: -31, right: 8, bottom: 1088 }, left_mon, true, false, || Some(left_mon)));
    }

    #[test]
    fn a_spanning_window_covers_each_monitor_it_fully_covers() {
        let primary = RECT { left: 0, top: 0, right: 2560, bottom: 1440 };
        let secondary = RECT { left: -1920, top: 0, right: 0, bottom: 1080 };
        let mons = [primary, secondary];
        let arr = |v: Vec<RECT>| v.iter().map(|r| [r.left, r.top, r.right, r.bottom]).collect::<Vec<[i32; 4]>>();
        let (pa, sa) = ([0, 0, 2560, 1440], [-1920, 0, 0, 1080]);
        let span = RECT { left: -1920, top: 0, right: 2560, bottom: 1440 };
        assert_eq!(arr(covered_monitors(span, false, false, None, &mons)), vec![pa, sa]);
        assert_eq!(arr(covered_monitors(primary, false, false, None, &mons)), vec![pa]);
        assert_eq!(arr(covered_monitors(secondary, false, false, None, &mons)), vec![sa]);
        let into_primary = RECT { left: -1920, top: 0, right: 1000, bottom: 1440 };
        assert_eq!(arr(covered_monitors(into_primary, false, false, None, &mons)), vec![sa]);
        let short = RECT { left: -1920, top: 0, right: 2560, bottom: 1032 };
        assert!(covered_monitors(short, false, false, None, &mons).is_empty());
        assert!(covered_monitors(span, true, true, Some(span), &mons).is_empty());
        let hidpi = RECT { left: 0, top: 0, right: 2880, bottom: 1620 };
        let wide_span = RECT { left: -1920, top: 0, right: 2880, bottom: 1620 };
        assert_eq!(arr(covered_monitors(wide_span, false, false, None, &[hidpi, secondary])), vec![[0, 0, 2880, 1620], sa]);
        let zero = RECT { left: 0, top: 0, right: 0, bottom: 0 };
        assert!(covered_monitors(zero, false, false, None, &mons).is_empty());
        assert_eq!(arr(covered_monitors(span, false, false, None, &[zero, primary])), vec![pa]);
    }

    #[test]
    fn an_exclusive_window_keeps_its_own_monitor_beside_the_covered_one() {
        let small = RECT { left: 0, top: 0, right: 1280, bottom: 720 };
        let own = RECT { left: 1280, top: 0, right: 3840, bottom: 1440 };
        let arr = |v: Vec<RECT>| v.iter().map(|r| [r.left, r.top, r.right, r.bottom]).collect::<Vec<[i32; 4]>>();
        assert_eq!(arr(with_own_monitor(vec![small], own)), vec![[0, 0, 1280, 720], [1280, 0, 3840, 1440]]);
        assert_eq!(arr(with_own_monitor(vec![own, small], own)), vec![[1280, 0, 3840, 1440], [0, 0, 1280, 720]]);
        assert_eq!(arr(with_own_monitor(vec![], own)), vec![[1280, 0, 3840, 1440]]);
    }

    #[test]
    fn desktop_class_includes_winrust_fence() {
        assert!(is_desktop_class("Progman"));
        assert!(is_desktop_class("WorkerW"));
        assert!(is_desktop_class("WinRustFence"));
        assert!(!is_desktop_class("RustExplorer"));
        assert!(!is_desktop_class("CabinetWClass"));
        assert!(!is_desktop_class(""));
    }
}
