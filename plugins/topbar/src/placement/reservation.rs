//! Main bar AppBar reservation and bounded fallback to legacy `SHAppBarMessage`.

use super::*;
use explorer_appbar::{self as appbar, HwndRelease};
use workarea::Edge;

#[derive(Clone, Copy)]
enum MainNegMode {
    Direct([i32; 4]),
    Legacy([i32; 4]),
    Released { had_legacy: bool },
}

#[derive(Clone, Copy)]
pub(crate) struct MainNegotiation {
    hwnd: isize,
    mon: [i32; 4],
    edge: Edge,
    strip: i32,
    explorer: Option<(isize, u32)>,
    mode: MainNegMode,
    old_screen: [i32; 4],
    handoff_spi: bool,
    before_mon: Option<(isize, MONITORINFO)>,
}

thread_local! {
    static MAIN_NEG: RefCell<Option<MainNegotiation>> = const { RefCell::new(None) };
}

pub(super) fn clear_negotiation() { MAIN_NEG.set(None); }

/// A physical edge, including the approved offset if another AppBar is already there.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Reservation {
    pub(crate) edge: Edge,
    pub(crate) strip: i32,
    pub(crate) rc: Option<[i32; 4]>,
    pub(crate) direct: bool,
    pub(crate) pending: bool,
}

impl Reservation {
    pub(crate) fn depth(self, mon: [i32; 4]) -> i32 {
        if self.strip == 0 { return 0; }
        self.rc.map_or(self.strip, |r| workarea::strip_on_edge(mon, r, self.edge))
    }

    pub(crate) fn released(edge: Edge, had_legacy: bool, status: HwndRelease) -> Self {
        let pending = status == HwndRelease::PendingOrActive;
        Self { edge, strip: 0, rc: None, direct: !had_legacy && !pending, pending }
    }
}

impl MainNegotiation {
    pub(crate) unsafe fn reservation(self) -> Reservation {
        let Self { edge, strip, mode, .. } = self;
        match mode {
            MainNegMode::Direct(rc) => Reservation { edge, strip, rc: Some(rc), direct: true, pending: false },
            MainNegMode::Legacy(rc) => Reservation { edge, strip, rc: Some(rc), direct: false, pending: false },
            MainNegMode::Released { had_legacy } => Reservation::released(edge, had_legacy, appbar::hwnd_release_status(self.hwnd as HWND)),
        }
    }

    fn matches(self, hwnd: isize, mon: [i32; 4], edge: Edge, strip: i32, explorer: Option<(isize, u32)>, pos: Option<[i32; 4]>) -> bool {
        self.hwnd == hwnd && self.mon == mon && self.edge == edge && self.strip == strip && self.explorer == explorer
            && match self.mode {
                MainNegMode::Direct(rc) => pos == Some(rc),
                MainNegMode::Legacy(_) | MainNegMode::Released { .. } => true,
            }
    }
}

pub(crate) unsafe fn valid_main_negotiation(hwnd: HWND, mon: [i32; 4]) -> Option<MainNegotiation> {
    let mut neg = MAIN_NEG.with_borrow(|n| *n)?;
    let edge = main_edge();
    let pos = appbar::positioned_rect(hwnd, mon, edge);
    if !neg.matches(hwnd as isize, mon, edge, main_strip(), appbar::live_tray_id(), pos) { return None; }
    if neg.before_mon.is_none() { neg.before_mon = before(mon); }
    Some(neg)
}

unsafe fn before(mon: [i32; 4]) -> Option<(isize, MONITORINFO)> {
    monitor_info(mon).map(|(h, mi)| (h as isize, mi))
}

/// Phase one keeps the previous screen and work rectangles visible to reentrant queries.
pub(super) unsafe fn negotiate_main(hwnd: HWND, mon: [i32; 4]) {
    clear_negotiation();
    let (edge, strip) = (main_edge(), main_strip());
    let old = BAR_SCREEN.get();
    let before_mon = before(mon);
    let explorer = appbar::live_tray_id();
    let legacy = LEGACY_ACTIVE.get() || LAST_APPBAR.get().0 != u32::MAX;
    let old_owned = appbar::slot_on_monitor(hwnd, old) && spi::active(old).is_none();
    let (released, handoff_spi) = second::prepare_move(old, mon);
    let mode = if strip == 0 {
        appbar::release_bar(hwnd);
        if legacy { clear_legacy_appbar(hwnd); }
        MainNegMode::Released { had_legacy: legacy }
    } else if let Some(rc) = appbar::sync_bar(hwnd, CALLBACK, mon, edge, strip) {
        reset_legacy_appbar();
        MainNegMode::Direct(rc)
    } else {
        MainNegMode::Legacy(legacy_appbar(hwnd, mon, edge, strip))
    };
    if old != mon && old[0] < old[2] {
        let handled = released && (matches!(mode, MainNegMode::Direct(_))
            || (strip == 0 && appbar::hwnd_release_status(hwnd) != HwndRelease::PendingOrActive));
        let remaining = tray::appbar::work_for(old, old);
        let gone = spi::should_drop_pending_monitor(old, spi::attached_monitors_complete().as_deref());
        if gone || spi::protected(old, mon) {
            spi::relinquish(old);
        } else if should_restore_old_monitor(old, mon, !gone, legacy, old_owned, handled, remaining) {
            spi::set_work_area_on(old, work_rect(remaining));
        }
        spi::leave_monitor(old);
    }
    if !CLOSING.load(Relaxed) && explorer == appbar::live_tray_id() {
        MAIN_NEG.set(Some(MainNegotiation {
            hwnd: hwnd as isize, mon, edge, strip, explorer, mode, old_screen: old, before_mon, handoff_spi,
        }));
    }
}

