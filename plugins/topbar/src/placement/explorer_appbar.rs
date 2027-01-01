//! Direct `WM_COPYDATA` (`APPBARMSGDATAV2`) AppBar registration with Explorer's `Shell_TrayWnd` (#3875, #4059).
//! Primary and secondary bars negotiate directly with Explorer by default, falling back per monitor to legacy
//! `SHAppBarMessage` / `SPI_SETWORKAREA` when Explorer is absent, fails, or times out.

use super::*;
mod slots;
mod transport;

#[cfg(test)]
use slots::{MAX_REMOVE_TIMEOUTS, MAX_SHARED_TIMEOUTS};
#[cfg(test)]
use transport::{edge_matches, pack_appbar_msg};
use slots::{BarSlot, SlotState, Slots, remove_blocked};
#[cfg(test)]
pub(super) fn test_matches_slot(positioned: bool, mon: [i32; 4], own: [i32; 4], want: [i32; 4], actual: [i32; 4]) -> bool {
    let state = if positioned { SlotState::Positioned(ABE_BOTTOM, [mon[0], mon[3] - 48, mon[2], mon[3]]) } else { SlotState::Released };
    matches_slot(Some(BarSlot::new(1, mon, state)), true, mon, own, want, actual)
}
#[cfg(test)]
pub(super) struct TestSlots(Slots);
#[cfg(test)]
impl TestSlots {
    pub(super) fn new(tray: isize, pid: u32) -> Self {
        let mut s = Slots::default();
        s.sync_tray(tray, pid);
        Self(s)
    }
    pub(super) fn set_positioned(&mut self, hwnd: isize, mon: [i32; 4], rc: [i32; 4]) {
        self.0.set_state(hwnd, mon, SlotState::Positioned(ABE_BOTTOM, rc));
    }
    pub(super) fn note_timeout(&mut self, hwnd: isize, mon: [i32; 4], now: u64) {
        self.0.note_slot_timeout(hwnd, mon, now, true);
    }
    pub(super) fn probe_skip(&self, hwnd: isize, now: u64) -> Option<ProbeResult> { probe_skip(&self.0, hwnd, now) }
}
pub(crate) use transport::{clamp_queried_rect, edge_code, edge_rect, strip_intact, work_excluding_bar};
use transport::{SendErr, SendOutcome, edge_covers, live_tray, send_simple, send_with_shared};

thread_local! {
    static REVISION: Cell<u64> = const { Cell::new(0) };
    static SLOTS: RefCell<Slots> = RefCell::new(Slots::default());
}

fn edit_slots<T>(f: impl FnOnce(&mut Slots) -> T) -> T {
    REVISION.set(REVISION.get().wrapping_add(1));
    SLOTS.with_borrow_mut(f)
}

