//! topbar: the work area and how windows fit around the bar.
//! (split out of main.rs; shares its items through `super::*`).

use super::*;

thread_local! {
    pub(super) static BAR_WORK: Cell<(i32, i32, i32, i32)> = const { Cell::new((-1, -1, -1, -1)) }; // last work area reserved by place()
    pub(super) static BAR_OWN_WORK: Cell<(i32, i32, i32, i32)> = const { Cell::new((-1, -1, -1, -1)) }; // same, with only topbar's own strip
    pub(super) static BAR_SCREEN: Cell<[i32; 4]> = const { Cell::new([0, 0, 0, 0]) }; // bar monitor when BAR_WORK was computed
    pub(super) static DISPLAY_AT: Cell<u64> = const { Cell::new(0) }; // timestamp of last WM_DISPLAYCHANGE
    pub(super) static DRIFT_GATE: Cell<(u64, u32)> = const { Cell::new((0, 0)) }; // work-area drift correction budget (#312)
    static IN_PLACEMENT: Cell<u32> = const { Cell::new(0) }; // re-entrancy guard while Explorer IPC or place() is in flight
}

/// Nestable guard marking an active placement or Explorer AppBar IPC call so re-entrant
/// `WM_SETTINGCHANGE(SPI_SETWORKAREA)` / `ABN_POSCHANGED` messages return immediately without deadlocking (#5006).
pub(crate) struct PlacementGuard;
impl PlacementGuard {
    pub(crate) fn enter() -> Self {
        IN_PLACEMENT.set(IN_PLACEMENT.get() + 1);
        Self
    }
}
impl Drop for PlacementGuard {
    fn drop(&mut self) {
        IN_PLACEMENT.set(IN_PLACEMENT.get().saturating_sub(1));
    }
}

pub(crate) fn in_placement() -> bool {
    IN_PLACEMENT.get() > 0
}

unsafe fn main_edge_and_strip() -> (workarea::Edge, i32) {
    let edge = if vert() {
        if i18n::style::side() == i18n::style::Side::Left { workarea::Edge::Left } else { workarea::Edge::Right }
    } else if at_top() {
        workarea::Edge::Top
    } else {
        workarea::Edge::Bottom
    };
    // the dock reserves nothing: maximized windows take the whole screen and the dock floats over them, unless "Windows stop
    // above the floating dock" is on (#1604)
    // the macOS dock keeps its strip like a Mac's Dock: windows (maximized ones too) stop above it, nothing is covered
    // (or, with "full screen" chosen in Oxid's settings, floats over them: mac::fit_app then sizes the exceptions)
    let over = if mac_dock() { mac::floats() } else { dock() && opt(Opt::DockSpace) == 0 };
    let strip = workarea::strip(bar_h(), dock_gap(), i18n::style::autohide() || over);
    (edge, strip)
}

unsafe fn update_cached_work(mon: [i32; 4], edge: workarea::Edge, own_main: [i32; 4]) -> ([i32; 4], RECT) {
    let extra_strips: Vec<(workarea::Edge, i32)> = if i18n::style::autohide() { Vec::new() } else {
        panels::active(edge).into_iter().map(|p| (p.edge, bar_h_for_vert(p.edge.is_vert()))).collect()
    };
    let own = workarea::work_edges(own_main, &extra_strips);
    let eff = tray::appbar::work_for(mon, own);
    let work = RECT { left: eff[0], top: eff[1], right: eff[2], bottom: eff[3] };
    BAR_SCREEN.set(mon);
    BAR_OWN_WORK.set((own[0], own[1], own[2], own[3]));
    BAR_WORK.set((work.left, work.top, work.right, work.bottom));
    (own, work)
}