fn compose_monitor_work(mon: [i32; 4], bars: &[Reservation]) -> [i32; 4] {
    let strips: Vec<_> = bars.iter().map(|b| (b.edge, b.depth(mon))).collect();
    workarea::work_edges(mon, &strips)
}

/// Phase two publishes one consistent snapshot after all expected panels have negotiated.
pub(crate) unsafe fn commit_main_monitor(neg: MainNegotiation, bars: &[Reservation], removed_needs_spi: bool) {
    let mon = neg.mon;
    let own = compose_monitor_work(mon, bars);
    let eff = tray::appbar::work_for(mon, own);
    let current = monitor_info(mon).map(|(_, mi)| bounds(mi.rcWork));
    let live = appbar::has_live_tray();
    let handled = live && bars.iter().all(|b| b.direct) && !removed_needs_spi && !neg.handoff_spi;
    let direct = spi::direct_takeover_ready(mon, own, eff, handled, current);
    let fit = if direct { intersect_work(current.unwrap_or(eff), eff) } else { eff };
    if CLOSING.load(Relaxed) { return; }
    if valid_main_negotiation(neg.hwnd as HWND, mon).is_none() || barmon::rect() != mon {
        schedule::schedule_deferred_place(neg.hwnd as HWND);
        return;
    }
    let old_own = BAR_OWN_WORK.get();
    publish_work(mon, own, eff, fit);
    let mode = if neg.strip == 0 { MainNegMode::Released { had_legacy: false } } else { neg.mode };
    MAIN_NEG.set(Some(MainNegotiation { mode, old_screen: mon, before_mon: None, handoff_spi: false, ..neg }));
    if direct {
        spi::relinquish(mon);
        desk_icons::apply(work_rect(fit));
        if let Some((h, mi)) = neg.before_mon { refit(h as HMONITOR, mi, work_rect(fit), neg.old_screen != mon); }
    } else {
        let relinquish_on_ok = spi::relinquish_after_commit(mon, own, eff, bars, live);
        spi::set_main_work(mon, eff, relinquish_on_ok);
    }
    if neg.old_screen != mon || old_own != BAR_OWN_WORK.get() { tray::appbar::notify_all(); }
}

/// True when Explorer can publish the monitor's work area without a local SPI write.
pub(crate) fn explorer_owns_work(handled: bool, own: [i32; 4], effective: [i32; 4]) -> bool {
    handled && own == effective
}

/// Intersects two work areas; falls back to `own` if they do not overlap.
pub(crate) fn intersect_work(a: [i32; 4], b: [i32; 4]) -> [i32; 4] {
    let inter = [a[0].max(b[0]), a[1].max(b[1]), a[2].min(b[2]), a[3].min(b[3])];
    if inter[0] < inter[2] && inter[1] < inter[3] { inter } else { b }
}

/// Target rect for icon/window refit after direct release; `None` avoids passing full monitor rect.
pub(crate) fn direct_release_refit_target(live_rc: Option<[i32; 4]>) -> Option<[i32; 4]> {
    live_rc
}

/// True when moving the main bar off `old` requires restoring `old`'s work area via SPI.
pub(super) fn should_restore_old_monitor(
    old: [i32; 4],
    cur_mon: [i32; 4],
    old_alive: bool,
    legacy: bool,
    old_owned: bool,
    handled: bool,
    remaining: [i32; 4],
) -> bool {
    old[2] > old[0]
        && old != cur_mon
        && old_alive
        && (legacy || !old_owned || !handled || !explorer_owns_work(true, old, remaining))
}

pub(super) fn main_edge() -> workarea::Edge { second::current_edge() }

