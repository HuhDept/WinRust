//! topbar: the work area and how windows fit around the bar.
//! (split out of main.rs; shares its items through `super::*`).

use super::*;

thread_local! {
    static PLACING: Cell<bool> = const { Cell::new(false) };
    static REPLACE_PENDING: Cell<bool> = const { Cell::new(false) };
    pub(super) static BAR_WORK: Cell<(i32, i32, i32, i32)> = const { Cell::new((-1, -1, -1, -1)) }; // last work area reserved by place()
    pub(super) static BAR_OWN_WORK: Cell<(i32, i32, i32, i32)> = const { Cell::new((-1, -1, -1, -1)) }; // same, with only WinRust panel strips
    pub(super) static BAR_ICON_WORK: Cell<(i32, i32, i32, i32)> = const { Cell::new((-1, -1, -1, -1)) }; // effective desktop icon work area
    pub(super) static BAR_SCREEN: Cell<[i32; 4]> = const { Cell::new([0, 0, 0, 0]) }; // bar monitor when BAR_WORK was computed
    pub(super) static LAST_APPBAR: Cell<(u32, i32, i32, i32, i32)> = const { Cell::new((u32::MAX, 0, 0, 0, 0)) }; // last (edge, rect) sent via ABM_SETPOS
    pub(super) static LEGACY_ACTIVE: Cell<bool> = const { Cell::new(false) }; // true after a non-zero legacy AppBar reservation
    pub(super) static DISPLAY_AT: Cell<u64> = const { Cell::new(0) }; // timestamp of last WM_DISPLAYCHANGE
    pub(super) static DRIFT_GATE: Cell<(u64, u32)> = const { Cell::new((0, 0)) }; // work-area drift correction budget (#312)
}

pub(crate) fn main_bar_hwnd() -> HWND {
    let b = BAR.load(Relaxed);
    (if b != 0 { b } else { OWN_APPBAR.load(Relaxed) }) as HWND
}

pub(crate) fn placing() -> bool { PLACING.get() }

/// Reentry requests one more pass. A second nested change is handed to the work-area timer.
pub(crate) fn run_bounded(running: &Cell<bool>, pending: &Cell<bool>, mut run: impl FnMut(), defer: impl FnOnce()) {
    struct Guard<'a>(&'a Cell<bool>);
    impl Drop for Guard<'_> {
        fn drop(&mut self) { self.0.set(false); }
    }
    if running.replace(true) {
        pending.set(true);
        return;
    }
    let guard = Guard(running);
    run();
    if pending.replace(false) { run(); }
    drop(guard);
    if pending.replace(false) { defer(); }
}

pub(super) unsafe fn place(hwnd: HWND) {
    if hwnd.is_null() || CLOSING.load(Relaxed) { return; }
    if second::syncing() && !placing() {
        schedule::schedule_deferred_place(hwnd);
        return;
    }
    PLACING.with(|busy| REPLACE_PENDING.with(|pending| {
        run_bounded(busy, pending, || place_once(hwnd), || schedule::schedule_deferred_place(hwnd));
    }));
}

unsafe fn place_once(hwnd: HWND) {
    if CLOSING.load(Relaxed) { return; }
    apply_opacity(hwnd);
    let mon @ [_, my, _, mb] = barmon::rect();
    reservation::negotiate_main(hwnd, mon);
    let (x, w) = bar_x_w();
    let dwm = dock_corner(hwnd);
    mac_glass(hwnd);
    liquid::aside(hwnd, mac_dock());
    dock_region(hwnd, w, bar_h(), dwm);
    if vert() {
        SetWindowPos(hwnd, HWND_TOPMOST, bar_x(), my, bar_h(), mb - my, SWP_NOACTIVATE | SWP_NOZORDER);
    } else {
        // SWP_NOZORDER avoids raising the bar over fullscreen games on display changes.
        SetWindowPos(hwnd, HWND_TOPMOST, x, bar_y(), w, bar_h(), SWP_NOACTIVATE | SWP_NOZORDER);
    }
    InvalidateRect(hwnd, null(), 0);
    second::sync_from_place(hwnd, mon);
}

pub(crate) unsafe fn on_display_reset(hwnd: HWND) {
    explorer_appbar::clear_cache();
    reservation::clear_negotiation();
    fly::close_now();
    liquid::refresh(hwnd);
    reset_drift_gate();
    DISPLAY_AT.set(now_ms());
    barmon::apply();
}

