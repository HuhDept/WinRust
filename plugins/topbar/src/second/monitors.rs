//! Secondary monitor discovery, bar lifecycle, and work-area management.

use super::*;

/// The bar's rectangle on the monitor `m` in real pixels: the window is per-monitor aware.
pub(super) unsafe fn real_bar(m: [i32; 4]) -> [i32; 4] {
    let mon = MonitorFromPoint(POINT { x: (m[0] + m[2]) / 2, y: (m[1] + m[3]) / 2 }, MONITOR_DEFAULTTONEAREST);
    let ctx = SetThreadDpiAwarenessContext(PER_MONITOR_V2 as _);
    // asked as a per-monitor aware thread: a system-aware one is told the system DPI (96 here) for every monitor
    let (mut dx, mut dy) = (96u32, 96u32);
    GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
    let mut mi: MONITORINFO = zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    let known = GetMonitorInfoW(mon, &mut mi) != 0;
    let scale = SCALE.replace(dx as f32 / 96.0);
    let size = bar_h();
    let dock = (known && pill::floats()).then(|| {
        let r = mi.rcMonitor;
        let m = [r.left, r.top, r.right, r.bottom];
        dock::place_of(m, crate::mon_id(mon))
    });
    SCALE.set(scale);
    SetThreadDpiAwarenessContext(ctx);
    let edge = current_edge();
    if known {
        let r = mi.rcMonitor;
        let m = [r.left, r.top, r.right, r.bottom];
        dock.unwrap_or_else(|| bar_rect_edge(m, size, edge))
    } else {
        bar_rect_edge(m, bar_h(), edge)
    }
}

/// Runs `f` in the per-monitor aware (v2) context: monitor, bar, window and cursor rectangles are real pixels there,
/// whichever context the caller happened to be in. Every rectangle this module compares or hands to `set_work_area`
/// has to come from one such run, or a mixed-DPI setup mixes physical and virtualized pixels.
pub(super) unsafe fn per_monitor<R>(f: impl FnOnce() -> R) -> R {
    let ctx = SetThreadDpiAwarenessContext(PER_MONITOR_V2 as _);
    let out = f();
    SetThreadDpiAwarenessContext(ctx);
    out
}

/// Every monitor but the one that hosts the main bar.
pub unsafe fn others() -> Vec<[i32; 4]> {
    monitors().into_iter().map(|(m, ..)| m).collect()
}

/// The monitors that show one of Explorer's own taskbars (visible): their work area is Explorer's to reserve.
pub(crate) unsafe fn taskbar_monitors() -> Vec<[i32; 4]> {
    tray().into_iter().filter(|&t| !t.is_null() && IsWindowVisible(t) != 0).filter_map(|t| {
        let mut mi: MONITORINFO = zeroed();
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        (GetMonitorInfoW(MonitorFromWindow(t, MONITOR_DEFAULTTONEAREST), &mut mi) != 0).then_some([mi.rcMonitor.left, mi.rcMonitor.top, mi.rcMonitor.right, mi.rcMonitor.bottom])
    }).collect()
}

/// Monitors other than the bar's own that get no WinRust bar and no visible Explorer taskbar, with their current work
/// area. Their work area must be the whole monitor: a stale smaller area would shrink their maximized windows.
pub(super) unsafe fn free_work_areas(barred: &[[i32; 4]]) -> Vec<([i32; 4], [i32; 4])> {
    let taskbars = taskbar_monitors();
    monitors().into_iter().map(|(m, w, _)| (m, w)).filter(|(m, _)| workarea::free_monitor(*m, barred, &taskbars)).collect()
}

/// The other monitors that get a bar: all but the displays without a taskbar.
pub(crate) unsafe fn barred_monitors() -> Vec<[i32; 4]> {
    if !enabled() { return Vec::new(); }
    let list = hidden();
    monitors().into_iter().filter(|(.., dev)| !hidden_display(&list, dev)).map(|(m, ..)| m).collect()
}

pub(super) type Monitor = ([i32; 4], [i32; 4], [u16; 32]);

/// Every monitor but the main bar's one: (monitor rect, current work area, GDI name).
pub(super) unsafe fn monitors() -> Vec<Monitor> {
    unsafe extern "system" fn each(m: HMONITOR, _: HDC, _: *mut RECT, lp: LPARAM) -> i32 {
        let mut mi: MONITORINFOEXW = zeroed();
        mi.monitorInfo.cbSize = size_of::<MONITORINFOEXW>() as u32;
        if GetMonitorInfoW(m, &mut mi as *mut _ as *mut MONITORINFO) != 0 {
            let (r, w) = (mi.monitorInfo.rcMonitor, mi.monitorInfo.rcWork);
            let m = [r.left, r.top, r.right, r.bottom];
            if m != crate::barmon::rect() {
                (*(lp as *mut Vec<Monitor>)).push((m, [w.left, w.top, w.right, w.bottom], mi.szDevice));
            }
        }
        1
    }
    per_monitor(|| {
        let mut v: Vec<Monitor> = Vec::new();
        EnumDisplayMonitors(null_mut(), null(), Some(each), &mut v as *mut _ as LPARAM);
        v
    })
}