/// Reserved strip thickness for the primary bar: zero when auto-hidden or floating over maximized windows.
pub(super) fn main_strip() -> i32 {
    let over = if mac_dock() { mac::floats() } else { dock() && opt(Opt::DockSpace) == 0 };
    workarea::strip(bar_h(), dock_gap(), i18n::style::autohide() || over)
}

pub(super) fn remove_appbar_with(
    had_legacy: bool,
    remove_direct: impl FnOnce() -> bool,
    remove_legacy: impl FnOnce(),
) -> bool {
    let direct_removed = remove_direct();
    if had_legacy {
        remove_legacy();
        return false;
    }
    direct_removed
}

/// Removes the main bar's registration. Returns `true` only when Explorer confirmed direct removal and no legacy state existed.
pub(crate) unsafe fn remove_appbar(hwnd: HWND) -> bool {
    let had_legacy = LEGACY_ACTIVE.get() || LAST_APPBAR.get().0 != u32::MAX;
    let direct_removed = remove_appbar_with(had_legacy, || explorer_appbar::remove(hwnd), || clear_legacy_appbar(hwnd));
    if !had_legacy { reset_legacy_appbar(); }
    direct_removed
}

unsafe fn clear_legacy_appbar(hwnd: HWND) {
    let mut ab = APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, hWnd: hwnd, ..zeroed() };
    SHAppBarMessage(ABM_REMOVE, &mut ab);
    reset_legacy_appbar();
}

/// Legacy `SHAppBarMessage` fallback (used when Explorer is absent or direct negotiation failed/timed out).
unsafe fn legacy_appbar(hwnd: HWND, mon: [i32; 4], edge: workarea::Edge, strip: i32) -> [i32; 4] {
    if strip > 0 {
        explorer_appbar::invalidate_for_fallback(hwnd);
        LEGACY_ACTIVE.set(true);
    }
    let r = explorer_appbar::edge_rect(mon, edge, strip);
    let mut ab = APPBARDATA {
        cbSize: size_of::<APPBARDATA>() as u32,
        hWnd: hwnd,
        uEdge: explorer_appbar::edge_code(edge),
        rc: work_rect(r),
        ..zeroed()
    };
    if LAST_APPBAR.get().0 == u32::MAX {
        ab.uCallbackMessage = CALLBACK;
        SHAppBarMessage(ABM_NEW, &mut ab);
    }
    SHAppBarMessage(ABM_QUERYPOS, &mut ab);
    let c = explorer_appbar::clamp_queried_rect(mon, edge, strip, bounds(ab.rc));
    ab.rc = work_rect(c);
    let ab_key = (ab.uEdge, c[0], c[1], c[2], c[3]);
    if LAST_APPBAR.get() == ab_key || SHAppBarMessage(ABM_SETPOS, &mut ab) == 0 { return c; }
    let approved = appbar::clamp_queried_rect(mon, edge, strip, bounds(ab.rc));
    LAST_APPBAR.set((ab.uEdge, approved[0], approved[1], approved[2], approved[3]));
    approved
}

/// Computes the desktop icon work area from `BAR_WORK`, persisted `BAR_ICON_WORK`, and live monitor work area.
pub(crate) fn effective_icon_work(bar_work: [i32; 4], icon_work: Option<[i32; 4]>, live_work: Option<[i32; 4]>, reserving: bool) -> [i32; 4] {
    if reserving {
        live_work.map_or_else(|| icon_work.unwrap_or(bar_work), |live| intersect_work(live, bar_work))
    } else {
        live_work.unwrap_or_else(|| icon_work.unwrap_or(bar_work))
    }
}

/// Effective work area for `desk_icons::ensure()`, keeping co-located AppBar intersections across ticks.
pub(crate) unsafe fn icon_work() -> RECT {
    let raw = BAR_WORK.get();
    let Some(bar) = cached_work(raw) else { return RECT { left: raw.0, top: raw.1, right: raw.2, bottom: raw.3 } };
    let saved = cached_work(BAR_ICON_WORK.get()).map(bounds);
    let live = monitor_info(BAR_SCREEN.get()).map(|(_, info)| bounds(info.rcWork));
    work_rect(effective_icon_work(bounds(bar), saved, live, main_reserving()))
}

fn main_reserving() -> bool {
    main_strip() > 0 || (!i18n::style::autohide() && !panels::active(main_edge()).is_empty())
}

fn top_reserved(edge: Edge, strip: i32, auto: bool, extras: &[panels::Panel]) -> bool {
    (edge == Edge::Top && strip > 0) || (!auto && extras.iter().any(|p| p.edge == Edge::Top))
}

pub(crate) unsafe fn has_top_reservation(full: RECT) -> bool {
    if bounds(full) != BAR_SCREEN.get() { return second::has_top_bar_on(bounds(full)); }
    let edge = main_edge();
    top_reserved(edge, main_strip(), i18n::style::autohide(), &panels::active(edge))
}