/// Reserves a strip on the bar's screen edge so maximized windows stay clear of it.
pub(super) unsafe fn place(hwnd: HWND) {
    if hwnd.is_null() { return; } // startup's status refresh asks with BAR not stored yet: a null bar is no AppBar and must not shift the work area
    let _guard = PlacementGuard::enter();
    apply_opacity(hwnd);
    if !explorer_appbar::enabled() && explorer_appbar::has_any() {
        explorer_appbar::remove_all();
        appbar_new(hwnd);
    }
    let [mx, my, mr, mb] = barmon::rect();
    let cy = mb - my;
    let mon = [mx, my, mr, mb];
    let (edge, strip) = main_edge_and_strip();
    // the bar has left another monitor: that monitor gets its whole work area back before the new one is reserved (one that
    // is unplugged or has another size now does not: its old size would go to the windows of the nearest monitor)
    let old = BAR_SCREEN.get();
    let old_own = BAR_OWN_WORK.get();
    if old[2] > old[0] && old != mon && !explorer_appbar::tracks_monitor(old) && barmon::all().iter().any(|m| m.1 == old) {
        let r = tray::appbar::work_for(old, old);
        set_work_area(RECT { left: r[0], top: r[1], right: r[2], bottom: r[3] });
    }
    let (own_main, skip_spi) = if explorer_appbar::enabled() && strip > 0 {
        match explorer_appbar::sync_bar(hwnd, CALLBACK, mon, edge, strip) {
            explorer_appbar::SyncResult::Applied(rc) => (explorer_appbar::work_excluding_bar(mon, edge, rc), true),
            explorer_appbar::SyncResult::TimedOut => (workarea::work_edge(mon, strip, edge), true),
            explorer_appbar::SyncResult::HungFallback
            | explorer_appbar::SyncResult::NoExplorer
            | explorer_appbar::SyncResult::Rejected => (workarea::work_edge(mon, strip, edge), false),
        }
    } else if explorer_appbar::enabled() {
        (mon, explorer_appbar::remove(hwnd))
    } else {
        (workarea::work_edge(mon, strip, edge), false)
    };
    // Without SMTO_BLOCK, a re-entrant WM_DISPLAYCHANGE / WM_DPICHANGED during Explorer IPC may have
    // already re-placed the bar on the new monitor rect; bail instead of overwriting it with stale geometry.
    if barmon::rect() != mon { return; }
    let (own, work) = update_cached_work(mon, edge, own_main);
    if !skip_spi {
        set_work_area(work);
    }
    let (x, w) = bar_x_w();
    // the dock has rounded corners, the other styles are a plain strip. DWM smooths them; a window region is a 1-bit mask
    // and left a staircase (#349), so the pill is only for Windows 10, which has no DWM rounding.
    // The glass style cuts its own corners into the picture (liquid.rs), so Windows must not round the window as well:
    // its smaller rounding and the shadow that comes with it showed as a faint second outline around the dock's ends.
    let dwm = dock_corner(hwnd);
    mac_glass(hwnd);
    liquid::aside(hwnd, mac_dock());
    dock_region(hwnd, w, bar_h(), dwm);
    if vert() {
        SetWindowPos(hwnd, HWND_TOPMOST, bar_x(), my, bar_h(), cy, SWP_NOACTIVATE | SWP_NOZORDER);
    } else {
        // SWP_NOZORDER: the bar is topmost from its creation on. Raising it again here (this runs on every display change, which
        // a game switching into fullscreen causes) put it over the game and knocked that out of fullscreen, in a loop.
        SetWindowPos(hwnd, HWND_TOPMOST, x, bar_y(), w, bar_h(), SWP_NOACTIVATE | SWP_NOZORDER);
    }
    InvalidateRect(hwnd, null(), 0);
    second::sync();
    if old != mon || old_own != (own[0], own[1], own[2], own[3]) {
        tray::appbar::notify_all();
    }
}

/// Asks DWM for the corners of a bar: round for the floating dock. False on Windows 10, which rounds none.
unsafe fn dock_corner(hwnd: HWND) -> bool {
    let corner: i32 = if mac() || (dock() && style().square()) { 1 } else if dock() { 2 } else { 0 }; // DWMWA_WINDOW_CORNER_PREFERENCE: square / round / default
    DwmSetWindowAttribute(hwnd, 33, &corner as *const i32 as _, 4) == 0
}

/// Cuts the pill out of a dock `w` x `h` px that DWM does not round, and takes the region off every other bar.
unsafe fn dock_region(hwnd: HWND, w: i32, h: i32, dwm: bool) {
    SetWindowRgn(hwnd, if bar_needs_rgn(dock(), mac(), style().square(), dwm) { CreateRoundRectRgn(0, 0, w + 1, h + 1, h, h) } else { null_mut() }, 1);
}

/// The main dock's corners on another monitor's bar, `w` x `h` real pixels.
pub(crate) unsafe fn round_dock(hwnd: HWND, w: i32, h: i32) {
    let dwm = dock_corner(hwnd);
    dock_region(hwnd, w, h, dwm);
}

