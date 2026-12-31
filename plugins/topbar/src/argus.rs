//! topbar: Argus's taskbar readings on the bar.
//!
//! Argus (the task manager) can put its hardware readings on the taskbar: a layered child window
//! ("ArgusTaskbarMonitor") of Explorer's taskbar, beside the notification area. Under the bar, Explorer's
//! taskbar is hidden — Argus finds it all the same, attaches to it, and the readings stay invisible with it.
//! The bar takes the monitor over: it becomes a child of the bar itself, and an invisible "TrayNotifyWnd"
//! stand-in over the bar's system group stands for the tray, so Argus puts the strip left of it just like it
//! would on the real taskbar. The layout reserves the strip's width the way it reserves the widgets' pills.
//! On the way out (the bar closes, a side bar takes over, Argus took its monitor away) the monitor goes back
//! under the taskbar it came from. Argus keeps full control of its strip: it measures, lays out, draws and
//! re-places it itself every half second; the bar only clears the room for it.
//!
//! Some versions keep measuring the original Shell_TrayWnd after SetParent. When it is our hidden host,
//! align its TrayNotifyWnd with the stand-in on the visible bar.

use super::*;

mod slot;

const MONITOR_CLASS: &str = "ArgusTaskbarMonitor";
const TRAY_CLASS: &str = "TrayNotifyWnd";

thread_local! {
    static ARGUS: Cell<isize> = const { Cell::new(0) }; // the monitor we host (0 = none)
    static HOME: Cell<isize> = const { Cell::new(0) }; // the taskbar it came from
    static TRAY: Cell<HWND> = const { Cell::new(null_mut()) }; // the tray stand-in Argus measures from
    static TRAY_KEY: Cell<(i32, i32, i32, i32)> = const { Cell::new((0, 0, 0, 0)) }; // the rect it was placed at
    static SLOT_W: Cell<i32> = const { Cell::new(0) }; // the strip's width, latched at its widest so far
    static AT_TRAY: Cell<bool> = const { Cell::new(false) }; // the strip sits beside the system group (Argus 'Next to tray'), not at the left end
    static SPAN: Cell<i32> = const { Cell::new(0) }; // space up to the system icons, including a displaced strip
}

/// The class name of a window ("" when it has none).
unsafe fn class_of(w: HWND) -> String {
    let mut cls = [0u16; 64];
    let n = GetClassNameW(w, cls.as_mut_ptr(), 64).max(0) as usize;
    String::from_utf16_lossy(&cls[..n])
}

// FindWindowW only searches top-level windows. Argus creates a direct child of a taskbar.
unsafe fn strip_under(home: HWND) -> Option<(HWND, HWND)> {
    if home.is_null() || IsWindowVisible(home) != 0 { return None; }
    let child = FindWindowExW(home, null_mut(), wide(MONITOR_CLASS).as_ptr(), null());
    (!child.is_null()).then_some((child, home))
}

/// The apps edge moves when the strip reserves space. Measuring from it would feed that
/// movement back into Argus on each refresh. Only adjust the host Argus came from.
pub(super) fn tray_start(apps: i32, widgets: i32, sys: i32) -> i32 {
    if ARGUS.get() == 0 { return apps; }
    if HOME.get() == HOST.get() as isize { return sys; }
    if widgets >= apps || TRAY_KEY.get().0 != sys || width() == 0 { return apps; }
    notify_edge(apps, widgets, sys - SPAN.get(), sc(6))
}

/// View Bar Spotify anchors to TrayNotifyWnd. With a compact tray the readings are to the left
/// of the first icon. Exclude only the empty leading pad, never a widget that occupies that space.
fn notify_edge(apps: i32, widgets: i32, strip: i32, pad: i32) -> i32 {
    apps.min(if widgets == strip - pad { strip } else { widgets })
}

/// In a compact layout the leading pad belongs to Argus. Drawing the line before that pad puts
/// it inside the music player's hover background. Split the existing gap without widening it.
pub(super) fn tray_divider(apps: i32, widgets: i32, sys: i32) -> i32 {
    let start = apps.min(widgets);
    let edge = notify_edge(apps, widgets, sys - SPAN.get(), sc(6));
    if edge > start { start + (edge - start) / 2 } else { start - sc(5) }
}