pub(crate) unsafe fn destroy_appbar(hwnd: HWND) {
    reservation::clear_negotiation();
    let mon = BAR_SCREEN.get();
    let main = reservation::remove_appbar(hwnd);
    let work = tray::appbar::on_bar_destroy(mon);
    let extras = second::release(mon);
    if mon[0] < mon[2] && !explorer_owns_work(main && extras && spi::active(mon).is_none(), mon, work) {
        spi::set_work_area_on(mon, work_rect(work));
    }
    spi::relinquish(mon);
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

/// Clears cached legacy `SHAppBarMessage` state.
pub(crate) fn reset_legacy_appbar() {
    LEGACY_ACTIVE.set(false);
    LAST_APPBAR.set((u32::MAX, 0, 0, 0, 0));
}

/// Clears direct Explorer slots and cached legacy reservation when the watched Explorer exits.
pub(crate) fn on_explorer_gone(gone_pid: u32) {
    reservation::clear_negotiation();
    explorer_appbar::on_explorer_gone(gone_pid);
    reset_legacy_appbar();
}

/// The macOS style's frosted glass and hairline border on a bar or panel window, or neither in the other styles.
pub(crate) unsafe fn mac_glass(hwnd: HWND) {
    if mac() {
        let square: i32 = 1;
        DwmSetWindowAttribute(hwnd, 33, &square as *const i32 as _, 4);
        liquid::adopt(hwnd);
        if liquid::enabled() { liquid::warm(); } else { liquid::sync_gpu(); }
    } else if !GetPropW(hwnd, wide("liquid").as_ptr()).is_null() {
        liquid::release(hwnd);
        settings::apply_opacity(hwnd);
    }
    i18n::style::set_glass(hwnd, 0, None);
    let color = if mac() { 0xFFFF_FFFEu32 } else { 0xFFFF_FFFFu32 }; // DWMWA_COLOR_NONE / DEFAULT
    DwmSetWindowAttribute(hwnd, 34, &color as *const u32 as _, 4);
}

/// Rejects out-of-range `ABM_QUERYPOS` offsets so a stale AppBar cannot shrink the work area (#106).
pub(super) fn sane_edge(offset: i32, size: i32) -> i32 {
    if (0..=size / 4).contains(&offset) { offset } else { 0 }
}

pub(super) fn work_rect([left, top, right, bottom]: [i32; 4]) -> RECT { RECT { left, top, right, bottom } }
pub(crate) fn bounds(r: RECT) -> [i32; 4] { [r.left, r.top, r.right, r.bottom] }

pub(crate) unsafe fn monitor_info(area: [i32; 4]) -> Option<(HMONITOR, MONITORINFO)> {
    let mon = MonitorFromRect(&work_rect(area), MONITOR_DEFAULTTONULL);
    let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..zeroed() };
    (GetMonitorInfoW(mon, &mut mi) != 0 && bounds(mi.rcMonitor) == area).then_some((mon, mi))
}

pub(crate) unsafe fn refit(mon: HMONITOR, mi: MONITORINFO, want: RECT, first: bool) {
    let cur = mi.rcWork;
    let refit_all = DISPLAY_AT.get() != 0 && now_ms().saturating_sub(DISPLAY_AT.get()) < 2500;
    if first || bounds(cur) != bounds(want) || refit_all {
        let wf = WorkFit { mon, screen: mi.rcMonitor, old: cur, want, refit_all };
        EnumWindows(Some(fit_maximized), &wf as *const WorkFit as isize);
    }
}

fn cached_work((left, top, right, bottom): (i32, i32, i32, i32)) -> Option<RECT> {
    (left < right && top < bottom).then_some(RECT { left, top, right, bottom })
}

fn publish_work(mon: [i32; 4], own: [i32; 4], eff: [i32; 4], fit: [i32; 4]) {
    BAR_SCREEN.set(mon);
    BAR_OWN_WORK.set(own.into());
    BAR_WORK.set(eff.into());
    BAR_ICON_WORK.set(fit.into());
}

fn main_work_matches(legacy: bool, spi_pending: bool, want: [i32; 4], cur: [i32; 4], slot_match: impl FnOnce() -> bool) -> bool {
    if legacy || spi_pending { cur == want } else { slot_match() }
}

pub(crate) unsafe fn main_spi_drifted() -> bool {
    let mon = BAR_SCREEN.get();
    if appbar_spi_pending_due(mon, now_ms()) { return true; }
    if !main_spi_active() && !LEGACY_ACTIVE.get() { return false; }
    let Some(want) = cached_work(BAR_WORK.get()) else { return false };
    monitor_info(mon).is_some_and(|(_, mi)| {
        !main_work_matches(LEGACY_ACTIVE.get(), main_spi_active(), bounds(want), bounds(mi.rcWork), || true)
    })
}

