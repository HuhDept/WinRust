//! Match windows by monitor and panel edge so one change does not reset unrelated docks.

use super::*;
use super::monitors::{KEPT, per_monitor, real_bar, taskbar_monitors};
use crate::panels::Panel;
use crate::workarea::Edge;
use placement::explorer_appbar as appbar;

type Key = ([i32; 4], Option<Edge>);
const RETRY_MS: u64 = 5_000;

thread_local! {
    static CREATE_BACKOFF: RefCell<Vec<(Key, u64)>> = const { RefCell::new(Vec::new()) };
}

fn key(w: HWND, mon: [i32; 4]) -> Key { (mon, extra_of(w).map(|p| p.edge)) }

fn cooling(k: Key, now: u64) -> bool {
    CREATE_BACKOFF.with_borrow(|list| list.iter().any(|&(item, until)| item == k && now < until))
}

fn record_create(k: Key, now: u64, ok: bool) {
    CREATE_BACKOFF.with_borrow_mut(|list| {
        list.retain(|&(item, _)| item != k);
        if !ok { list.push((k, now.saturating_add(RETRY_MS))); }
    });
}

fn wanted(main: [i32; 4], monitors: &[[i32; 4]], panels: &[Panel]) -> Vec<Key> {
    monitors.iter().map(|&m| (m, None)).chain(panels.iter().map(|p| (main, Some(p.edge)))).collect()
}

pub(super) fn topology_changed(main: [i32; 4], monitors: &[[i32; 4]], panels: &[Panel], now: u64) -> bool {
    let want = wanted(main, monitors, panels);
    let live: Vec<_> = bars().into_iter().map(|(w, m)| key(w, m)).collect();
    live.iter().any(|k| !want.contains(k))
        || want.iter().any(|k| !live.contains(k) && !cooling(*k, now))
}

unsafe fn create(k: Key) -> Option<HWND> {
    let (mon, edge) = k;
    if CLOSING.load(Relaxed) { return None; }
    let hi = GetModuleHandleW(null());
    let class = wide("topbar_second");
    RegisterClassW(&WNDCLASSW {
        lpfnWndProc: Some(wnd::proc), hInstance: hi, hCursor: LoadCursorW(null_mut(), IDC_ARROW),
        lpszClassName: class.as_ptr(), ..zeroed()
    });
    let at = if edge.is_some() { mon } else { real_bar(mon) };
    let w = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_LAYERED,
        class.as_ptr(), null(), WS_POPUP, at[0], at[1], 1, 1, null_mut(), null_mut(), hi, null());
    if w.is_null() { return None; }
    ChangeWindowMessageFilterEx(w, CALLBACK, MSGFLT_ALLOW, null_mut());
    crate::drop_target::install(w);
    Some(w)
}

/// Drop obsolete windows before registering their replacements. Keep the rest visible to callbacks.
pub(super) unsafe fn reconcile(main: [i32; 4], monitors: &[[i32; 4]], panels: &[Panel]) -> bool {
    reconcile_with(wanted(main, monitors, panels), panels, || now_ms(), |k| create(k), |w, m| {
        let panel = is_extra(w);
        let ok = destroy_one(w, m);
        if !panel { restore(m, main, ok); }
        panel && !ok
    })
}

fn reconcile_with(
    want: Vec<Key>, panels: &[Panel], now: impl Fn() -> u64,
    mut make: impl FnMut(Key) -> Option<HWND>,
    mut remove: impl FnMut(HWND, [i32; 4]) -> bool,
) -> bool {
    CREATE_BACKOFF.with_borrow_mut(|v| v.retain(|(k, _)| want.contains(k)));
    let (kept, removed): (Vec<_>, Vec<_>) = bars().into_iter().partition(|&(w, m)| want.contains(&key(w, m)));
    BARS.set(kept.clone());
    let mut needs_spi = false;
    for (w, m) in removed {
        needs_spi |= remove(w, m);
    }
    for k in want {
        let w = if let Some(&(w, _)) = kept.iter().find(|&&(w, m)| key(w, m) == k) {
            w
        } else {
            if cooling(k, now()) { continue; }
            let created = make(k);
            record_create(k, now(), created.is_some());
            let Some(w) = created else { continue };
            BARS.with_borrow_mut(|v| v.push((w, k.0)));
            w
        };
        if let Some(&p) = panels.iter().find(|p| Some(p.edge) == k.1) { extra::track(w, p); }
    }
    needs_spi
}

