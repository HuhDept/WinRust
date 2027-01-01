//! Secondary bar work-area reservation, drift detection, repair, and per-monitor release.

use super::*;
use super::monitors::{free_work_areas, guarded_sync, monitors, per_monitor, real_bar, strip, sync_windows};
#[cfg(test)]
use super::lifecycle::{destroy_confirmed_direct, should_restore_secondary_monitor};
use placement::explorer_appbar as appbar;
use std::collections::HashSet;

thread_local! {
    // Approved per-monitor work area excluding only WinRust's secondary bar strip.
    static OWN_WORK: RefCell<HashMap<[i32; 4], [i32; 4]>> = RefCell::new(HashMap::new());
    // Monitors currently owned by (or awaiting release restore via) local SPI_SETWORKAREA.
    // Intentionally NOT cleared on Explorer restart (`on_explorer_gone`).
    static SPI_ACTIVE: RefCell<HashSet<[i32; 4]>> = RefCell::new(HashSet::new());
}

fn expected_own(m: [i32; 4], fallback: [i32; 4]) -> [i32; 4] {
    OWN_WORK.with_borrow(|map| map.get(&m).copied()).unwrap_or(fallback)
}

fn spi_active(m: [i32; 4]) -> bool { SPI_ACTIVE.with_borrow(|s| s.contains(&m)) }
fn mark_spi_active(m: [i32; 4]) { SPI_ACTIVE.with_borrow_mut(|s| { s.insert(m); }); }
fn clear_spi_active(m: [i32; 4]) { SPI_ACTIVE.with_borrow_mut(|s| { s.remove(&m); }); }

fn record_appbar_work(m: [i32; 4], own: [i32; 4], eff: [i32; 4], ok: bool, direct: impl FnOnce() -> bool) {
    if ok && own == eff && direct() {
        clear_spi_active(m);
    } else {
        mark_spi_active(m);
    }
}

pub(crate) unsafe fn on_appbar_work_applied(m: [i32; 4], own: [i32; 4], eff: [i32; 4], ok: bool) {
    let Some((w, _)) = bars().into_iter().find(|&(w, mon)| mon == m && !is_extra(w)) else { return };
    record_appbar_work(m, own, eff, ok, || per_monitor(|| {
        let edge = current_edge();
        appbar::direct_ready(w, m, edge, strip(m, real_bar(m), edge))
    }));
}

pub(super) fn forget_monitor(m: [i32; 4]) -> bool {
    OWN_WORK.with_borrow_mut(|map| map.remove(&m));
    SPI_ACTIVE.with_borrow_mut(|s| s.remove(&m))
}

/// Requires exact `cur == want` whenever `SPI_ACTIVE` holds responsibility for the monitor.
pub(crate) fn bar_work_matches_state(spi: bool, want: [i32; 4], cur: [i32; 4], slot_match: impl FnOnce() -> bool) -> bool {
    if spi { cur == want } else { slot_match() }
}

pub(super) fn should_repair_secondary_bar(drifted: bool, dirty: bool, recover: bool) -> bool {
    drifted || dirty || recover
}

/// Returns whether `SPI_ACTIVE` must remain set after a reservation or release attempt.
pub(super) fn secondary_spi_after_release(s: i32, spi_ok: bool) -> bool { s > 0 || !spi_ok }

/// Target rect for secondary desktop-icon/window refit after direct Explorer takeover or release.
pub(super) fn secondary_refit_target(s: i32, own: [i32; 4], live_rc: Option<[i32; 4]>) -> Option<[i32; 4]> {
    if s > 0 {
        Some(live_rc.map_or(own, |cur| placement::intersect_work(cur, own)))
    } else {
        placement::direct_release_refit_target(live_rc)
    }
}