/// Base work area on `mon` with only WinRust's own bar strip subtracted (before third-party AppBars).
pub(crate) unsafe fn own_work_for(mon: [i32; 4]) -> [i32; 4] {
    if mon == BAR_SCREEN.get()
        && let Some(w) = cached_work(BAR_OWN_WORK.get()) {
            return [w.left, w.top, w.right, w.bottom];
        }
    second::own_work_area(mon).unwrap_or(mon)
}

/// Recomputes and applies `mon`'s work area after a third-party AppBar changes or exits.
pub(crate) unsafe fn apply_appbar_work(mon: [i32; 4]) {
    let eff = tray::appbar::work_for(mon, own_work_for(mon));
    if mon == BAR_SCREEN.get() {
        BAR_WORK.set((eff[0], eff[1], eff[2], eff[3]));
    }
    set_work_area(RECT { left: eff[0], top: eff[1], right: eff[2], bottom: eff[3] });
}

/// The macOS style's frosted glass and hairline border on a bar or panel window, or neither in the other styles.
pub(crate) unsafe fn mac_glass(hwnd: HWND) {
    // the macOS style: a layered window with per-pixel alpha, its glass drawn by rust-glass (liquid.rs)
    if mac() {
        // square for Windows (DWMWCP_DONOTROUND): the corners are in the picture, and a window Windows rounds gets a
        // shadow and a clip of its own radius, which showed around the glass
        let square: i32 = 1;
        DwmSetWindowAttribute(hwnd, 33, &square as *const i32 as _, 4);
        liquid::adopt(hwnd);
        if liquid::enabled() {
            liquid::warm();
        } else {
            liquid::sync_gpu();
        }
    } else if !GetPropW(hwnd, wide("liquid").as_ptr()).is_null() {
        liquid::release(hwnd);
        settings::apply_opacity(hwnd);
    }
    if mac() {
        i18n::style::set_glass(hwnd, 0, None);
        let none = 0xFFFF_FFFEu32; // DWMWA_COLOR_NONE: the glass draws its own rim
        DwmSetWindowAttribute(hwnd, 34, &none as *const u32 as _, 4);
    } else {
        i18n::style::set_glass(hwnd, 0, None);
        let none = 0xFFFF_FFFFu32; // DWMWA_COLOR_DEFAULT
        DwmSetWindowAttribute(hwnd, 34, &none as *const u32 as _, 4);
    }
}

/// How far from its screen edge the bar may sit after ABM_QUERYPOS (room left for other appbars). Explorer sometimes answers
/// with a far-off edge (a stale or huge appbar entry), and the work area then shrank to half the screen (#106): past a
/// quarter of the screen, or off it, the bar goes back to the edge.
pub(super) fn sane_edge(offset: i32, size: i32) -> i32 {
    if (0..=size / 4).contains(&offset) { offset } else { 0 }
}

pub(super) unsafe fn set_work_area(mut want: RECT) {
    let mut mi: MONITORINFO = zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    let mon = MonitorFromRect(&want, MONITOR_DEFAULTTONEAREST);
    GetMonitorInfoW(mon, &mut mi);
    let cur = mi.rcWork;
    let changed = (cur.left, cur.top, cur.right, cur.bottom) != (want.left, want.top, want.right, want.bottom);
    if changed {
        // SPIF_SENDCHANGE waits for every top-level window (took ~3 s, #94): set quietly and post the notice instead
        SystemParametersInfoW(SPI_SETWORKAREA, 0, &mut want as *mut _ as *mut _, 0);
        PostMessageW(HWND_BROADCAST, WM_SETTINGCHANGE, SPI_SETWORKAREA as usize, 0);
    }
    // the desktop icon list too: with the bar on the top edge Explorer only keeps new icons (a file saved to the
    // Desktop) inside the work area when it knows it, otherwise they land behind the bar
    desk_icons::apply(want);
    let refit_all = DISPLAY_AT.get() != 0 && now_ms().saturating_sub(DISPLAY_AT.get()) < 2500;
    if changed || refit_all {
        let wf = WorkFit { mon, screen: mi.rcMonitor, old: cur, want, refit_all };
        EnumWindows(Some(fit_maximized), &wf as *const WorkFit as isize);
    }
}

fn cached_work((left, top, right, bottom): (i32, i32, i32, i32)) -> Option<RECT> {
    (left < right && top < bottom).then_some(RECT { left, top, right, bottom })
}

fn main_work_drifted(pair: Option<([i32; 4], [i32; 4])>) -> bool {
    pair.is_some_and(|(want, cur)| want != cur)
}