fn take_monitor(list: Vec<(HWND, [i32; 4])>, mon: [i32; 4]) -> (Vec<(HWND, [i32; 4])>, Vec<(HWND, [i32; 4])>) {
    list.into_iter().partition(|&(_, m)| m != mon)
}

/// Evict the destination's secondary bar and old extras before the main HWND negotiates.
pub(crate) unsafe fn prepare_move(old: [i32; 4], main: [i32; 4]) -> (bool, bool) {
    let (mut kept, destination) = take_monitor(bars(), main);
    let panels = crate::panels::active(current_edge());
    let mut dropped = Vec::new();
    for (w, m) in destination {
        if extra_of(w).is_some_and(|e| panels.iter().any(|p| p.edge == e.edge)) {
            kept.push((w, m));
        } else {
            dropped.push((w, m));
        }
    }
    if old != main {
        kept.retain(|&(w, m)| {
            if is_extra(w) { dropped.push((w, m)); false } else { true }
        });
    }
    BARS.set(kept);
    let (mut old_ok, mut needs_spi) = (true, false);
    for (w, m) in dropped {
        let ok = destroy_one(w, m);
        if m == main { needs_spi |= !ok; } else { old_ok &= ok; }
    }
    (old_ok, needs_spi)
}

unsafe fn destroy_one(w: HWND, m: [i32; 4]) -> bool {
    let panel = is_extra(w);
    let had_spi = !panel && work_area::forget_monitor(m);
    let removed = appbar::remove(w);
    extra::forget(w);
    crate::drop_target::uninstall(w);
    KEPT.with_borrow_mut(|k| k.remove(&(w as isize)));
    dock::forget(w);
    fades::forget(w);
    DestroyWindow(w);
    if let Some(slot) = FRAMES.with_borrow_mut(|frames| frames.remove(&w)) {
        slot.get().release();
    }
    destroy_confirmed_direct(removed, had_spi)
}

/// Pure decision for whether releasing a secondary bar on `mon` must restore `mon`'s work area via SPI.
pub(super) fn should_restore_secondary_monitor(
    mon: [i32; 4],
    removed: bool,
    alive: &[[i32; 4]],
    main_mon: [i32; 4],
    taskbars: &[[i32; 4]],
    work: [i32; 4],
) -> bool {
    alive.contains(&mon)
        && mon != main_mon
        && !taskbars.contains(&mon)
        && !crate::placement::explorer_owns_work(removed, mon, work)
}

/// True when destruction confirmed direct removal and no local SPI obligation remains.
pub(super) fn destroy_confirmed_direct(removed: bool, had_spi: bool) -> bool { removed && !had_spi }

unsafe fn restore(m: [i32; 4], main: [i32; 4], removed: bool) {
    let work = tray::appbar::work_for(m, m);
    if should_restore_secondary_monitor(m, removed, &others(), main, &taskbar_monitors(), work) {
        placement::set_work_area_on(m, rect(work));
    }
}

/// The caller restores the main monitor once, after *all* its HWNDs have been removed.
pub(crate) unsafe fn release(main: [i32; 4]) -> bool {
    per_monitor(|| {
        let mut all_direct = true;
        for (w, m) in BARS.take() {
            let removed = destroy_one(w, m);
            if m == main { all_direct &= removed; } else { restore(m, main, removed); }
        }
        all_direct
    })
}

