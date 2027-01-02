//! topbar: a bar on every other monitor (#124), like Windows 11's: Start, the same pins and windows, the clock, and the
//! tray icons chosen for that monitor (#305). The system group stays on the main bar. With the Oxid style it is the main
//! dock itself, drawn a second time (dock.rs); a floating dock of another style stands there too (pill.rs); on the Left and Right edges it stands vertically along the monitor's height.
//! A button with windows shows their previews on hover, and a click on one with several steps through them. A right click
//! opens the same menus as on the primary bar (app menu, the bar menu, Start, the clock), next to this bar at the click.
use super::*;
use super::workarea::{bar_rect_edge, work_edge};
#[cfg(test)]
use super::workarea::{bar_rect, work};
use windows_sys::Win32::Graphics::Gdi::{EnumDisplayMonitors, HMONITOR, MONITORINFO, MONITORINFOEXW, MonitorFromPoint};
use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, GetDpiForWindow, MDT_EFFECTIVE_DPI, SetThreadDpiAwarenessContext};

mod dock; // the Oxid dock on these monitors
mod dock_anim;
mod dock_mouse;
mod drag;
mod notch;
mod own; // the settings a dock has of its own
mod pill; // the floating dock of the other styles
pub(crate) use dock::{hides, icon_for, lent, tick};
pub(crate) use dock_anim::is_sliding as dock_sliding;
pub(crate) use dock_mouse::fly_pos;
pub(crate) use notch::{notch, notches};
pub(crate) use own::{any_bell, any_liquid};
pub(crate) use pill::follow_content;

thread_local! {
    pub(super) static FRAMES: RefCell<HashMap<HWND, Cell<FrameBuf>>> = RefCell::new(HashMap::new());
    pub(super) static BARS: RefCell<Vec<(HWND, [i32; 4])>> = const { RefCell::new(Vec::new()) }; // window and its monitor (l, t, r, b)
    pub(super) static EXTRA_META: RefCell<HashMap<HWND, crate::panels::Panel>> = RefCell::new(HashMap::new()); // extra panels on the main bar's monitor (#4243)
    // the scale the rest of the bar (and the shared icon caches) run at, noted while a bar is drawn at its own monitor's scale
    static BASE: Cell<f32> = const { Cell::new(1.0) };
    static DEPTH: Cell<u32> = const { Cell::new(0) };
    // icon caches of the other scales (scale in percent; an Oxid dock: minus the icon's size, px): the shared ones hold icons rendered at the main bar's pixel size,
    // and a 24 px icon stretched over 42 px is jagged, so each scale gets icons rendered at its own size
    pub(super) static ICONS: RefCell<HashMap<i32, HashMap<String, HICON>>> = RefCell::new(HashMap::new());
    pub(super) static HOT: Cell<(HWND, i32)> = const { Cell::new((null_mut(), NONE)) };
    static HIDDEN: RefCell<(u64, String)> = const { RefCell::new((0, String::new())) }; // (read at, the displays without a bar)
    pub(super) static APPLIED: RefCell<Option<String>> = const { RefCell::new(None) }; // the list the bars and taskbars follow now
}

/// The displays without a taskbar (rust-settings' Display page writes the list), read at most once a second.
pub(super) fn hidden() -> String {
    let now = unsafe { now_ms() };
    HIDDEN.with_borrow_mut(|(at, list)| {
        if now.saturating_sub(*at) > 1000 {
            (*at, *list) = (now, winrust_common::bar_displays::list());
        }
        list.clone()
    })
}

/// No taskbar on this display (`dev` is its GDI name, \\.\DISPLAY2). The main display is never asked.
pub(super) fn hidden_display(list: &str, dev: &[u16]) -> bool {
    !list.is_empty() && winrust_common::bar_displays::monitor_key(dev).is_some_and(|k| winrust_common::bar_displays::listed(list, &k))
}

/// Explorer's taskbar `t` sits on the monitor that hosts the main bar: our bar replaces it there.
pub(crate) unsafe fn on_bar_monitor(t: HWND) -> bool {
    let mut mi: MONITORINFO = zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    GetMonitorInfoW(MonitorFromWindow(t, MONITOR_DEFAULTTONEAREST), &mut mi) != 0
        && [mi.rcMonitor.left, mi.rcMonitor.top, mi.rcMonitor.right, mi.rcMonitor.bottom] == crate::barmon::rect()
}