pub(crate) unsafe fn primary_icon_work(full: RECT) -> RECT {
    if bounds(full) == BAR_SCREEN.get() { icon_work() } else { second::primary_icon_work(bounds(full)) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Edge::*;

    const MON: [i32; 4] = [0, 0, 1920, 1080];

    fn bar(edge: Edge, strip: i32, rc: Option<[i32; 4]>) -> Reservation {
        Reservation { edge, strip, rc, direct: true, pending: false }
    }

    #[test]
    fn one_to_three_panels_compose_independently_of_a_floating_or_reserved_main() {
        for bottom in [0, 48] {
            let mut bars = vec![bar(Bottom, bottom, None)];
            let expected = [
                [0, 40, 1920, 1080 - bottom],
                [60, 40, 1920, 1080 - bottom],
                [60, 40, 1860, 1080 - bottom],
            ];
            for (i, (edge, size)) in [(Top, 40), (Left, 60), (Right, 60)].into_iter().enumerate() {
                bars.push(bar(edge, size, None));
                assert_eq!(compose_monitor_work(MON, &bars), expected[i]);
            }
            bars.remove(1);
            assert_eq!(compose_monitor_work(MON, &bars), [60, 0, 1860, 1080 - bottom]);
            bars.truncate(1);
            assert_eq!(compose_monitor_work(MON, &bars), [0, 0, 1920, 1080 - bottom]);
        }
    }

    #[test]
    fn snapshots_require_the_same_window_monitor_edge_size_explorer_and_position() {
        let rc = [0, 40, 1920, 88];
        let id = Some((10, 101));
        let n = MainNegotiation {
            hwnd: 1, mon: MON, edge: Top, strip: 48, explorer: id,
            mode: MainNegMode::Direct(rc), old_screen: MON, before_mon: None, handoff_spi: false,
        };
        assert!(n.matches(1, MON, Top, 48, id, Some(rc)));
        assert!(!n.matches(2, MON, Top, 48, id, Some(rc)));
        assert!(!n.matches(1, [-1920, 0, 0, 1080], Top, 48, id, Some(rc)));
        assert!(!n.matches(1, MON, Bottom, 48, id, Some(rc)));
        assert!(!n.matches(1, MON, Top, 56, id, Some(rc)));
        assert!(!n.matches(1, MON, Top, 48, Some((10, 102)), Some(rc)));
        assert!(!n.matches(1, MON, Top, 48, id, None));
        assert!(!n.matches(1, MON, Top, 48, id, Some([0, 0, 1920, 48])));
        let legacy = MainNegotiation { mode: MainNegMode::Legacy(rc), ..n };
        assert!(legacy.matches(1, MON, Top, 48, id, None));
        let strip = unsafe { legacy.reservation() };
        assert_eq!(compose_monitor_work(MON, &[strip]), [0, 88, 1920, 1080]);
        let previous = (BAR_SCREEN.get(), BAR_WORK.get(), BAR_OWN_WORK.get());
        MAIN_NEG.set(Some(legacy));
        assert_eq!((BAR_SCREEN.get(), BAR_WORK.get(), BAR_OWN_WORK.get()), previous);
        on_explorer_gone(101);
        assert!(MAIN_NEG.take().is_none());
    }

    #[test]
    fn top_companion_protects_icons_above_a_floating_main_until_removed_or_hidden() {
        let top = panels::Panel::new(Top);
        assert!(top_reserved(Bottom, 0, false, &[top]));
        assert!(!top_reserved(Bottom, 0, false, &[]));
        assert!(!top_reserved(Bottom, 0, true, &[top]));
        assert!(top_reserved(Top, 48, false, &[]));
        assert!(!top_reserved(Top, 0, false, &[]));
    }

    #[test]
    fn an_approved_stacked_panel_is_published_as_own_work_before_third_party_adjustments() {
        let old = [-1920, 0, 0, 1080];
        publish_work(old, old, old, old);
        let mut top = bar(Top, 48, Some([0, 40, 1920, 88]));
        for direct in [true, false] {
            top.direct = direct;
            let own = compose_monitor_work(MON, &[bar(Bottom, 0, None), top]);
            let eff = [0, 88, 1900, 1080];
            let fit = [0, 88, 1900, 1050];
            publish_work(MON, own, eff, fit);
            assert_eq!(BAR_SCREEN.get(), MON);
            assert_eq!(BAR_OWN_WORK.get(), (0, 88, 1920, 1080));
            assert_eq!(BAR_WORK.get(), eff.into());
            assert_eq!(BAR_ICON_WORK.get(), fit.into());
        }
    }
}