/// Reserves (or releases when `s == 0`) a secondary bar's strip on `m`, direct with Explorer by default.
pub(super) unsafe fn reserve_bar(w: HWND, m: [i32; 4], s: i32, edge: workarea::Edge) {
    let before = placement::monitor_info(m);
    let had_spi = spi_active(m);
    let (own, handled) = if s > 0 {
        match appbar::sync_bar(w, CALLBACK, m, edge, s) {
            Some(rc) => (appbar::work_excluding_bar(m, edge, rc), true),
            None => {
                appbar::invalidate_for_fallback(w);
                (work_edge(m, s, edge), false)
            }
        }
    } else {
        appbar::release_bar(w);
        (m, appbar::has_live_tray() && appbar::hwnd_release_status(w) != appbar::HwndRelease::PendingOrActive)
    };
    OWN_WORK.with_borrow_mut(|map| { map.insert(m, own); });
    let eff = tray::appbar::work_for(m, own);
    let live_rc = placement::monitor_info(m).map(|(_, mi)| placement::bounds(mi.rcWork));
    let covered = live_rc.is_some_and(|cur| placement::secondary_strip_covered(m, own, cur, had_spi && s == 0));
    if placement::explorer_owns_work(handled, own, eff) && covered {
        clear_spi_active(m);
        placement::clear_appbar_spi_pending(m);
        if let Some(fit) = secondary_refit_target(s, own, live_rc) {
            crate::desk_icons::apply(rect(fit));
            if let Some((hmon, mi)) = before {
                placement::refit(hmon, mi, rect(fit), false);
            }
        }
    } else {
        let ok = placement::set_work_area_on(m, rect(eff));
        let released = !secondary_spi_after_release(s, ok) && appbar::hwnd_release_status(w) != appbar::HwndRelease::PendingOrActive;
        record_appbar_work(m, own, eff, ok, || handled || released);
    }
}

unsafe fn bar_work_matches(w: HWND, m: [i32; 4], own: [i32; 4], want: [i32; 4], cur: [i32; 4]) -> bool {
    bar_work_matches_state(spi_active(m) || placement::appbar_spi_pending_due(m, crate::now_ms()), want, cur, || {
        if own == m && want == m && appbar::has_live_tray() {
            appbar::hwnd_release_status(w) != appbar::HwndRelease::PendingOrActive
        } else {
            appbar::work_matches_hwnd(w, m, own, want, cur)
        }
    })
}