pub(crate) fn main_spi_active() -> bool { spi::active(BAR_SCREEN.get()).is_some() }

unsafe fn main_drifted() -> bool {
    let screen = BAR_SCREEN.get();
    if screen != barmon::rect() { return true; }
    let hwnd = main_bar_hwnd();
    let Some(neg) = valid_main_negotiation(hwnd, screen) else { return true };
    let bar = neg.reservation();
    if main_spi_active() || !bar.direct || bar.strip == 0 { return false; }
    let own = workarea::work_edge(screen, bar.depth(screen), bar.edge);
    monitor_info(screen).is_some_and(|(_, mi)| !explorer_appbar::strip_intact(screen, own, bounds(mi.rcWork)))
}

unsafe fn work_area_drifted_now() -> bool {
    if CLOSING.load(Relaxed) { return false; }
    crate::tray::ensure_watched(main_bar_hwnd());
    taskbar::explorer_changed() || main_drifted() || main_spi_drifted() || second::inspect_drift().any()
        || explorer_appbar::needs_recovery() || has_due_appbar_spi_pending(now_ms())
}

unsafe fn main_pos_changed(hwnd: HWND) -> explorer_appbar::ProbeResult {
    let strip = reservation::main_strip();
    if strip <= 0 { return explorer_appbar::ProbeResult::Unchanged; }
    explorer_appbar::query_changed(hwnd, CALLBACK, barmon::rect(), reservation::main_edge(), strip)
}

/// Checks for live work-area drift and also probes deferred checks left pending for the 1 s fallback.
pub(super) unsafe fn work_area_drifted() -> bool {
    if CLOSING.load(Relaxed) || placing() || second::syncing() { return false; }
    let drifted = work_area_drifted_now();
    let probed = schedule::probe_fallback_pending();
    drifted || probed
}

unsafe fn fix_work_area_drift_inner(hwnd: HWND, dirty_secondary: &[isize], force_main_place: bool, force_sync: bool) -> bool {
    if CLOSING.load(Relaxed) { return false; }
    spi::retry_pending_appbar_spi();
    let restart = taskbar::explorer_changed();
    if restart { appbar_new(hwnd); hide_taskbar(); }
    let (ver_pri, ver_sec, sync) = schedule::take_verified_fallback().unwrap_or_default();
    let mut merged = dirty_secondary.to_vec();
    for h in ver_sec {
        if !merged.contains(&h) { merged.push(h); }
    }
    if force_main_place || restart || explorer_appbar::hwnd_needs_recovery(hwnd) || ver_pri || main_drifted() {
        explorer_appbar::invalidate_pos(hwnd);
        place(hwnd);
        true
    } else {
        if sync || force_sync { second::sync(); } else { second::repair_work_areas(&merged); }
        false
    }
}

/// Re-place the main bar only when needed, otherwise repair the affected monitor strips.
pub(super) unsafe fn fix_work_area_drift(hwnd: HWND) { let _ = fix_work_area_drift_inner(hwnd, &[], false, false); }

/// Allows a burst of three drift corrections, then backs off (3 s, 10 s, 30 s, 60 s) (#312, #3446).
pub(super) fn drift_gate((last, n): (u64, u32), now: u64) -> ((u64, u32), bool) {
    let elapsed = now.saturating_sub(last);
    if n == 0 || elapsed > 60_000 { return ((now, 1), true); }
    if n < 3 { return ((now, n + 1), true); }
    let wait = match n { 3 => 3_000, 4 => 10_000, 5 => 30_000, _ => 60_000 };
    if elapsed >= wait { ((now, n.saturating_add(1).min(6)), true) } else { ((last, n), false) }
}

pub(super) unsafe fn may_fix_drift() -> bool {
    let (next, ok) = drift_gate(DRIFT_GATE.get(), now_ms());
    DRIFT_GATE.set(next);
    ok
}

pub(super) fn reset_drift_gate() { DRIFT_GATE.set((0, 0)); }

pub(super) unsafe fn note_work_area_healthy() {
    let (last, n) = DRIFT_GATE.get();
    if n > 0 && now_ms().saturating_sub(last) >= 10_000 { DRIFT_GATE.set((0, 0)); }
}

pub(crate) mod explorer_appbar;
mod reservation;
mod schedule;
mod spi;
mod fit;
mod unlock;