/// Repairs only the main monitor's drifted work area without re-applying opacity, DWM glass, region, or repainting.
unsafe fn repair_main_work_area(hwnd: HWND) {
    let Some((want, cur)) = main_work_pair() else { return; };
    if hwnd.is_null() || !main_work_drifted(Some((want, cur))) {
        return;
    }
    let mon = barmon::rect();
    let (edge, strip) = main_edge_and_strip();
    if strip == 0 && explorer_appbar::enabled() && explorer_appbar::has_live_tray() && explorer_appbar::tracks_monitor(mon) {
        return;
    }
    if explorer_appbar::enabled() && strip > 0 && explorer_appbar::has_live_tray() {
        // When only an extra panel on the main monitor lost its strip, `second::repair_work_areas()` repairs it.
        if explorer_appbar::tracks_hwnd(hwnd)
            && explorer_appbar::strip_intact(mon, workarea::work_edge(mon, strip, edge), cur)
        {
            return;
        }
        explorer_appbar::invalidate_pos(hwnd);
        match explorer_appbar::sync_bar(hwnd, CALLBACK, mon, edge, strip) {
            explorer_appbar::SyncResult::Applied(rc) => {
                if barmon::rect() == mon {
                    update_cached_work(mon, edge, explorer_appbar::work_excluding_bar(mon, edge, rc));
                }
                return;
            }
            explorer_appbar::SyncResult::TimedOut => return,
            explorer_appbar::SyncResult::HungFallback
            | explorer_appbar::SyncResult::NoExplorer
            | explorer_appbar::SyncResult::Rejected => {}
        }
        if barmon::rect() != mon { return; }
    }
    if let Some(want) = cached_work(BAR_WORK.get()) {
        set_work_area(want);
    }
}

/// Restores drifted work areas on the main and secondary monitors. If the main bar's monitor changed, re-places it;
/// otherwise repairs only the drifted work-area strips without repainting or re-styling the bar (#5006).
pub(super) unsafe fn fix_work_area_drift(hwnd: HWND) {
    let _guard = PlacementGuard::enter();
    if BAR_SCREEN.get() != barmon::rect() {
        place(hwnd);
        return;
    }
    repair_main_work_area(hwnd);
    // the other monitors too: after a restart Explorer's hidden secondary taskbars gave their strips back after our bars
    // had claimed theirs, and only the primary was put right, so maximized windows went under the side bars for good
    second::repair_work_areas();
}

unsafe fn main_work_pair() -> Option<([i32; 4], [i32; 4])> {
    let want = cached_work(BAR_WORK.get())?;
    let mut mi: MONITORINFO = zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    if GetMonitorInfoW(MonitorFromRect(&want, MONITOR_DEFAULTTONEAREST), &mut mi) == 0 { return None; }
    let cur = [mi.rcWork.left, mi.rcWork.top, mi.rcWork.right, mi.rcWork.bottom];
    if explorer_appbar::tracks_hwnd(BAR.load(Relaxed) as HWND) {
        let own = cached_work(BAR_OWN_WORK.get()).map_or([want.left, want.top, want.right, want.bottom], |r| [r.left, r.top, r.right, r.bottom]);
        return (!explorer_appbar::strip_intact(BAR_SCREEN.get(), own, cur)).then_some((own, cur));
    }
    Some(([want.left, want.top, want.right, want.bottom], cur))
}

/// Explorer and display changes can reset the work area after the bar has already claimed its edge.
pub(super) unsafe fn work_area_drifted() -> bool {
    if cached_work(BAR_WORK.get()).is_none() { return false; }
    second::drifted(main_work_pair()) // and every other monitor: a fullscreen app can reset one without touching the bar's (#601)
}

/// Explorer can insist on its own work area and answer every correction with another change: maximized windows then
/// resized without end (#312). Allow an initial burst of three corrections, then back off (3 s, 10 s, 30 s, 60 s) so
/// transient bursts recover within seconds (#3446) while a lasting fight still cannot resize windows without end.
pub(super) fn drift_gate((last, n): (u64, u32), now: u64) -> ((u64, u32), bool) {
    let elapsed = now.saturating_sub(last);
    if n == 0 || elapsed > 60_000 {
        return ((now, 1), true);
    }
    if n < 3 {
        return ((now, n + 1), true);
    }
    let wait = match n {
        3 => 3_000,
        4 => 10_000,
        5 => 30_000,
        _ => 60_000,
    };
    if elapsed >= wait {
        ((now, n.saturating_add(1).min(6)), true)
    } else {
        ((last, n), false)
    }
}