/// The strip of the monitor `m` its bar `b` reserves on `edge`, the gap under a dock too.
pub(super) unsafe fn strip(m: [i32; 4], b: [i32; 4], edge: workarea::Edge) -> i32 {
    if pill::over_windows() || own::lend(own::id_of(m), |_, _| i18n::style::autohide() || (crate::mac_dock() && i18n::style::glass_cfg().fill)) { 0 } else { workarea::strip_on_edge(m, b, edge) }
}

thread_local! {
    static SYNCING: Cell<bool> = const { Cell::new(false) };
    static RESYNC_PENDING: Cell<bool> = const { Cell::new(false) };
}

pub(crate) fn syncing() -> bool { SYNCING.get() }

/// Independent callers (DPI, dock size, hidden displays) may arrive between phases of place().
pub(crate) unsafe fn sync() {
    if placement::placing() && !syncing() {
        placement::schedule_deferred_sync();
        return;
    }
    sync_from_place(placement::main_bar_hwnd(), crate::barmon::rect());
}

pub(crate) unsafe fn sync_from_place(hwnd: HWND, mon: [i32; 4]) {
    guarded_sync(hwnd, mon, None);
}

pub(super) unsafe fn guarded_sync(hwnd: HWND, mon: [i32; 4], mut repair: Option<&[isize]>) {
    if hwnd.is_null() || CLOSING.load(Relaxed) { return; }
    let mut replace = false;
    SYNCING.with(|busy| RESYNC_PENDING.with(|pending| {
        placement::run_bounded(busy, pending, || per_monitor(|| {
            if CLOSING.load(Relaxed) || replace { return; }
            let Some(neg) = placement::valid_main_negotiation(hwnd, mon).filter(|_| mon == crate::barmon::rect()) else {
                replace = true;
                return;
            };
            // A nested request may be geometry-only. Always do a complete second pass.
            replace = if let Some(dirty) = repair.take() {
                !work_area::repair(hwnd, mon, neg, dirty)
            } else {
                !sync_windows(hwnd, mon, neg)
            };
        }), || placement::schedule_deferred_sync());
    }));
    if replace { placement::place(hwnd); }
}

pub(super) unsafe fn sync_windows(hwnd: HWND, main: [i32; 4], neg: placement::MainNegotiation) -> bool {
    APPLIED.set(Some(hidden()));
    own::forget_keys();
    let edge = current_edge();
    let want = barred_monitors();
    let panels = crate::panels::active(edge);
    let removed_needs_spi = lifecycle::reconcile(main, &want, &panels);
    if !extra::commit(hwnd, main, neg, &panels, None, removed_needs_spi) { return false; }
    for (w, m) in bars().into_iter().filter(|&(w, _)| !is_extra(w)) {
        if crate::mac_dock() {
            crate::mac_glass(w);
            crate::liquid::aside(w, true);
        } else {
            if pill::on() { crate::shelf::gone(w as isize) } else { dock_anim::forget(w) }
            crate::liquid::release(w);
        }
        apply_opacity(w);
        let b = real_bar(m);
        let (px, py) = if pill::floats() { dock_anim::sync_home(w, b, m[3], IsWindowVisible(w) != 0) } else { (b[0], b[1]) };
        SetWindowPos(w, HWND_TOPMOST, px, py, b[2] - b[0], b[3] - b[1], SWP_NOACTIVATE);
        crate::placement::round_dock(w, b[2] - b[0], b[3] - b[1]);
        work_area::reserve_bar(w, m, strip(m, b, edge), edge);
        InvalidateRect(w, null(), 0);
    }
    work_area::repair_free(&want);
    update(hwnd);
    true
}

thread_local! {
    static KEPT: RefCell<HashMap<isize, crate::fullscreen::AutoHideState>> = RefCell::new(HashMap::new()); // per-bar auto-hide countdown state
    static DEMOTED: RefCell<std::collections::HashSet<isize>> = RefCell::new(std::collections::HashSet::new()); // secondary bars dropped behind fullscreen
}

pub(super) fn forget_visibility(w: HWND) {
    KEPT.with_borrow_mut(|k| k.remove(&(w as isize)));
    DEMOTED.with_borrow_mut(|d| d.remove(&(w as isize)));
}

/// Resets a secondary bar's auto-hide countdown when a popup/preview opens or closes on it.
pub(crate) unsafe fn keep_bar_awake(bar: HWND) {
    if bar.is_null() { return; }
    let now = crate::now_ms();
    KEPT.with_borrow_mut(|k| k.entry(bar as isize).or_default().keep_awake(now));
}

