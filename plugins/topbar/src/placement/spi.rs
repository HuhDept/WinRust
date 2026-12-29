//! Per-monitor SPI work-area writes and retry ownership, independent of Explorer registrations.

use super::*;
use windows_sys::Win32::Graphics::Gdi::EnumDisplayMonitors;

const SPI_RETRY_GAP_MS: u64 = 500;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct MainSpiState {
    pub(crate) mon: [i32; 4],
    pub(crate) last_written: Option<[i32; 4]>,
    pub(crate) failed_want: Option<[i32; 4]>,
}

thread_local! {
    static MAIN_SPI_ACTIVE: Cell<Option<MainSpiState>> = const { Cell::new(None) };
    // Monitors whose local SPI_SETWORKAREA write failed: maps monitor rect -> (last_fail_ms, failed_want).
    // Intentionally NOT cleared on Explorer restart (`on_explorer_gone`).
    static APPBAR_SPI_PENDING: RefCell<std::collections::HashMap<[i32; 4], (u64, [i32; 4])>> = RefCell::new(std::collections::HashMap::new());
}

fn spi_cooling_down(entry: Option<(u64, [i32; 4])>, want: [i32; 4], now: u64, closing: bool) -> bool {
    !closing && entry.is_some_and(|(at, prev)| prev == want && now.saturating_sub(at) < SPI_RETRY_GAP_MS)
}

fn spi_pending_due(entry: Option<(u64, [i32; 4])>, now: u64) -> bool {
    entry.is_some_and(|(at, _)| now.saturating_sub(at) >= SPI_RETRY_GAP_MS)
}

pub(super) struct MonitorEnum {
    mons: Vec<[i32; 4]>,
    complete: bool,
}

impl MonitorEnum {
    pub(super) fn new() -> Self { Self { mons: Vec::new(), complete: true } }
    pub(super) fn push(&mut self, rect: Option<[i32; 4]>) -> bool {
        if let Some(r) = rect { self.mons.push(r); true } else { self.complete = false; false }
    }
    pub(super) fn finish(self, enum_ok: bool) -> Option<Vec<[i32; 4]>> {
        (enum_ok && self.complete && !self.mons.is_empty()).then_some(self.mons)
    }
}

pub(super) unsafe fn attached_monitors_complete() -> Option<Vec<[i32; 4]>> {
    unsafe extern "system" fn each(m: HMONITOR, _: HDC, _: *mut RECT, lp: LPARAM) -> i32 {
        let st = &mut *(lp as *mut MonitorEnum);
        let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..zeroed() };
        i32::from(st.push((GetMonitorInfoW(m, &mut mi) != 0).then(|| bounds(mi.rcMonitor))))
    }
    let mut st = MonitorEnum::new();
    let ok = EnumDisplayMonitors(null_mut(), null(), Some(each), &mut st as *mut _ as LPARAM) != 0;
    st.finish(ok)
}

pub(super) fn should_drop_pending_monitor(mon: [i32; 4], attached: Option<&[[i32; 4]]>) -> bool {
    attached.is_some_and(|list| !list.is_empty() && !list.contains(&mon))
}

pub(super) fn record_appbar_spi_failure(mon: [i32; 4], want: [i32; 4], now: u64) {
    APPBAR_SPI_PENDING.with_borrow_mut(|m| {
        if !spi_cooling_down(m.get(&mon).copied(), want, now, false) { m.insert(mon, (now, want)); }
    });
}

pub(crate) fn clear_appbar_spi_pending(mon: [i32; 4]) {
    APPBAR_SPI_PENDING.with_borrow_mut(|m| { m.remove(&mon); });
}

pub(crate) fn appbar_spi_pending_due(mon: [i32; 4], now: u64) -> bool {
    APPBAR_SPI_PENDING.with_borrow(|m| spi_pending_due(m.get(&mon).copied(), now))
}

pub(super) fn has_due_appbar_spi_pending(now: u64) -> bool {
    APPBAR_SPI_PENDING.with_borrow(|m| m.values().copied().any(|e| spi_pending_due(Some(e), now)))
}

pub(super) fn set_work_area_with(
    mon_rect: [i32; 4],
    cur_work: [i32; 4],
    want: [i32; 4],
    now: u64,
    closing: bool,
    mut write_spi: impl FnMut() -> bool,
) -> (bool, bool) {
    if APPBAR_SPI_PENDING.with_borrow(|m| spi_cooling_down(m.get(&mon_rect).copied(), want, now, closing)) {
        return (false, false);
    }
    let mut wrote = false;
    if cur_work != want {
        if !write_spi() {
            record_appbar_spi_failure(mon_rect, want, now);
            return (false, false);
        }
        wrote = true;
    }
    clear_appbar_spi_pending(mon_rect);
    (true, wrote)
}