/// Explorer's taskbar `t` of another monitor sits on a display without a taskbar.
pub(crate) unsafe fn hidden_at(t: HWND) -> bool {
    let list = hidden();
    if list.is_empty() {
        return false;
    }
    let mut mi: MONITORINFOEXW = zeroed();
    mi.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
    GetMonitorInfoW(MonitorFromWindow(t, MONITOR_DEFAULTTONEAREST), &mut mi as *mut _ as *mut MONITORINFO) != 0
        && mi.monitorInfo.dwFlags & 1 == 0 // not the primary monitor
        && !on_bar_monitor(t)
        && hidden_display(&list, &mi.szDevice)
}

/// A display was taken off or put back on the list: the bars follow, and Explorer's taskbar comes back on a display that is
/// back on the list while the bar keeps to the primary monitor. Once a second, from the bar's timer.
pub(crate) unsafe fn follow_hidden() {
    let list = hidden();
    if APPLIED.with_borrow(|a| a.as_ref() == Some(&list)) {
        return;
    }
    sync();
    let hide = ours_to_hide();
    for t in tray().into_iter().skip(1).filter(|t| !t.is_null() && !hide.contains(t) && !on_bar_monitor(*t)) {
        give_back(t, OLD_STATE.get());
    }
    hide_taskbar_if_shown();
    refresh_windows(); // the buttons follow at once: that display's windows move to the primary bar or back to their own
}

/// The monitor of `id` (`mon_id`) has a bar of its own. False for one without a taskbar: its windows go on the main bar.
pub(crate) fn has_bar(id: isize) -> bool {
    bar_on(&bars(), id).is_some()
}

/// The bar of the monitor `id` (`mon_id`), by the monitor it was made for: a hidden dock waits on the one below.
pub(super) fn bar_on(bars: &[(HWND, [i32; 4])], id: isize) -> Option<HWND> {
    let key = |m: [i32; 4]| {
        let raw = ((m[0] as i64) << 32 | (m[1] as i64 & 0xffff_ffff)) as isize;
        if raw == 0 { isize::MIN + 1 } else { raw } // as mon_id: 0 is the main bar's mark
    };
    bars.iter().find(|(_, m)| key(*m) == id).map(|b| b.0)
}

fn off_marker() -> PathBuf {
    appdata_file("topbar-primary-only.txt")
}

pub(crate) fn enabled() -> bool {
    !off_marker().exists()
}

pub(crate) fn set_enabled(on: bool) {
    let _ = if on { winrust_common::user_fs::remove_file(off_marker()) } else { winrust_common::user_fs::write(off_marker(), "1") };
    if !on {
        for &t in unsafe { tray() }.iter().skip(1).filter(|&&t| !unsafe { hidden_at(t) || on_bar_monitor(t) }) {
            unsafe { give_back(t, OLD_STATE.get()) }; // our bars go: explorer's own come back on those monitors (not on a display without a taskbar, nor under the main bar)
        }
    }
}

/// The two switches that are files of their own, not in `OPTS`: the other monitors' bars and the power buttons. True when
/// WinRust Settings changed one; explorer's taskbars come back where our bars go, as in the bar's own settings.
pub(crate) fn follow_settings() -> bool {
    static LAST: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(u32::MAX);
    let on = enabled();
    let now = u32::from(on) | u32::from(power_shown()) << 1;
    let old = LAST.swap(now, Relaxed);
    if !on && old & 1 != 0 {
        set_enabled(false);
    }
    old != now
}

pub(crate) fn bars() -> Vec<(HWND, [i32; 4])> {
    BARS.with_borrow(|b| b.clone())
}

/// Whether `w` is the bar window of one of the other monitors.
pub(crate) fn is_bar(w: HWND) -> bool {
    BARS.with_borrow(|b| b.iter().any(|&(h, _)| h == w))
}

pub(super) fn rect([left, top, right, bottom]: [i32; 4]) -> RECT {
    RECT { left, top, right, bottom }
}

pub(super) const PER_MONITOR_V2: isize = -4; // DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2