// An icon retry would make the strip's control window tear down a working monitor.
// Keep asking the same process's other windows for their missing icons.
pub(super) unsafe fn keep_control(recipient: HWND) -> bool {
    let m = ARGUS.get() as HWND;
    if m.is_null() { return false; }
    let pid = tray::window_pid(m);
    pid != 0 && pid == tray::window_pid(recipient) && class_of(recipient) == "ArgusTaskbarMonitorControl"
        && GetParent(m) == slot::parent(BAR.load(Relaxed) as HWND)
}

/// Once a second (the status tick): take an Argus monitor that is invisible because its taskbar is, follow its
/// width, and let the stand-in track the layout. Everything is cheap window queries; Argus does the rest.
pub(crate) unsafe fn poll(hwnd: HWND) {
    // a side bar takes no strip (like the widgets): give one back if the bar was horizontal before
    if vert() || HOST.get().is_null() || CLOSING.load(Relaxed) {
        if ARGUS.get() != 0 {
            release(hwnd);
        }
        return;
    }
    let m = ARGUS.get() as HWND;
    if !m.is_null() {
        if GetParent(m) != slot::parent(hwnd) || class_of(m) != MONITOR_CLASS {
            release(hwnd); // Argus closed its monitor, took it back, or moved it: the room goes free
        } else {
            follow(hwnd, m);
        }
        return;
    }
    let Some((m, home)) = strip_under(HOST.get()).or_else(|| strip_under(find_other("Shell_TrayWnd"))) else { return };
    if GetParent(m) != home { return; }
    if SetParent(m, hwnd).is_null() {
        return; // elevation or a lost race: leave it alone, the next tick looks again
    }
    HOME.set(home as isize);
    ARGUS.set(m as isize);
    make_tray(hwnd);
    sync_host();
    follow(hwnd, m);
}

/// The invisible tray stand-in over the bar's system group: the rect Argus reads the notification area from.
unsafe fn make_tray(hwnd: HWND) {
    if !TRAY.get().is_null() {
        return;
    }
    let cls = wide(TRAY_CLASS);
    let hi = GetModuleHandleW(null());
    RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(DefWindowProcW), hInstance: hi, lpszClassName: cls.as_ptr(), ..zeroed() });
    // never visible: an invisible child takes no input and draws nothing, and its rect is all Argus needs
    TRAY.set(CreateWindowExW(0, cls.as_ptr(), null(), WS_CHILD, 0, 0, 1, 1, hwnd, null_mut(), hi, null()));
    TRAY_KEY.set((0, 0, 0, 0));
}

/// Puts the stand-in over the system group, where the layout says it is now. Called on every paint of the
/// right group and after an adoption, so Argus always measures the tray where it is.
pub(crate) unsafe fn place_tray(sys0: i32, sys1: i32, top: i32, bot: i32) {
    let t = TRAY.get();
    if t.is_null() || sys1 <= sys0 {
        return;
    }
    let key = (sys0, top, sys1, bot);
    if TRAY_KEY.get() == key {
        return;
    }
    TRAY_KEY.set(key);
    SetWindowPos(t, null_mut(), sys0, top, sys1 - sys0, bot - top, SWP_NOZORDER | SWP_NOACTIVATE);
}

/// The width the strip takes on the bar (0 without one, or on a side bar). Latched at its widest so far, the
/// way the widgets' pills keep their size: a reading that gains a digit must not move the row on the bar.
pub(crate) fn width() -> i32 {
    if vert() || ARGUS.get() == 0 || second::lent() || !AT_TRAY.get() { // the one readings strip stands on the main bar, beside the tray
        return 0;
    }
    SPAN.get() + sc(6)
}

/// Some Argus builds keep anchoring to Explorer's hidden tray after a restart (#5028).
/// Only latch the width, never the offset. When the strip returns to our anchor, give the space back.
fn occupied_span(widest: i32, left: i32, right: i32, sys: i32) -> i32 {
    // Its right edge is fixed while digits come and go on the left.
    if left > 0 && right > left && right < sys { widest + (sys - right) } else { widest }
}