pub(super) fn active(mon: [i32; 4]) -> Option<MainSpiState> {
    MAIN_SPI_ACTIVE.get().filter(|s| s.mon == mon)
}

pub(super) fn leave_monitor(mon: [i32; 4]) {
    // A failed restore still belongs to APPBAR_SPI_PENDING after the main HWND has moved.
    if active(mon).is_some() { MAIN_SPI_ACTIVE.set(None); }
}

pub(super) fn relinquish(mon: [i32; 4]) {
    leave_monitor(mon);
    clear_appbar_spi_pending(mon);
}

fn record_main(mon: [i32; 4], want: [i32; 4], ok: bool, wrote: bool, relinquish_on_ok: bool) {
    if ok && relinquish_on_ok {
        relinquish(mon);
        return;
    }
    let previous = active(mon).and_then(|s| s.last_written);
    MAIN_SPI_ACTIVE.set(Some(MainSpiState {
        mon,
        last_written: if ok && wrote { Some(want) } else { previous },
        failed_want: (!ok).then_some(want),
    }));
}

/// An old SPI inset may outlive a successful direct registration on a different edge.
fn old_inset(old: [i32; 4], want: [i32; 4], cur: [i32; 4]) -> bool {
    (0..2).any(|i| (old[i] > want[i] && cur[i] > want[i])
        || (old[i + 2] < want[i + 2] && cur[i + 2] < want[i + 2]))
}

pub(super) fn direct_takeover_ready(
    mon: [i32; 4], own: [i32; 4], eff: [i32; 4], handled: bool, live: Option<[i32; 4]>,
) -> bool {
    let Some(cur) = live else { return false };
    if !explorer_owns_work(handled, own, eff) || !explorer_appbar::strip_intact(mon, own, cur) {
        return false;
    }
    active(mon).is_none_or(|s| {
        (s.failed_want.is_none() || cur == eff)
            && !s.last_written.is_some_and(|old| old_inset(old, eff, cur))
    })
}

/// A stale third-party inset can still cover the entire bar. Never discard its failed
/// cleanup as ordinary Explorer stacking, even during the retry cooldown.
pub(crate) fn secondary_strip_covered(mon: [i32; 4], own: [i32; 4], cur: [i32; 4], restoring: bool) -> bool {
    if restoring || APPBAR_SPI_PENDING.with_borrow(|m| m.contains_key(&mon)) {
        cur == own
    } else {
        explorer_appbar::strip_intact(mon, own, cur)
    }
}

/// A removed panel or a previous monitor owner may need just one cleanup write.
pub(super) fn relinquish_after_commit(mon: [i32; 4], own: [i32; 4], eff: [i32; 4], bars: &[Reservation], live: bool) -> bool {
    let all_direct_now = live && bars.iter().all(|b| b.direct) && explorer_owns_work(true, own, eff);
    (own == mon && eff == mon && !bars.iter().any(|b| b.pending)) || all_direct_now
}

fn work_monitor(want: RECT, info: Option<MONITORINFO>) -> [i32; 4] {
    bounds(info.map_or(want, |mi| mi.rcMonitor))
}

pub(crate) unsafe fn set_work_area(want: RECT) -> bool {
    let hmon = MonitorFromRect(&want, MONITOR_DEFAULTTONEAREST);
    let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..zeroed() };
    let mon = work_monitor(want, (GetMonitorInfoW(hmon, &mut mi) != 0).then_some(mi));
    set_work_area_on(mon, want)
}

pub(crate) unsafe fn set_work_area_on(mon: [i32; 4], want: RECT) -> bool {
    write_on(mon, want, None)
}

pub(super) unsafe fn set_main_work(mon: [i32; 4], want: [i32; 4], relinquish_on_ok: bool) {
    write_on(mon, work_rect(want), Some(relinquish_on_ok));
}

fn checked_monitor(mon: [i32; 4], want: [i32; 4], info: Option<(HMONITOR, MONITORINFO)>, now: u64) -> Option<(HMONITOR, MONITORINFO)> {
    let exact = info.filter(|(_, mi)| bounds(mi.rcMonitor) == mon && want[0] >= mon[0] && want[1] >= mon[1]
        && want[2] <= mon[2] && want[3] <= mon[3] && want[0] < want[2] && want[1] < want[3]);
    if exact.is_none() { record_appbar_spi_failure(mon, want, now); }
    exact
}