pub(crate) unsafe fn raise() {
    for (w, _) in bars() {
        if IsWindowVisible(w) != 0 {
            SetWindowPos(w, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }
}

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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn release_and_take_monitor_guard_unplugged_main_and_explorer_screens() {
        let m1 = [0, 0, 1920, 1080];
        let m2 = [1920, 0, 3840, 1080];
        let m3 = [3840, 0, 5760, 1080];
        let m_gone = [5760, 0, 7680, 1080];
        let alive = [m2, m3];
        assert!(!should_restore_secondary_monitor(m_gone, false, &alive, m1, &[], m_gone));
        assert!(!should_restore_secondary_monitor(m1, false, &[m1, m2], m1, &[], m1));
        assert!(!should_restore_secondary_monitor(m3, false, &alive, m1, &[m3], m3));
        assert!(!should_restore_secondary_monitor(m2, true, &alive, m1, &[], m2));
        assert!(should_restore_secondary_monitor(m2, false, &alive, m1, &[], m2));
        assert!(should_restore_secondary_monitor(m2, true, &alive, m1, &[], [1920, 40, 3840, 1080]));

        let b2 = std::ptr::without_provenance_mut(2);
        let b3 = std::ptr::without_provenance_mut(3);
        let (kept, dropped) = take_monitor(vec![(b2, m2), (b3, m3)], m2);
        assert_eq!(kept, vec![(b3, m3)]);
        assert_eq!(dropped, vec![(b2, m2)]);
    }

    #[test]
    fn only_a_missing_key_retries_at_five_seconds_and_module_edits_reuse_the_hwnd() {
        let main = [0, 0, 1920, 1080];
        let m2 = [1920, 0, 3840, 1080];
        let top = Panel::new(Edge::Top);
        let right = Panel::new(Edge::Right);
        let w = std::ptr::without_provenance_mut(11);
        let second = std::ptr::without_provenance_mut(12);
        extra::track(w, top);
        BARS.set(vec![(w, main), (second, m2)]);
        let initial = bars();
        assert!(!topology_changed(main, &[m2], &[top], 100));
        assert!(topology_changed(main, &[m2], &[top, right], 100));
        let key = (main, Some(Edge::Right));
        record_create(key, 100, false);
        assert!(!topology_changed(main, &[m2], &[top, right], 5099));
        assert!(topology_changed(main, &[m2], &[top, right], 5100));
        record_create(key, 5100, true);
        assert!(!cooling(key, 5101));
        let mut new_top = top;
        new_top.modules.clock = !top.modules.clock;
        extra::track(w, new_top);
        assert_eq!(extra_of(w), Some(new_top));
        assert_eq!(bars(), initial);
        assert!(topology_changed(main, &[m2], &[], 5101));
        assert!(topology_changed(m2, &[main], &[top], 5101));
        assert!(topology_changed(main, &[], &[top], 5101));
        BARS.take();
        extra::forget(w);
    }

    #[test]
    fn mixed_destroy_restores_only_released_local_spi_and_third_party_monitors() {
        let main = [0, 0, 1920, 1080];
        let direct = [-1920, 0, 0, 1080];
        let spi = [1920, 0, 3840, 1080];
        let third = [3840, 0, 5760, 1080];
        let explorer = [5760, 0, 7680, 1080];
        let live = [direct, spi, third, explorer];
        let mut restore = Vec::new();
        for (mon, confirmed, fallback, work) in [
            (direct, true, false, direct),
            (spi, true, true, spi),
            (third, true, false, [3840, 40, 5760, 1080]),
            (explorer, false, true, explorer),
        ] {
            let ok = destroy_confirmed_direct(confirmed, fallback);
            if should_restore_secondary_monitor(mon, ok, &live, main, &[explorer], work) {
                restore.push(work);
            }
        }
        assert_eq!(restore, [spi, [3840, 40, 5760, 1080]]);
    }

    #[test]
    fn failed_creation_retries_only_the_missing_panel_and_removes_only_the_obsolete_one() {
        let main = [0, 0, 1920, 1080];
        let side = [-1920, 0, 0, 1080];
        let top = Panel::new(Edge::Top);
        let left = Panel::new(Edge::Left);
        let w1 = std::ptr::without_provenance_mut(11);
        let w2 = std::ptr::without_provenance_mut(12);
        let w3 = std::ptr::without_provenance_mut(13);
        BARS.set(vec![(w1, main), (w2, side)]);
        extra::track(w1, top);
        let mut edited = top;
        edited.modules.tray = !top.modules.tray;
        let panels = [edited, left];
        let mut attempts = Vec::new();
        for now in [100, 101, 5099, 5100, 5200] {
            let needs_spi = reconcile_with(wanted(main, &[side], &panels), &panels, || now, |k| {
                attempts.push((k, now));
                (now >= 5100).then_some(w3)
            }, |_, _| panic!("healthy HWND destroyed"));
            assert!(!needs_spi);
            assert_eq!(extra_of(w1), Some(edited));
            assert!(bars().contains(&(w2, side)));
        }
        let missing = (main, Some(Edge::Left));
        assert_eq!(attempts, [(missing, 100), (missing, 5100)]);
        assert_eq!(extra_of(w3), Some(left));
        let mut removed = Vec::new();
        assert!(reconcile_with(wanted(main, &[side], &[left]), &[left], || 5300, |_| panic!("unneeded create"), |w, m| {
            removed.push((w, m));
            extra::forget(w);
            true
        }));
        assert_eq!(removed, [(w1, main)]);
        assert_eq!(BARS.take(), [(w2, side), (w3, main)]);
        extra::forget(w3);
        assert!(topology_changed(main, &[], &[top], 5400));
        assert!(!topology_changed(main, &[], &[], 5400));
    }
}