pub(crate) use reservation::{MainNegotiation, Reservation, commit_main_monitor, direct_release_refit_target, effective_icon_work, explorer_owns_work,
    has_top_reservation, intersect_work, primary_icon_work, valid_main_negotiation};
pub(crate) use spi::{appbar_spi_pending_due, clear_appbar_spi_pending, apply_appbar_work, secondary_strip_covered, set_work_area, set_work_area_on};
use spi::has_due_appbar_spi_pending;
#[cfg(test)]
use spi::{MonitorEnum, record_appbar_spi_failure, set_work_area_with, should_drop_pending_monitor};
pub(crate) use schedule::{WORK_AREA_TIMER, schedule_deferred_sync, cancel_work_area_check, on_work_area_timer, schedule_primary_pos_check, schedule_secondary_pos_check, schedule_work_area_check};
use fit::fit_maximized;
pub(crate) use unlock::{UNLOCK_TIMER, listen_unlock, session_changed, unlock_look};
pub(crate) use fit::{clamp_rect, fit_normal, fit_restored, keep_maximized_clear_of_bar, workspace};
#[cfg(test)]
pub(crate) use fit::{frame_overhang, maximized_rect, trim_reserved_edges};

fn bar_needs_rgn(dock: bool, mac: bool, square: bool, dwm: bool) -> bool { dock && !mac && !square && !dwm }

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn negative_monitor_coordinates_are_not_an_empty_reservation() {
        assert!(cached_work((-1920, 40, 0, 1080)).is_some());
        assert!(cached_work((-1, -1, -1, -1)).is_none());
        assert!(!bar_needs_rgn(true, true, false, false));
        assert!(bar_needs_rgn(true, false, false, false));
        assert!(!bar_needs_rgn(true, false, false, true));
    }

    #[test]
    fn drift_gate_recovers_after_burst_and_backs_off_on_sustained_fight() {
        let mut g = (0, 0);
        let step = |g: &mut (u64, u32), t: u64| { let (next, ok) = drift_gate(*g, t); *g = next; ok };
        assert_eq!([100, 400, 700, 900].map(|t| step(&mut g, t)), [true, true, true, false]);
        assert!(!step(&mut g, 3_699));
        assert!(step(&mut g, 3_700));
        assert!(!step(&mut g, 13_699));
        assert!(step(&mut g, 13_700));
        assert!(!step(&mut g, 43_699));
        assert!(step(&mut g, 43_700));
        assert!(!step(&mut g, 103_699));
        assert!(step(&mut g, 103_700));
    }

    #[test]
    fn icon_work_keeps_same_edge_intersection_and_skips_missing_release_refit() {
        let bar_work = [0, 48, 1920, 1080];
        let live_work = [0, 88, 1920, 1080];
        let fit = reservation::intersect_work(live_work, bar_work);
        assert_eq!(fit, live_work);
        assert_eq!(effective_icon_work(bar_work, Some(fit), Some(live_work), true), [0, 88, 1920, 1080]);
        assert_eq!(effective_icon_work(bar_work, Some(fit), Some(bar_work), true), [0, 48, 1920, 1080]);
        assert_eq!(effective_icon_work(bar_work, Some(fit), None, true), [0, 88, 1920, 1080]);
        assert_eq!(effective_icon_work(bar_work, None, Some(live_work), true), [0, 88, 1920, 1080]);
        assert_eq!(effective_icon_work(bar_work, Some(fit), Some([0, 0, 1920, 1040]), false), [0, 0, 1920, 1040]);
        assert_eq!(reservation::direct_release_refit_target(Some([0, 0, 1920, 1040])), Some([0, 0, 1920, 1040]));
        assert_eq!(reservation::direct_release_refit_target(None), None);
    }

    #[test]
    fn appbar_spi_pending_forces_exact_match_bounds_writes_and_keeps_query_failures() {
        let mon = [0, 0, 1920, 1080];
        let m2 = [1920, 0, 3840, 1080];
        let own = [0, 0, 1920, 1032];
        let stale = [0, 0, 1920, 992];

        // Without pending SPI failure, direct slots allow same-edge stacking and Released pass-through.
        clear_appbar_spi_pending(mon);
        clear_appbar_spi_pending(m2);
        assert!(main_work_matches(false, appbar_spi_pending_due(mon, 1_000), own, stale, || {
            explorer_appbar::test_matches_slot(true, mon, own, own, stale)
        }));
        assert!(main_work_matches(false, appbar_spi_pending_due(mon, 1_000), mon, stale, || {
            explorer_appbar::test_matches_slot(false, mon, mon, mon, stale)
        }));
        assert!(second::bar_work_matches_state(appbar_spi_pending_due(mon, 1_000), mon, stale, || {
            explorer_appbar::test_matches_slot(false, mon, mon, mon, stale)
        }));

        // First SPI failure at t=2000 records pending; same-tick callers (prune_dead->tick, place->sync, dirty|recover) write 0 extra times.
        let mut writes = 0u32;
        assert_eq!(set_work_area_with(mon, stale, own, 2_000, false, || { writes += 1; false }), (false, false));
        assert_eq!(writes, 1);
        assert!(!appbar_spi_pending_due(mon, 2_001));
        assert!(!has_due_appbar_spi_pending(2_001));
        assert_eq!(set_work_area_with(mon, stale, own, 2_002, false, || { writes += 1; false }), (false, false));
        assert_eq!(set_work_area_with(mon, stale, own, 2_499, false, || { writes += 1; false }), (false, false));
        assert_eq!(writes, 1, "same-target cooldown must suppress duplicate SPI writes within one tick");
        // Recording another failure while cooling down must not slide the deadline forward.
        record_appbar_spi_failure(mon, own, 2_499);
        assert!(appbar_spi_pending_due(mon, 2_500));
        assert!(has_due_appbar_spi_pending(2_500));

        // Once due, both main (Positioned/Released) and secondary (s==0, no SPI_ACTIVE) must mismatch stale rect.
        assert!(!main_work_matches(false, appbar_spi_pending_due(mon, 3_000), own, stale, || {
            explorer_appbar::test_matches_slot(true, mon, own, own, stale)
        }));
        assert!(!main_work_matches(false, appbar_spi_pending_due(mon, 3_000), mon, stale, || {
            explorer_appbar::test_matches_slot(false, mon, mon, mon, stale)
        }));
        assert!(!second::bar_work_matches_state(appbar_spi_pending_due(mon, 3_000), mon, stale, || {
            explorer_appbar::test_matches_slot(false, mon, mon, mon, stale)
        }));

        // Shutdown (closing=true) or a different target rect bypasses cooldown immediately.
        assert_eq!(set_work_area_with(mon, stale, [0, 48, 1920, 1080], 2_010, false, || { writes += 1; false }), (false, false));
        assert_eq!(writes, 2);
        assert_eq!(set_work_area_with(mon, stale, [0, 48, 1920, 1080], 2_011, true, || { writes += 1; true }), (true, true));
        assert_eq!(writes, 3);
        assert!(!has_due_appbar_spi_pending(10_000));

        // Unplug detection drops only when enumeration succeeds completely and excludes the monitor; partial or failed enumeration keeps pending.
        let mut both = MonitorEnum::new();
        assert!(both.push(Some(mon)));
        assert!(both.push(Some(m2)));
        assert!(!should_drop_pending_monitor(mon, both.finish(true).as_deref()));

        let mut partial_m1_failed = MonitorEnum::new();
        assert!(!partial_m1_failed.push(None));
        assert!(partial_m1_failed.push(Some(m2)));
        assert!(!should_drop_pending_monitor(mon, partial_m1_failed.finish(true).as_deref()));

        let mut partial_second_failed = MonitorEnum::new();
        assert!(partial_second_failed.push(Some(m2)));
        assert!(!partial_second_failed.push(None));
        assert!(!should_drop_pending_monitor(mon, partial_second_failed.finish(true).as_deref()));

        let mut enum_failed = MonitorEnum::new();
        assert!(enum_failed.push(Some(m2)));
        assert!(!should_drop_pending_monitor(mon, enum_failed.finish(false).as_deref()));

        assert!(!should_drop_pending_monitor(m2, MonitorEnum::new().finish(true).as_deref()));

        let mut unplugged = MonitorEnum::new();
        assert!(unplugged.push(Some(mon)));
        assert!(should_drop_pending_monitor(m2, unplugged.finish(true).as_deref()));

        // Successful retry at t=3000 clears pending and restores normal matching.
        assert_eq!(set_work_area_with(mon, stale, own, 2_000, false, || { writes += 1; false }), (false, false));
        assert_eq!(set_work_area_with(mon, stale, own, 3_000, false, || { writes += 1; true }), (true, true));
        assert_eq!(writes, 5);
        assert!(!has_due_appbar_spi_pending(10_000));
        assert!(main_work_matches(false, appbar_spi_pending_due(mon, 3_000), own, own, || {
            explorer_appbar::test_matches_slot(true, mon, own, own, own)
        }));
    }
}