/// Use the space left by Explorer's tray only if the entire group fits. Centering gives both
/// neighbours breathing room. The strip's changing digit count never enters this calculation.
fn tray_in_gap(sys: i32, gap: i32, span: i32, pad: i32) -> Option<(i32, i32)> {
    if span <= 0 || gap < span + 2 * pad { return None; }
    let end = sys - (gap - span) / 2;
    Some((end - span, end))
}

pub(crate) fn compact_tray(sys: i32, span: i32) -> Option<(i32, i32)> {
    if width() == 0 || TRAY_KEY.get().0 != sys || HOME.get() == HOST.get() as isize { return None; }
    let space = SPAN.get() - SLOT_W.get();
    if slot::aligned() && space >= span { return Some((sys - span, sys)); }
    tray_in_gap(sys, space, span, sc(4))
}

/// Argus places its strip either at the left end or next to the tray (#5489). Check the position
/// it chose in its parent, before our offset: on a narrow bar the offset can take it past the middle.
unsafe fn follow(hwnd: HWND, m: HWND) {
    let mut r: RECT = zeroed();
    if GetWindowRect(m, &mut r) == 0 || r.right <= r.left { return; }
    let width = r.right - r.left;
    let widest = SLOT_W.get().max(width);
    SLOT_W.set(widest);
    let mut origin = POINT { x: r.left, y: r.top };
    let mut bar: RECT = zeroed();
    if ScreenToClient(slot::parent(hwnd), &mut origin) == 0 || GetClientRect(hwnd, &mut bar) == 0 { return; }
    let sys = TRAY_KEY.get().0;
    let at_tray = bar.right > 0 && origin.x >= bar.right / 2;
    let moved = AT_TRAY.replace(at_tray) != at_tray;
    let translate = at_tray && HOME.get() != HOST.get() as isize && !mac_dock() && !second::lent()
        && !winrust_common::style::caelestia() && sys > 0;
    let offset = if translate { slot::align(hwnd, m, origin, width, r.bottom - r.top, sys) } else { None };
    let span = if let Some(gap) = offset {
        widest + gap
    } else {
        slot::detach(m, hwnd);
        if translate { occupied_span(widest, origin.x, origin.x + width, sys) } else { widest }
    };
    if SPAN.replace(span) != span || moved {
        InvalidateRect(hwnd, null(), 0);
    }
}