/// Runs `f` as the bar window `hwnd` of one monitor: per-monitor aware, so a pixel is a real pixel and `sc` scales by that
/// monitor's own DPI. The window used to be drawn at the primary monitor's scale and stretched by Windows, which made a
/// portrait monitor at 175 % soft and its icons and spacing differ from the main bar; drawn natively it is as sharp as that.
pub(crate) unsafe fn at_monitor<R>(hwnd: HWND, f: impl FnOnce() -> R) -> R {
    let ctx = SetThreadDpiAwarenessContext(PER_MONITOR_V2 as _);
    let dpi = GetDpiForWindow(hwnd);
    let scale = SCALE.replace(if dpi == 0 { SCALE.get() } else { dpi as f32 / 96.0 });
    if DEPTH.replace(DEPTH.get() + 1) == 0 {
        BASE.set(scale);
    }
    let mut mi: MONITORINFO = zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    let mon = MonitorFromWindow(hwnd, MONITOR_DEFAULTTONEAREST);
    let screen = if !mon.is_null() && GetMonitorInfoW(mon, &mut mi) != 0 {
        [mi.rcMonitor.left, mi.rcMonitor.top, mi.rcMonitor.right, mi.rcMonitor.bottom]
    } else {
        crate::barmon::rect()
    };
    let out = crate::barmon::with_screen_px(screen, f);
    DEPTH.set(DEPTH.get() - 1);
    SCALE.set(scale);
    SetThreadDpiAwarenessContext(ctx);
    out
}

/// The icon of a button at this monitor's own pixel size (`fallback`, the one the shared caches hold, when the scale is the
/// main bar's anyway or the shell has none): pins by their shortcut, running apps the way the main bar finds theirs.
pub(super) unsafe fn crisp_icon(b: &Btn, fallback: HICON) -> HICON {
    let scale = SCALE.get();
    // an Oxid dock may have its own icon size: its icons are kept by their size in pixels (negative, apart from the scales)
    let px = if crate::mac_dock() { -crate::mac::icon_load_px() } else { 0 };
    let main_px = if px == 0 {
        0
    } else {
        SCALE.set(BASE.get());
        let main = i18n::style::lend(None, crate::mac::icon_load_px);
        SCALE.set(scale);
        -main
    };
    if (scale - BASE.get()).abs() < 0.01 && px == main_px {
        return fallback;
    }
    let key = if px == 0 { (scale * 100.0).round() as i32 } else { px };
    let ic = match b.pin {
        Some(p) => {
            let pin = PINS.with_borrow(|pins| pins.get(p).map(|p| (p.lnk.clone(), p.target.clone(), p.file_manager)));
            pin.map_or(null_mut(), |(lnk, target, file_manager)| {
                // the pin of a file manager that replaces Explorer takes its icon from that program, as `load_pins` does
                let lnk = if file_manager { wide(&target) } else { lnk };
                let name = format!("pin:{}", wstr_of(&lnk));
                if let Some(ic) = ICONS.with_borrow(|m| m.get(&key).and_then(|m| m.get(&name)).copied()) {
                    return ic;
                }
                let ic = lnk_icon(&lnk, &target);
                ICONS.with_borrow_mut(|m| m.entry(key).or_default().insert(name, ic));
                ic
            })
        }
        None => match b.wins.first() {
            Some(&w) => {
                // win_icon fills EXE_ICONS: lend it this scale's cache for the call
                let mut mine = ICONS.with_borrow_mut(|m| m.remove(&key)).unwrap_or_default();
                EXE_ICONS.with_borrow_mut(|e| std::mem::swap(e, &mut mine));
                let ic = win_icon(w, &win_aumid(w));
                EXE_ICONS.with_borrow_mut(|e| std::mem::swap(e, &mut mine));
                ICONS.with_borrow_mut(|m| m.insert(key, mine));
                ic
            }
            None => null_mut(),
        },
    };
    if ic.is_null() { fallback } else { ic }
}

/// Drops the icons of the other scales (the size or the theme changed).
pub(crate) unsafe fn clear_icons() {
    clock_width::forget();
    for (_, m) in ICONS.take() {
        for (_, ic) in m {
            if !ic.is_null() {
                DestroyIcon(ic);
            }
        }
    }
}

/// The screen edge the bars currently stand on.
pub(crate) fn current_edge() -> workarea::Edge {
    match i18n::style::side() {
        i18n::style::Side::Left => workarea::Edge::Left,
        i18n::style::Side::Right => workarea::Edge::Right,
        _ if at_top() => workarea::Edge::Top,
        _ => workarea::Edge::Bottom,
    }
}

/// Whether `w` is an extra panel instance on the main bar's monitor (as opposed to another monitor's bar).
pub(crate) fn is_extra(w: HWND) -> bool {
    EXTRA_META.with_borrow(|m| m.contains_key(&w))
}

pub(super) fn extra_of(w: HWND) -> Option<crate::panels::Panel> {
    EXTRA_META.with_borrow(|m| m.get(&w).copied())
}