/// Splits `dirty` secondary bar HWNDs into `(changed, deferred)` according to Explorer `ABM_QUERYPOS`.
pub(crate) unsafe fn probe_bars(dirty: &[isize]) -> (Vec<isize>, Vec<isize>) {
    if dirty.is_empty() { return (Vec::new(), Vec::new()); }
    per_monitor(|| {
        let edge = current_edge();
        let live = bars();
        let mut changed = Vec::new();
        let mut deferred = Vec::new();
        for &h in dirty {
            let Some((w, m)) = live.iter().copied().find(|&(w, _)| w as isize == h) else { continue };
            let (edge, s) = if let Some(panel) = extra_of(w) {
                (panel.edge, extra::extra_strip(panel.edge))
            } else {
                (edge, strip(m, real_bar(m), edge))
            };
            if s <= 0 { continue; }
            match appbar::query_changed(w, CALLBACK, m, edge, s) {
                appbar::ProbeResult::Changed => changed.push(h),
                appbar::ProbeResult::Deferred => deferred.push(h),
                appbar::ProbeResult::Unchanged => {}
            }
        }
        (changed, deferred)
    })
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct SecondDrift {
    pub(crate) topology_changed: bool,
    pub(crate) dirty_extra: Vec<isize>,
    pub(crate) dirty_second: Vec<isize>,
    pub(crate) free_monitors_drifted: bool,
}

impl SecondDrift {
    pub(crate) fn any(&self) -> bool {
        self.topology_changed || !self.dirty_extra.is_empty() || !self.dirty_second.is_empty() || self.free_monitors_drifted
    }

    fn mark(&mut self, w: isize, panel: bool) {
        let list = if panel { &mut self.dirty_extra } else { &mut self.dirty_second };
        if !list.contains(&w) { list.push(w); }
    }
}

fn free_drift(m: [i32; 4], current: [i32; 4], barred: &[[i32; 4]], taskbars: &[[i32; 4]]) -> bool {
    workarea::free_monitor(m, barred, taskbars) && workarea::pairs_drifted(Some((tray::appbar::work_for(m, m), current)), &[])
}

unsafe fn extra_drift(w: HWND, m: [i32; 4], edge: workarea::Edge, current: Option<[i32; 4]>) -> bool {
    if appbar::hwnd_needs_recovery(w) { return true; }
    let s = extra::extra_strip(edge);
    if placement::main_spi_active() || s == 0 { return false; }
    let Some(rc) = appbar::positioned_rect(w, m, edge) else { return true };
    let own = appbar::work_excluding_bar(m, edge, rc);
    current.is_some_and(|cur| !appbar::strip_intact(m, own, cur))
}

/// Inspect panels even on a single display. SPI drift on their shared monitor is repaired once.
pub(crate) unsafe fn inspect_drift() -> SecondDrift {
    per_monitor(|| {
        let mut drift = SecondDrift::default();
        let main = crate::barmon::rect();
        let live = bars();
        let edge = current_edge();
        let panels = crate::panels::active(edge);
        let current = placement::monitor_info(main).map(|(_, mi)| placement::bounds(mi.rcWork));
        for &(w, m) in &live {
            if let Some(p) = extra_of(w) && extra_drift(w, m, p.edge, current) {
                drift.mark(w as isize, true);
            }
        }
        let all = monitors();
        let list = hidden();
        let on = enabled();
        let barred: Vec<_> = all.iter().filter(|(.., d)| on && !hidden_display(&list, d)).map(|&(m, ..)| m).collect();
        drift.topology_changed = lifecycle::topology_changed(main, &barred, &panels, now_ms());
        let taskbars = taskbar_monitors();
        for (m, cur, _) in all {
            if !barred.contains(&m) {
                drift.free_monitors_drifted |= free_drift(m, cur, &barred, &taskbars);
                continue;
            }
            let Some(&(w, _)) = live.iter().find(|&&(w, b)| b == m && !is_extra(w)) else { continue };
            let own = expected_own(m, work_edge(m, strip(m, real_bar(m), edge), edge));
            let want = tray::appbar::work_for(m, own);
            if should_repair_secondary_bar(!bar_work_matches(w, m, own, want, cur),
                placement::appbar_spi_pending_due(m, now_ms()), appbar::hwnd_needs_recovery(w)) {
                drift.mark(w as isize, false);
            }
        }
        drift
    })
}

pub(super) unsafe fn repair_free(barred: &[[i32; 4]]) {
    for (m, current) in free_work_areas(barred) {
        let want = tray::appbar::work_for(m, m);
        if current != want { placement::set_work_area_on(m, rect(want)); }
    }
}

pub(crate) unsafe fn repair_work_areas(dirty: &[isize]) {
    guarded_sync(placement::main_bar_hwnd(), crate::barmon::rect(), Some(dirty));
}

pub(super) unsafe fn repair(hwnd: HWND, main: [i32; 4], neg: placement::MainNegotiation, dirty: &[isize]) -> bool {
    let mut drift = inspect_drift();
    if drift.topology_changed { return sync_windows(hwnd, main, neg); }
    let live = bars();
    for &(w, _) in &live {
        if dirty.contains(&(w as isize)) { drift.mark(w as isize, is_extra(w)); }
    }
    let edge = current_edge();
    if !drift.dirty_extra.is_empty() || placement::main_spi_drifted() {
        let panels = crate::panels::active(edge);
        if !extra::commit(hwnd, main, neg, &panels, Some(&drift.dirty_extra), false) { return false; }
    }
    for (w, m) in live {
        if !drift.dirty_second.contains(&(w as isize)) { continue; }
        if dirty.contains(&(w as isize)) || !spi_active(m) { appbar::invalidate_pos(w); }
        reserve_bar(w, m, strip(m, real_bar(m), edge), edge);
    }
    if drift.free_monitors_drifted { repair_free(&barred_monitors()); }
    true
}

/// The approved work area reserved by a secondary bar alone (before third-party AppBars), if `m` has one.
pub(crate) unsafe fn own_work_area(m: [i32; 4]) -> Option<[i32; 4]> {
    per_monitor(|| {
        if !bars().iter().any(|b| b.1 == m && !is_extra(b.0)) { return None; }
        let edge = current_edge();
        let s = strip(m, real_bar(m), edge);
        if s == 0 { return None; }
        Some(expected_own(m, work_edge(m, s, edge)))
    })
}

/// The effective work area reserved on monitor `m` (secondary bar + any third-party AppBars), if smaller than `m`.
pub(crate) unsafe fn reserved_work_area(m: [i32; 4]) -> Option<[i32; 4]> {
    let w = tray::appbar::work_for(m, own_work_area(m).unwrap_or(m));
    (w != m).then_some(w)
}

pub(crate) unsafe fn has_top_bar_on(m: [i32; 4]) -> bool {
    current_edge() == workarea::Edge::Top && own_work_area(m).is_some_and(|own| own[1] > m[1])
}

pub(crate) unsafe fn primary_icon_work(m: [i32; 4]) -> RECT {
    let own = own_work_area(m);
    let eff = tray::appbar::work_for(m, own.unwrap_or(m));
    let live = placement::monitor_info(m).map(|(_, mi)| placement::bounds(mi.rcWork));
    rect(placement::effective_icon_work(eff, None, live, own.is_some()))
}

/// Also for `--restore`: a killed bar's strips are still reserved (independent of `SLOTS`).
pub(crate) unsafe fn restore_work_areas() {
    per_monitor(|| repair_free(&[]));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn third_party_exit_releases_only_the_successfully_restored_direct_monitor() {
        let side = [1920, 0, 3840, 1080];
        let other = [-1920, 0, 0, 1080];
        let own = [1920, 0, 3840, 1032];
        let stacked = [1920, 40, 3840, 1032];
        mark_spi_active(other);
        record_appbar_work(side, own, stacked, true, || true);
        assert!(spi_active(side));
        record_appbar_work(side, own, own, false, || true);
        assert!(spi_active(side));
        record_appbar_work(side, own, own, true, || false);
        assert!(spi_active(side));
        record_appbar_work(side, own, own, true, || true);
        assert!(!spi_active(side));
        assert!(spi_active(other));
        clear_spi_active(other);
    }

    #[test]
    fn secondary_approved_rect_overrides_requested_fallback() {
        let m2 = [1920, 0, 3840, 1080];
        let fallback = [1920, 0, 3840, 1032];
        let approved = [1920, 0, 3840, 992];
        OWN_WORK.with_borrow_mut(|map| { map.insert(m2, approved); });
        assert_eq!(expected_own(m2, fallback), approved);
        OWN_WORK.with_borrow_mut(|map| { map.remove(&m2); });
        assert_eq!(expected_own(m2, fallback), fallback);
    }

    #[test]
    fn spi_fallback_after_release_or_edge_change_and_destroy_requires_restore() {
        let m2 = [1920, 0, 3840, 1080];
        let top_want = [1920, 48, 3840, 1080];
        let bottom_stale = [1920, 0, 3840, 1032];

        // SPI_ACTIVE forces exact match so old Released or bottom-edge Positioned cannot mask drift.
        assert!(!bar_work_matches_state(true, m2, bottom_stale, || true));
        assert!(!bar_work_matches_state(true, top_want, m2, || true));
        assert!(bar_work_matches_state(true, top_want, top_want, || false));
        assert!(bar_work_matches_state(false, top_want, bottom_stale, || true));

        // Release keeps SPI_ACTIVE when set_work_area failed, clears only after confirmed true.
        assert!(secondary_spi_after_release(0, false));
        assert!(!secondary_spi_after_release(0, true));
        assert!(secondary_spi_after_release(48, true));

        // Destroying / release_monitor / release after SPI fallback must still restore via SPI even on ABM_REMOVE Ok.
        assert!(!destroy_confirmed_direct(true, true));
        assert!(!destroy_confirmed_direct(false, false));
        assert!(destroy_confirmed_direct(true, false));
        let alive = [m2];
        let m1 = [0, 0, 1920, 1080];
        assert!(should_restore_secondary_monitor(m2, destroy_confirmed_direct(true, true), &alive, m1, &[], m2));

        // Selective repair only touches drifted, dirty, or recoverable monitors.
        assert!(!should_repair_secondary_bar(false, false, false));
        assert!(should_repair_secondary_bar(true, false, false));
        assert!(should_repair_secondary_bar(false, true, false));
        assert!(should_repair_secondary_bar(false, false, true));

        // Secondary SPI_ACTIVE lifecycle helper round-trip.
        mark_spi_active(m2);
        assert!(spi_active(m2));
        clear_spi_active(m2);
        assert!(!spi_active(m2));
    }

    #[test]
    fn secondary_refit_target_uses_intersection_live_release_or_skips_missing() {
        let own = [-1920, 48, 0, 1080];
        let stacked = [-1920, 88, 0, 1080];
        let lost = [-1920, 0, 0, 1080];
        assert_eq!(secondary_refit_target(48, own, Some(stacked)), Some(stacked));
        assert_eq!(secondary_refit_target(48, own, Some(lost)), Some(own));
        assert_eq!(secondary_refit_target(48, own, None), Some(own));
        assert_eq!(secondary_refit_target(0, [-1920, 0, 0, 1080], Some([-1920, 0, 0, 1040])), Some([-1920, 0, 0, 1040]));
        assert_eq!(secondary_refit_target(0, [-1920, 0, 0, 1080], None), None);
    }

    #[test]
    fn free_screen_drift_is_independent_of_main_and_panel_recovery() {
        let m = [-1920, 0, 0, 1080];
        let cur = [-1920, 48, 0, 1080];
        let mut d = SecondDrift { free_monitors_drifted: free_drift(m, cur, &[], &[]), ..Default::default() };
        assert!(d.any());
        assert!(!d.topology_changed && d.dirty_extra.is_empty() && d.dirty_second.is_empty());
        assert!(!free_drift(m, cur, &[m], &[]));
        assert!(!free_drift(m, cur, &[], &[m]));
        assert!(!free_drift(m, m, &[], &[]));
        d.mark(11, true);
        d.mark(11, true);
        d.mark(12, false);
        assert_eq!(d.dirty_extra, [11]);
        assert_eq!(d.dirty_second, [12]);
    }
}