/// Give the monitor back before removing either the tray stand-in or its original host.
pub(crate) unsafe fn release(hwnd: HWND) {
    let m = ARGUS.replace(0) as HWND;
    if m.is_null() { return; }
    let home = HOME.replace(0) as HWND;
    SLOT_W.set(0);
    AT_TRAY.set(false);
    SPAN.set(0);
    slot::detach(m, hwnd);
    // Argus may already have reattached to a new taskbar. Leave its new parent alone.
    if GetParent(m) == hwnd && class_of(m) == MONITOR_CLASS && class_of(home) == "Shell_TrayWnd" {
        SetParent(m, home);
    }
    let t = TRAY.get();
    if !t.is_null() {
        DestroyWindow(t);
        TRAY.set(null_mut());
        TRAY_KEY.set((0, 0, 0, 0));
    }
    if !hwnd.is_null() {
        InvalidateRect(hwnd, null(), 0);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_displaced_strip_can_share_its_gap_with_the_tray() {
        let sys = 2235;
        // At 175% two slots occupy 84 physical pixels. A third icon needs another 42.
        assert_eq!(tray_in_gap(sys, 108, 84, 7), Some((2139, 2223)));
        assert_eq!(tray_in_gap(sys, 150, 84, 7), Some((2118, 2202)));
        assert_eq!(tray_in_gap(sys, 108, 126, 7), None);
        assert_eq!(tray_in_gap(sys, 97, 84, 7), None);
        assert_eq!(tray_in_gap(sys, 98, 84, 7), Some((2144, 2228)));
        assert_eq!(tray_in_gap(sys, 0, 84, 7), None);
        assert_eq!(tray_in_gap(sys, 108, 0, 7), None);
    }

    #[test]
    fn music_widget_anchors_before_the_whole_group_without_reserving_the_player_window() {
        // At 175% the widget ends 10 px before the published edge. Only the cover may be visible.
        let start = notify_edge(2151, 1950, 1960, 10);
        assert_eq!(start, 1960);
        assert_eq!(start - 10, 1950);
        assert_eq!(notify_edge(2151, 1860, 1960, 10), 1860); // an extra status widget
        assert_eq!(notify_edge(1866, 1950, 1960, 10), 1866); // uncompressed tray
        assert_eq!(notify_edge(2109, 1908, 1918, 10), 1918); // one more visible tray icon
    }

    #[test]
    fn divider_clears_the_full_player_hover_background_at_fractional_scales() {
        let old_span = SPAN.replace(275);
        let old_scale = SCALE.get();
        for scale in [1.0, 1.25, 1.5, 1.75, 2.0] {
            SCALE.set(scale);
            let pad = sc(6);
            let player_end = 1960 - pad;
            let divider = tray_divider(2151, player_end, 2235);
            assert!(player_end < divider && divider + 1 < 1960);
            assert!(((divider - player_end) - (1960 - divider - 1)).abs() <= 1);
            assert_eq!(tray_divider(1866, player_end, 2235), 1866 - sc(5)); // standard tray
            assert_eq!(tray_divider(2151, 1860, 2235), 1860 - sc(5)); // leading widget
        }
        SCALE.set(1.75);
        assert_eq!(tray_divider(2151, 1950, 2235), 1955);
        SPAN.set(old_span);
        SCALE.set(old_scale);
    }

    #[test]
    fn reserve_the_actual_strip_without_latching_explorers_offset() {
        // Windows 10 at 175%: Argus occupies [1899, 2085), our system group starts at 2235.
        let span = occupied_span(186, 1899, 2085, 2235);
        assert_eq!(span, 336);
        assert_eq!(occupied_span(198, 1887, 2085, 2235), 348);
        assert_eq!(occupied_span(198, 1899, 2085, 2235), 348);
        assert!(2235 - span - 11 < 1899);
        assert_eq!(occupied_span(186, 2049, 2235, 2235), 186);
        assert_eq!(occupied_span(186, 2070, 2256, 2235), 186);
        for (left, sys) in [(0, 2235), (-100, 2235), (2300, 2235), (1899, 0)] {
            assert_eq!(occupied_span(186, left, left + 186, sys), 186);
        }
    }

    #[test]
    fn finds_a_child_strip_and_keeps_the_tray_anchor_stable_as_it_grows() {
        unsafe {
            // A private message-only window and its child. No real taskbar is involved.
            let hi = GetModuleHandleW(null());
            let class = wide(MONITOR_CLASS);
            let wc = WNDCLASSW { lpfnWndProc: Some(DefWindowProcW), hInstance: hi, lpszClassName: class.as_ptr(), ..zeroed() };
            assert_ne!(RegisterClassW(&wc), 0);
            let home = CreateWindowExW(0, wide("STATIC").as_ptr(), null(), 0, 0, 0, 0, 0, HWND_MESSAGE, null_mut(), hi, null());
            assert!(!home.is_null());
            assert_eq!(strip_under(home), None);
            let m = CreateWindowExW(0, class.as_ptr(), null(), WS_CHILD, 0, 0, 100, 20, home, null_mut(), hi, null());
            assert!(!m.is_null());
            assert_eq!(strip_under(home), Some((m, home)));
            HOST.set(home);
            HOME.set(home as isize);
            ARGUS.set(m as isize);
            for (size, reserved) in [(100, 100), (130, 130), (90, 130)] {
                SetWindowPos(m, null_mut(), 0, 0, size, 20, SWP_NOZORDER | SWP_NOACTIVATE);
                follow(home, m);
                assert_eq!(SLOT_W.get(), reserved);
                assert_eq!(tray_start(500 - reserved, 500, 600), 600);
            }
            release(home);
            assert_eq!(SLOT_W.get(), 0);
            assert_eq!(tray_start(500, 600, 600), 500);
            HOST.set(null_mut());
            AT_TRAY.set(false);
            DestroyWindow(home);
            UnregisterClassW(class.as_ptr(), hi);
        }
    }
}