unsafe fn write_on(screen: [i32; 4], mut want: RECT, main_release: Option<bool>) -> bool {
    let target = bounds(want);
    let Some((mon, mi)) = checked_monitor(screen, target, monitor_info(screen), now_ms()) else {
        if main_release.is_some() { record_main(screen, target, false, false, false); }
        return false;
    };
    let (ok, wrote) = set_work_area_with(screen, bounds(mi.rcWork), target, now_ms(), CLOSING.load(Relaxed), || {
        // SPIF_SENDCHANGE waits for every top-level window (#94): set quietly and broadcast instead.
        SystemParametersInfoW(SPI_SETWORKAREA, 0, &mut want as *mut _ as *mut _, 0) != 0
    });
    if let Some(relinquish) = main_release { record_main(screen, target, ok, wrote, relinquish); }
    if !ok { return false; }
    if wrote { PostMessageW(HWND_BROADCAST, WM_SETTINGCHANGE, SPI_SETWORKAREA as usize, 0); }
    desk_icons::apply(want);
    refit(mon, mi, want, false);
    true
}

pub(super) fn explorer_screen(mon: [i32; 4], main: [i32; 4], barred: &[[i32; 4]], taskbars: &[[i32; 4]]) -> bool {
    mon != main && !barred.contains(&mon) && taskbars.contains(&mon)
}

pub(super) unsafe fn protected(mon: [i32; 4], main: [i32; 4]) -> bool {
    explorer_screen(mon, main, &second::barred_monitors(), &second::taskbar_monitors())
}

pub(super) unsafe fn retry_pending_appbar_spi() {
    let now = now_ms();
    let pending: Vec<[i32; 4]> = APPBAR_SPI_PENDING.with_borrow(|m| {
        m.iter().filter(|&(_, &e)| spi_pending_due(Some(e), now)).map(|(&mon, _)| mon).collect()
    });
    if pending.is_empty() { return; }
    let attached = attached_monitors_complete();
    let main = barmon::rect();
    let barred = second::barred_monitors();
    let taskbars = second::taskbar_monitors();
    for mon in pending {
        if should_drop_pending_monitor(mon, attached.as_deref()) || explorer_screen(mon, main, &barred, &taskbars) {
            relinquish(mon);
        } else if mon != main && mon != BAR_SCREEN.get() && !second::bars().iter().any(|&(w, m)| m == mon && !second::is_extra(w)) {
            // Active bars retry through their reservation path so a new target supersedes a failed one.
            apply_appbar_work(mon);
        }
    }
}

fn main_direct_ready(
    mon: [i32; 4], hwnd: HWND, edge: workarea::Edge, panels: &[panels::Panel],
    ready: impl Fn(HWND, workarea::Edge, i32) -> bool,
) -> bool {
    !LEGACY_ACTIVE.get() && ready(hwnd, edge, reservation::main_strip()) && second::extras_ready(mon, panels, ready)
}