/// The screen edge a specific secondary bar or extra panel `w` stands on.
pub(crate) fn edge_of(w: HWND) -> workarea::Edge {
    extra_of(w).map_or_else(current_edge, |p| p.edge)
}

/// Per-panel module visibility for `w` (extra panel's own config, or secondary-monitor defaults).
pub(super) fn modules_of(w: HWND) -> crate::panels::PanelModules {
    if let Some(p) = extra_of(w) {
        return p.modules;
    }
    crate::panels::PanelModules {
        start: opt(Opt::SecondNoStart) == 0,
        pins: opt(Opt::SecondNoPins) == 0,
        windows: true,
        search: opt(Opt::SecondNoSearch) == 0,
        tray: opt(Opt::SecondNoTray) == 0,
        clock: opt(Opt::SecondNoClock) == 0,
        widgets: opt(Opt::SecondNoWidgets) == 0,
    }
}

/// Extra panels always render as standard edge bars rather than floating Oxid docks.
pub(super) fn use_dock(w: HWND) -> bool {
    crate::mac_dock() && !is_extra(w)
}

/// The bar `w` is a floating dock, Oxid's or another style's: the main bar's row stands on it. Never an extra panel.
pub(super) fn floats(w: HWND) -> bool {
    pill::floats() && !is_extra(w)
}

pub(super) fn bar_side_titles(w: HWND) -> bool {
    edge_of(w).is_vert() && opt(Opt::SideTitles) != 0 && !crate::mac()
}

pub(crate) mod clock_width;
mod draw;
mod fades;
mod layout;
mod tray_prefs;
mod monitors;
mod search;
pub(crate) use search::position_fallback as position_search_fallback;
mod vertical;
mod wnd;
#[cfg(test)]
mod second_tests;

pub use monitors::others;
pub(crate) use layout::{button_at_cursor, tray_icon_rects};
pub(crate) use tray_prefs::tray_drawn;
pub(crate) use monitors::{drifted, invalidate, invalidate_widgets, keep_bar_awake, own_work_area, release, repair_work_areas, reserved_work_area, restore_work_areas, sync, update};

/// Where button `i` is on the bar of `w`'s monitor, on screen: a window there minimizes into it. None on the main bar's monitor.
pub(crate) unsafe fn button_rect(w: HWND, i: i32) -> Option<RECT> {
    let bar = bar_on(&bars(), crate::mon_id(MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST)))?;
    let c = at_monitor(bar, || if floats(bar) { dock::button_cx(bar, i) } else { wnd::button_cx(bar, i) })?;
    Some(button_box(dock::stands(bar), c, vert()))
}

/// The button with its middle at `c` along a bar that stands at `b`, as long as the bar is thick.
pub(super) fn button_box(b: [i32; 4], c: i32, vert: bool) -> RECT {
    let (b, half) = (rect(b), (b[2] - b[0]).min(b[3] - b[1]) / 2);
    if vert { RECT { top: c - half, bottom: c + half, ..b } } else { RECT { left: c - half, right: c + half, ..b } }
}

pub(crate) unsafe fn raise() {
    if crate::fullscreen::capture_overlay_active() {
        return;
    }
    for (w, _) in bars() {
        if IsWindowVisible(w) != 0 {
            SetWindowPos(w, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }
}
pub(crate) use vertical::{menu_pos, panel_pos, panel_room, preview_pos, start_y};

/// The rectangle of the bar `hwnd` on the screen and that of its monitor, None for a window that is not one of these bars.
pub(crate) unsafe fn bar_and_monitor(hwnd: HWND) -> Option<(RECT, [i32; 4])> {
    let m = bars().into_iter().find(|b| b.0 == hwnd)?.1;
    let mut r: RECT = zeroed();
    (GetWindowRect(hwnd, &mut r) != 0).then_some((r, m))
}

/// The monitor a secondary bar belongs to (from its stored monitor rect, even while sliding off-screen).
pub(crate) unsafe fn monitor_of(hwnd: HWND) -> Option<HMONITOR> {
    let m = bars().into_iter().find(|b| b.0 == hwnd)?.1;
    Some(MonitorFromPoint(POINT { x: (m[0] + m[2]) / 2, y: (m[1] + m[3]) / 2 }, MONITOR_DEFAULTTONEAREST))
}

/// The bar and the button the pointer is on.
pub(crate) fn hovered() -> (HWND, i32) {
    HOT.get()
}