// Explorer may synchronously dispatch messages back to this thread. Readers see the last
// committed slots during IPC. A nested reset/removal must win over a stale reply.
unsafe fn with_ipc<T: Default>(f: impl FnOnce(&mut Slots) -> T) -> T {
    let revision = REVISION.get();
    let mut local = SLOTS.with_borrow(|s| Slots {
        tray: s.tray, tray_pid: s.tray_pid, bars: s.bars.clone(),
        pid_shared_timeouts: s.pid_shared_timeouts, probe_after_ms: s.probe_after_ms,
    });
    let result = f(&mut local);
    if REVISION.get() != revision {
        schedule::schedule_deferred_place(main_bar_hwnd());
        return T::default();
    }
    edit_slots(|s| *s = local);
    result
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HwndRelease { NeverRegistered, ConfirmedReleased, PendingOrActive }

fn release_status(slot: Option<BarSlot>, alive: bool) -> HwndRelease {
    match slot.map(|s| s.state) {
        None | Some(SlotState::Deferred) => HwndRelease::NeverRegistered,
        Some(SlotState::Released) if alive => HwndRelease::ConfirmedReleased,
        _ => HwndRelease::PendingOrActive,
    }
}

pub(crate) unsafe fn hwnd_release_status(hwnd: HWND) -> HwndRelease {
    let slot = SLOTS.with_borrow(|s| s.slot(hwnd as isize));
    release_status(slot, tracked_tray_alive())
}

pub(crate) unsafe fn live_tray_id() -> Option<(isize, u32)> {
    live_tray().map(|(tray, pid)| (tray as isize, pid))
}

pub(crate) unsafe fn has_live_tray() -> bool { live_tray_id().is_some() }

pub(crate) unsafe fn positioned_rect(hwnd: HWND, mon: [i32; 4], edge: workarea::Edge) -> Option<[i32; 4]> {
    if !tracked_tray_alive() || !slot_on_monitor(hwnd, mon) { return None; }
    match SLOTS.with_borrow(|s| s.slot(hwnd as isize))?.state {
        SlotState::Positioned(code, rc) if code == edge_code(edge) => Some(rc),
        _ => None,
    }
}

/// A floating bar needs no slot, but an outstanding removal still owns its old strip.
pub(crate) unsafe fn direct_ready(hwnd: HWND, mon: [i32; 4], edge: workarea::Edge, strip: i32) -> bool {
    if hwnd.is_null() { return false; }
    if strip == 0 { return hwnd_release_status(hwnd) != HwndRelease::PendingOrActive; }
    positioned_rect(hwnd, mon, edge).is_some_and(|rc| transport::rect_thickness(edge_code(edge), rc) == strip)
}

unsafe fn tracked_tray_alive() -> bool {
    let (tray, pid) = SLOTS.with_borrow(|s| (s.tray as HWND, s.tray_pid));
    !tray.is_null() && pid != 0 && IsWindow(tray) != 0 && pid_of(tray) == pid
}

unsafe fn ensure_registered(tray: HWND, pid: u32, hwnd: HWND, callback: u32, mon: [i32; 4]) -> bool {
    with_ipc(|s| {
        s.ensure_registered_with(tray as isize, pid, hwnd as isize, mon, || now_ms(), |msg| {
            send_simple(tray, hwnd, if msg == ABM_NEW { callback } else { 0 }, msg)
        })
    })
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ProbeResult {
    Unchanged,
    Changed,
    Deferred,
}

fn probe_skip(slots: &Slots, hwnd: isize, now: u64) -> Option<ProbeResult> {
    if slots.shared_budget_exhausted() {
        Some(ProbeResult::Unchanged)
    } else if slots.slot_in_backoff(hwnd, now) || slots.probe_paused(now) {
        Some(ProbeResult::Deferred)
    } else {
        None
    }
}

fn remove_decision(slot: Option<BarSlot>, alive: bool, now: u64) -> Option<bool> {
    let Some(slot) = slot else { return Some(false); };
    if slot.state == SlotState::Deferred || !alive { return Some(false); }
    if slot.state == SlotState::Released { return Some(true); }
    if remove_blocked(slot, now) { return Some(false); }
    None
}

unsafe fn drop_after_failed_pos(slots: &mut Slots, tray: HWND, hwnd: HWND, mon: [i32; 4], now: u64) {
    if slots.slot(hwnd as isize).is_some_and(|b| remove_blocked(b, now)) {
        slots.set_state(hwnd as isize, mon, SlotState::Unknown);
        return;
    }
    match send_simple(tray, hwnd, 0, ABM_REMOVE) {
        SendOutcome::Ok => { slots.remove(hwnd as isize); }
        SendOutcome::TimedOut => slots.note_remove_timeout(hwnd as isize, mon, now_ms(), SlotState::Unknown),
        SendOutcome::Failed => slots.note_remove_failed(hwnd as isize, mon, SlotState::Unknown),
    }
}

pub(super) fn query_position_changed(prev_rc: [i32; 4], code: u32, want: [i32; 4], mon: [i32; 4], edge: workarea::Edge, actual: Option<[i32; 4]>) -> bool {
    !(want == prev_rc && actual.is_some_and(|work| edge_covers(code, work_excluding_bar(mon, edge, want), work)))
}

/// Pre-registers `hwnd` directly with Explorer when present (called from `appbar_new`).
pub(crate) unsafe fn register(hwnd: HWND, callback: u32) -> bool {
    if hwnd.is_null() { return false; }
    let Some((tray, pid)) = live_tray() else { return false };
    ensure_registered(tray, pid, hwnd, callback, barmon::rect())
}

/// Registers (if needed) and positions `hwnd` directly with Explorer's `Shell_TrayWnd`.
/// Returns `Some(applied_bar_rect)` on success, or `None` when Explorer is absent, paused, backed off, or rejects it.
pub(crate) unsafe fn sync_bar(hwnd: HWND, callback: u32, mon: [i32; 4], edge: workarea::Edge, strip: i32) -> Option<[i32; 4]> {
    if hwnd.is_null() || strip <= 0 { return None; }
    let (tray, pid) = live_tray()?;
    if !ensure_registered(tray, pid, hwnd, callback, mon) { return None; }
    let code = edge_code(edge);
    with_ipc(|s| {
        s.sync_pos_with(
            hwnd as isize,
            mon,
            code,
            strip,
            || now_ms(),
            || send_with_shared(tray, pid, hwnd, callback, code, edge_rect(mon, edge, strip), ABM_QUERYPOS),
            |rc| clamp_queried_rect(mon, edge, strip, rc),
            |want| monitor_info(mon).is_some_and(|(_, mi)| edge_covers(code, work_excluding_bar(mon, edge, want), bounds(mi.rcWork))),
            |want| send_with_shared(tray, pid, hwnd, callback, code, want, ABM_SETPOS),
            |slots| drop_after_failed_pos(slots, tray, hwnd, mon, now_ms()),
        )
    })
}

/// Probes `ABM_QUERYPOS` only so `ABN_POSCHANGED` bursts skip `ABM_SETPOS` and `drift_gate` when nothing moved.
pub(crate) unsafe fn query_changed(hwnd: HWND, callback: u32, mon: [i32; 4], edge: workarea::Edge, strip: i32) -> ProbeResult {
    if hwnd.is_null() || strip <= 0 { return ProbeResult::Unchanged; }
    if !tracked_tray_alive() { return ProbeResult::Changed; }
    let Some((tray, pid)) = live_tray() else { return ProbeResult::Changed };
    let now = now_ms();
    if let Some(res) = SLOTS.with_borrow(|s| probe_skip(s, hwnd as isize, now)) { return res; }
    let code = edge_code(edge);
    let Some(SlotState::Positioned(prev_code, prev_rc)) = SLOTS.with_borrow(|s| s.slot(hwnd as isize).filter(|b| b.mon == mon).map(|b| b.state)) else {
        return ProbeResult::Changed;
    };
    if prev_code != code { return ProbeResult::Changed; }
    let revision = REVISION.get();
    let reply = send_with_shared(tray, pid, hwnd, callback, code, edge_rect(mon, edge, strip), ABM_QUERYPOS);
    if REVISION.get() != revision { return ProbeResult::Deferred; }
    let queried = match reply {
        Ok(rc) => rc,
        Err(SendErr::TimedOut) => {
            let at = now_ms();
            edit_slots(|s| s.note_slot_timeout(hwnd as isize, mon, at, true));
            return ProbeResult::Unchanged;
        }
        Err(SendErr::Failed) => return ProbeResult::Changed,
    };
    let want = clamp_queried_rect(mon, edge, strip, queried);
    if query_position_changed(prev_rc, code, want, mon, edge, monitor_info(mon).map(|(_, mi)| bounds(mi.rcWork))) {
        ProbeResult::Changed
    } else {
        ProbeResult::Unchanged
    }
}

/// Releases a live bar's strip (`strip == 0`) while keeping a `Released` slot to skip repeat `ABM_REMOVE` calls.
pub(crate) unsafe fn release_bar(hwnd: HWND) -> bool {
    if hwnd.is_null() { return false; }
    let alive = tracked_tray_alive();
    let tray = SLOTS.with_borrow(|s| s.tray as HWND);
    with_ipc(|s| s.release_bar_with(hwnd as isize, alive, || now_ms(), || send_simple(tray, hwnd, 0, ABM_REMOVE)))
}

/// Unregisters a destroyed bar and drops its slot to avoid stale HWND entries.
pub(crate) unsafe fn remove(hwnd: HWND) -> bool {
    if hwnd.is_null() { return false; }
    let alive = tracked_tray_alive();
    let now = now_ms();
    let (tray, slot) = edit_slots(|s| (s.tray as HWND, s.remove(hwnd as isize)));
    if let Some(done) = remove_decision(slot, alive, now) { return done; }
    matches!(send_simple(tray, hwnd, 0, ABM_REMOVE), SendOutcome::Ok)
}

/// Drops cached strip positions while keeping active registrations (called on real DPI or display changes).
pub(crate) fn clear_cache() { edit_slots(Slots::clear_cache); }
/// Downgrades only `Positioned` -> `Registered` so the next `sync_bar` re-sends `ABM_SETPOS`.
pub(crate) fn invalidate_pos(hwnd: HWND) {
    if !hwnd.is_null() { edit_slots(|s| s.invalidate_pos(hwnd as isize)); }
}
/// Prevents stale `Released` or old-edge `Positioned` state from masking legacy/SPI fallback checks.
pub(crate) fn invalidate_for_fallback(hwnd: HWND) {
    if !hwnd.is_null() { edit_slots(|s| s.invalidate_for_fallback(hwnd as isize)); }
}
pub(crate) fn on_explorer_gone(gone_pid: u32) { edit_slots(|s| s.clear_if_pid(gone_pid)); }
pub(crate) fn slot_on_monitor(hwnd: HWND, mon: [i32; 4]) -> bool { !hwnd.is_null() && SLOTS.with_borrow(|s| s.slot_on_monitor(hwnd as isize, mon)) }
pub(crate) unsafe fn needs_recovery() -> bool {
    let now = now_ms();
    SLOTS.with_borrow(|s| s.needs_recovery(now)) && has_live_tray()
}
pub(crate) unsafe fn hwnd_needs_recovery(hwnd: HWND) -> bool {
    let now = now_ms();
    !hwnd.is_null() && SLOTS.with_borrow(|s| s.hwnd_needs_recovery(hwnd as isize, now)) && has_live_tray()
}
pub(crate) unsafe fn manages_hwnd(hwnd: HWND) -> bool { !hwnd.is_null() && tracked_tray_alive() && SLOTS.with_borrow(|s| s.manages_hwnd(hwnd as isize)) }
pub(crate) unsafe fn work_matches_hwnd(hwnd: HWND, mon: [i32; 4], own: [i32; 4], want: [i32; 4], actual: [i32; 4]) -> bool {
    let live = tracked_tray_alive();
    let slot = if hwnd.is_null() { None } else { SLOTS.with_borrow(|s| s.slot(hwnd as isize).filter(|b| b.mon == mon)) };
    matches_slot(slot, live, mon, own, want, actual)
}

/// Matches a monitor's live work area against `own`/`want` according to the tracked direct slot state.
fn matches_slot(slot: Option<BarSlot>, live: bool, mon: [i32; 4], own: [i32; 4], want: [i32; 4], actual: [i32; 4]) -> bool {
    if !reservation::explorer_owns_work(live && slot.is_some(), own, want) {
        return want == actual;
    }
    match slot.map(|s| s.state) {
        Some(SlotState::Released) => true,
        Some(SlotState::Positioned(edge, _)) => edge_covers(edge, want, actual) && strip_intact(mon, want, actual),
        Some(SlotState::Registered | SlotState::Deferred | SlotState::Unknown | SlotState::PendingRemove) | None => want == actual,
    }
}

#[cfg(test)]
#[path = "explorer_appbar_tests.rs"]
mod tests;