/// Recompute a monitor after a third-party AppBar changed or exited.
pub(crate) unsafe fn apply_appbar_work(mon: [i32; 4]) {
    if (mon == barmon::rect() || mon == BAR_SCREEN.get()) && (placing() || second::syncing()) {
        schedule::schedule_deferred_sync();
        return;
    }
    let own = own_work_for(mon);
    let eff = tray::appbar::work_for(mon, own);
    if mon == BAR_SCREEN.get() {
        BAR_WORK.set(eff.into());
        BAR_ICON_WORK.set(eff.into());
        let released = |w| explorer_appbar::hwnd_release_status(w) != explorer_appbar::HwndRelease::PendingOrActive;
        let free = own == mon && eff == mon && !LEGACY_ACTIVE.get() && released(main_bar_hwnd())
            && second::bars().into_iter().all(|(w, m)| m != mon || released(w));
        let edge = reservation::main_edge();
        let direct_ready = own == eff && explorer_appbar::has_live_tray()
            && main_direct_ready(mon, main_bar_hwnd(), edge, &panels::active(edge),
                |w, e, strip| explorer_appbar::direct_ready(w, mon, e, strip));
        set_main_work(mon, eff, free || direct_ready);
    } else {
        let ok = set_work_area_on(mon, work_rect(eff));
        second::on_appbar_work_applied(mon, own, eff, ok);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use explorer_appbar::HwndRelease;

    const MON: [i32; 4] = [0, 0, 1920, 1080];
    const TOP: [i32; 4] = [0, 88, 1920, 1080];
    const SIDE: [i32; 4] = [1920, 0, 3840, 1080];

    #[test]
    fn removing_a_fallback_top_panel_returns_the_bottom_strip_to_explorer_only_on_success() {
        use workarea::Edge::{Bottom, Top};
        let bottom = Reservation { edge: Bottom, strip: 48, rc: Some([0, 1032, 1920, 1080]), direct: true, pending: false };
        let top = Reservation { edge: Top, strip: 40, rc: None, direct: false, pending: false };
        let own = [0, 0, 1920, 1032];
        let old = [0, 40, 1920, 1032];
        assert!(!relinquish_after_commit(MON, old, old, &[bottom, top], true));
        record_main(MON, old, true, true, false);
        assert!(!direct_takeover_ready(MON, own, own, true, Some(old)));
        let release = relinquish_after_commit(MON, own, own, &[bottom], true);
        assert!(release);
        assert!(!relinquish_after_commit(MON, own, own, &[bottom], false));
        assert!(!relinquish_after_commit(MON, own, old, &[bottom], true));
        let pending = Reservation::released(Top, false, HwndRelease::PendingOrActive);
        assert!(!relinquish_after_commit(MON, own, own, &[bottom, pending], true));

        let (ok, wrote) = set_work_area_with(MON, old, own, 10, false, || false);
        record_main(MON, own, ok, wrote, release);
        assert_eq!(active(MON), Some(MainSpiState { mon: MON, last_written: Some(old), failed_want: Some(own) }));
        assert!(appbar_spi_pending_due(MON, 510));
        let (ok, wrote) = set_work_area_with(MON, old, own, 510, false, || true);
        assert!(ok && wrote);
        record_main(MON, own, ok, wrote, release);
        assert_eq!(active(MON), None);
        assert!(!appbar_spi_pending_due(MON, 1_010));
    }

    #[test]
    fn third_party_exit_releases_main_spi_only_with_every_expected_bar_ready() {
        use workarea::Edge::{Bottom, Top};
        let main = std::ptr::without_provenance_mut(1);
        let own = [0, 0, 1920, 1032];
        let stacked = [0, 40, 1920, 1032];
        let ready = |w, edge, _| w == main && edge == Bottom;
        let direct = || main_direct_ready(MON, main, Bottom, &[], ready);
        record_main(MON, stacked, true, true, false);
        assert!(!main_direct_ready(MON, main, Bottom, &[panels::Panel::new(Top)], ready));
        LEGACY_ACTIVE.set(true);
        assert!(!direct());
        LEGACY_ACTIVE.set(false);
        let fallback = main_direct_ready(MON, main, Bottom, &[], |_, _, _| false);
        record_main(MON, own, true, true, fallback);
        assert!(active(MON).is_some());
        record_main(MON, stacked, true, true, false);
        record_main(MON, own, false, false, direct());
        assert_eq!(active(MON), Some(MainSpiState { mon: MON, last_written: Some(stacked), failed_want: Some(own) }));
        record_main(MON, own, true, true, direct());
        assert_eq!(active(MON), None);
    }

    #[test]
    fn a_failed_secondary_cleanup_cannot_be_mistaken_for_explorer_stacking() {
        let own = [1920, 0, 3840, 1032];
        let stale = [1920, 40, 3840, 1032];
        assert!(secondary_strip_covered(SIDE, own, stale, false));
        assert!(!set_work_area_with(SIDE, stale, own, 100, false, || false).0);
        assert!(!secondary_strip_covered(SIDE, own, stale, false));
        assert!(secondary_strip_covered(SIDE, own, own, false));
        assert!(appbar_spi_pending_due(SIDE, 600));
        assert!(set_work_area_with(SIDE, stale, own, 600, false, || true).0);
        assert!(secondary_strip_covered(SIDE, own, stale, false));
        assert!(!secondary_strip_covered(SIDE, SIDE, stale, true));
    }

    #[test]
    fn inset_work_uses_the_full_monitor_for_validation_and_retry() {
        let screen = [-1920, 0, 0, 1080];
        let want = work_rect([-1900, 40, 0, 1032]);
        let mi = MONITORINFO { rcMonitor: work_rect(screen), rcWork: want, ..unsafe { zeroed() } };
        let mon = work_monitor(want, Some(mi));
        assert_eq!(mon, screen);
        assert!(checked_monitor(mon, bounds(want), Some((null_mut(), mi)), 0).is_some());
        assert_eq!(work_monitor(mi.rcMonitor, Some(mi)), screen);
        assert_eq!(work_monitor(want, None), bounds(want));
        assert!(!set_work_area_with(mon, screen, bounds(want), 10, false, || false).0);
        assert!(appbar_spi_pending_due(screen, 510));
        assert!(!appbar_spi_pending_due(bounds(want), 510));
        clear_appbar_spi_pending(screen);
    }

    #[test]
    fn floating_main_does_not_block_a_recovered_top_panel_or_hide_third_party_work() {
        record_main(MON, TOP, true, true, false);
        for status in [HwndRelease::NeverRegistered, HwndRelease::ConfirmedReleased] {
            let main = Reservation::released(workarea::Edge::Bottom, false, status);
            assert!(main.direct);
            assert!(direct_takeover_ready(MON, TOP, TOP, main.direct, Some(TOP)));
            assert!(!direct_takeover_ready(MON, TOP, TOP, main.direct, Some(MON)));
            assert!(!direct_takeover_ready(MON, MON, TOP, main.direct, Some(TOP)));
        }
        assert!(!Reservation::released(workarea::Edge::Bottom, true, HwndRelease::ConfirmedReleased).direct);
        assert!(!direct_takeover_ready(MON, TOP, TOP, false, Some(TOP)));
        relinquish(MON);
        assert_eq!(active(MON), None);
    }

    #[test]
    fn a_failed_release_cannot_erase_a_previous_spi_inset_or_claim_takeover_early() {
        record_main(MON, TOP, true, true, false);
        let (ok, wrote) = set_work_area_with(MON, TOP, MON, 100, false, || false);
        record_main(MON, MON, ok, wrote, true);
        assert_eq!(active(MON), Some(MainSpiState { mon: MON, last_written: Some(TOP), failed_want: Some(MON) }));
        assert!(!direct_takeover_ready(MON, MON, MON, true, Some(TOP)));
        assert!(!direct_takeover_ready(MON, MON, MON, true, None));
        assert!(direct_takeover_ready(MON, MON, MON, true, Some(MON)));
        let new = [0, 0, 1920, 1032];
        let stale = [0, 88, 1920, 1032];
        assert!(!direct_takeover_ready(MON, new, new, true, Some(stale)));
        let (ok, wrote) = set_work_area_with(MON, stale, new, 700, false, || true);
        record_main(MON, new, ok, wrote, false);
        assert_eq!(active(MON), Some(MainSpiState { mon: MON, last_written: Some(new), failed_want: None }));
        assert!(direct_takeover_ready(MON, new, new, true, Some(new)));
        assert!(!appbar_spi_pending_due(MON, 900));
        record_main(MON, MON, true, true, true);
        assert_eq!(active(MON), None);
    }

    #[test]
    fn incomplete_monitor_lookup_and_explorer_restart_preserve_only_the_exact_target() {
        let mi = MONITORINFO { rcMonitor: work_rect(SIDE), ..unsafe { zeroed() } };
        assert!(checked_monitor(MON, TOP, Some((null_mut(), mi)), 10).is_none());
        assert!(checked_monitor(MON, TOP, None, 100).is_none());
        record_main(MON, TOP, false, false, false);
        on_explorer_gone(101);
        assert!(appbar_spi_pending_due(MON, 510));
        assert!(!appbar_spi_pending_due(SIDE, 510));
        assert_eq!(active(MON).unwrap().failed_want, Some(TOP));
        assert!(!direct_takeover_ready(MON, TOP, TOP, true, Some([0, 100, 1920, 1080])));
        assert!(direct_takeover_ready(MON, TOP, TOP, true, Some(TOP)));
        relinquish(MON);
        assert_eq!(active(MON), None);
        assert!(!appbar_spi_pending_due(MON, 1_000));
    }

    #[test]
    fn old_monitor_and_pending_retry_obey_the_same_explorer_ownership_rule() {
        assert!(explorer_screen(SIDE, MON, &[], &[SIDE]));
        assert!(!explorer_screen(SIDE, MON, &[SIDE], &[SIDE]));
        assert!(!explorer_screen(SIDE, SIDE, &[], &[SIDE]));
        assert!(!explorer_screen(SIDE, MON, &[], &[]));
        assert!(old_inset([5, 0, 1920, 1080], MON, [5, 0, 1920, 1080]));
        assert!(old_inset([0, 0, 1900, 1080], MON, [0, 0, 1900, 1080]));
        assert!(!old_inset(TOP, TOP, [0, 100, 1920, 1080]));
    }

    #[test]
    fn changing_monitors_leaves_failed_restore_due_only_on_the_old_display() {
        record_main(MON, TOP, true, true, false);
        record_appbar_spi_failure(MON, MON, 500);
        leave_monitor(MON);
        assert_eq!(active(MON), None);
        record_main(SIDE, SIDE, true, false, true);
        assert!(appbar_spi_pending_due(MON, 1000));
        assert!(!appbar_spi_pending_due(SIDE, 1000));
        relinquish(MON);
    }
}