/// Hidden under a fullscreen window of its monitor, and with auto-hide once the pointer and popups have been gone for the hide delay.
pub(crate) unsafe fn update(main: HWND) {
    let list = bars();
    if list.is_empty() { return; }
    per_monitor(|| {
        let covered = fullscreen_monitors(main);
        let mut pt = POINT { x: 0, y: 0 };
        GetCursorPos(&mut pt);
        let main_edge = current_edge();
        let delay = crate::fullscreen::hide_delay();
        let now = crate::now_ms();
        for (w, m) in list {
            let shown = IsWindowVisible(w) != 0;
            let extra = extra_of(w);
            let edge = extra.map_or(main_edge, |p| p.edge);
            let (dock, floats) = (use_dock(w), floats(w));
            let b = if floats { dock::stands(w) } else if extra.is_some() {
                let Some(r) = extra::rect_of(w) else { continue };
                r
            } else { real_bar(m) };
            let hmon = MonitorFromPoint(POINT { x: (m[0] + m[2]) / 2, y: (m[1] + m[3]) / 2 }, MONITOR_DEFAULTTONEAREST);
            let edge_px = { let (mut dx, mut dy) = (96u32, 96u32); GetDpiForMonitor(hmon, MDT_EFFECTIVE_DPI, &mut dx, &mut dy); let s = SCALE.replace(dx as f32 / 96.0); let px = crate::edge::edge_px(); SCALE.set(s); px };
            let over = if dock { dock::over(m, b, (pt.x, pt.y), shown) || crate::shelf::under_at(w as isize, m, pt) } else { workarea::over_edge(m, if floats { pill::reach(m, b) } else { b }, (pt.x, pt.y), shown, edge, edge_px) };
            let id = crate::mon_id(hmon);
            let hide_mode = if extra.is_some() { i18n::style::autohide_mode() } else { own::lend(id, |_, _| i18n::style::autohide_mode()) };
            let hides = match hide_mode {
                i18n::style::AutoHide::Always => true,
                i18n::style::AutoHide::Smart => front_covers(w, b),
                i18n::style::AutoHide::Off => floats && pill::covered(w, b),
            };
            dock::watch(w, floats && hides);
            let keep = crate::fullscreen::KeepOpen {
                attention: attention_on_bar(if extra.is_none() && opt(Opt::OwnMonitor) != 0 { id } else { 0 }),
                pointer_over_bar: over,
                pointer_over_popup: crate::fullscreen::pointer_over_secondary_popup(w, hmon, pt),
                flyout_open: fly::open_on(hmon),
                tray_overflow_open: crate::popups::tray_flyout_on_bar(w),
                tray_menu_open: shown && crate::fullscreen::classic_menu_on(hmon),
                preview_open: crate::thumbs::preview_open_on_bar(w),
                ..Default::default()
            };
            let key = w as isize;
            let was_demoted = !floats && DEMOTED.with_borrow(|d| d.contains(&key));
            let eff_shown = shown && !was_demoted;
            let revealed = crate::fullscreen::bar_revealed();
            let fs = covered.contains(&m) && !revealed;
            let show = !fs && KEPT.with_borrow_mut(|k| k.entry(key).or_default().should_show_secondary(!hides || keep.any() || revealed, eff_shown, now, delay));
            if floats {
                dock_anim::set_target(w, m, show, fs);
            } else {
                let excl = fs && crate::fullscreen::is_exclusive_fs();
                let act = crate::fullscreen::reconcile_monitor(crate::fullscreen::MonitorSnapshot {
                    covered: fs,
                    revealed,
                    autohide_wants_hide: !fs && !show,
                    exclusive_d3d: excl,
                    bar_visible: eff_shown,
                    bar_at_pos: eff_shown,
                    bar_p: if eff_shown { 1.0 } else { 0.0 },
                    sliding: false,
                });
                let demoting = act.method == crate::fullscreen::HideMethod::DemoteZOrder;
                if show != eff_shown || was_demoted != demoting {
                    crate::fullscreen::apply_hide_method(w, act.method);
                    DEMOTED.with_borrow_mut(|d| if demoting { d.insert(key); } else { d.remove(&key); });
                }
            }
        }
    });
}

pub(crate) unsafe fn invalidate() {
    for (w, _) in bars() { InvalidateRect(w, null(), 0); }
}

/// A widget's text changed: the bars and docks that show them are painted again.
pub(crate) unsafe fn invalidate_widgets() {
    if extra::has_widgets() || own::any(|hides| !hides.widgets) { invalidate(); }
}

#[cfg(test)]
mod tests {
    use crate::fullscreen::AutoHideState;

    #[test]
    fn a_bar_waits_out_the_hide_delay_but_never_comes_back_by_itself() {
        let mut st = AutoHideState::new();
        assert!(st.should_show_secondary(true, false, 1000, 2000));
        assert!(st.should_show_secondary(false, true, 1000, 2000));
        assert!(st.should_show_secondary(false, true, 2999, 2000));
        assert!(!st.should_show_secondary(false, true, 3000, 2000));
        assert!(!st.should_show_secondary(false, false, 3010, 2000)); // a fullscreen window took it away meanwhile
    }
}