fn should_defer_drift_fix(explorer_enabled: bool, explorer_busy: bool, allows_spi_fallback: bool) -> bool {
    explorer_enabled && explorer_busy && !allows_spi_fallback
}

pub(super) unsafe fn may_fix_drift() -> bool {
    if should_defer_drift_fix(explorer_appbar::enabled(), explorer_appbar::is_busy(), explorer_appbar::allows_spi_fallback()) {
        return false;
    }
    let (next, ok) = drift_gate(DRIFT_GATE.get(), now_ms());
    DRIFT_GATE.set(next);
    ok
}

pub(super) fn reset_drift_gate() {
    DRIFT_GATE.set((0, 0));
}

/// Clears stale drift-correction counts once the work area has stayed intact for 10 s
/// (so isolated resets minutes apart do not accumulate into a long backoff).
pub(super) unsafe fn note_work_area_healthy() {
    let (last, n) = DRIFT_GATE.get();
    if n > 0 && now_ms().saturating_sub(last) >= 10_000 {
        DRIFT_GATE.set((0, 0));
    }
}


pub(crate) mod explorer_appbar;
mod fit;
mod unlock;

use fit::fit_maximized;
pub(crate) use unlock::{UNLOCK_TIMER, listen_unlock, session_changed, unlock_look};
pub(crate) use fit::{clamp_rect, fit_normal, fit_restored, keep_maximized_clear_of_bar, workspace};
#[cfg(test)]
pub(crate) use fit::{frame_overhang, maximized_rect, trim_reserved_edges};

/// Whether the bar window needs a 1-bit Win10 region fallback for rounded corners (Oxid glass cuts its own per-pixel alpha corners).
fn bar_needs_rgn(dock: bool, mac: bool, square: bool, dwm: bool) -> bool {
    dock && !mac && !square && !dwm
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn negative_monitor_coordinates_are_not_an_empty_reservation() {
        assert!(cached_work((-1920, 40, 0, 1080)).is_some());
        assert!(cached_work((-1, -1, -1, -1)).is_none());
        assert!(!bar_needs_rgn(true, true, false, false)); // Oxid glass never clips via SetWindowRgn on Win10
        assert!(bar_needs_rgn(true, false, false, false)); // non-glass floating dock on Win10 still uses region fallback
        assert!(!bar_needs_rgn(true, false, false, true)); // Win11 uses DWM corner preference
    }

    #[test]
    fn placement_guard_nests_and_main_work_drifted_checks_mismatch() {
        assert!(!in_placement());
        {
            let _outer = PlacementGuard::enter();
            assert!(in_placement());
            {
                let _inner = PlacementGuard::enter();
                assert!(in_placement());
            }
            assert!(in_placement());
        }
        assert!(!in_placement());
        assert!(!main_work_drifted(None));
        assert!(!main_work_drifted(Some(([0, 0, 2560, 1537], [0, 0, 2560, 1537]))));
        assert!(main_work_drifted(Some(([0, 0, 2560, 1537], [0, 0, 2560, 1600]))));
        assert!(should_defer_drift_fix(true, true, false));
        assert!(!should_defer_drift_fix(true, false, false));
        assert!(!should_defer_drift_fix(true, true, true));
        assert!(!should_defer_drift_fix(false, true, false));
    }

    #[test]
    fn drift_gate_recovers_after_burst_and_backs_off_on_sustained_fight() {
        let mut g = (0, 0);
        let step = |g: &mut (u64, u32), t: u64| { let (next, ok) = drift_gate(*g, t); *g = next; ok };
        // Four resets in < 1 s: first 3 pass, 4th is gated
        assert_eq!([100, 400, 700, 900].map(|t| step(&mut g, t)), [true, true, true, false]);
        // Still gated before 3 s, then allowed at +3 s (recovers in seconds instead of 60 s, #3446)
        assert!(!step(&mut g, 3_699));
        assert!(step(&mut g, 3_700));
        // Sustained fight backs off: 10 s, then 30 s, then 60 s (#312)
        assert!(!step(&mut g, 13_699));
        assert!(step(&mut g, 13_700));
        assert!(!step(&mut g, 43_699));
        assert!(step(&mut g, 43_700));
        assert!(!step(&mut g, 103_699));
        assert!(step(&mut g, 103_700));
    }
}
