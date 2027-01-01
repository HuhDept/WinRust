//! Coalesced non-reentrant `WORK_AREA_TIMER` scheduler for Explorer AppBar and SPI notifications.

use super::*;
use explorer_appbar::ProbeResult;

pub(crate) const WORK_AREA_TIMER: usize = 62;
const COALESCE_MS: u64 = 150;
// Slightly shorter than `COALESCE_MS` to absorb Win32 timer jitter while filtering queued old ticks.
const MIN_FIRE_MS: u64 = 120;

thread_local! {
    static WORK_AREA_SCHED: RefCell<WorkAreaSchedule> = const { RefCell::new(WorkAreaSchedule::new()) };
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
struct WorkAreaSchedule {
    deferred_place: bool,
    deferred_sync: bool,
    check_drift: bool,
    primary_pos: bool,
    secondary_hwnds: Vec<isize>,
    verified_primary: bool,
    verified_secondary: Vec<isize>,
    due_ms: Option<u64>,
    running: bool,
    rate_limited: bool,
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct WorkAreaDue {
    pub(super) deferred_place: bool,
    pub(super) deferred_sync: bool,
    pub(super) check_drift: bool,
    pub(super) primary_pos: bool,
    pub(super) secondary_hwnds: Vec<isize>,
    pub(super) verified_primary: bool,
    pub(super) verified_secondary: Vec<isize>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct PosAction { force_sync: bool, fix_drift: bool, place_main: bool, secondary_hwnds: Vec<isize> }

#[derive(Clone, Debug, PartialEq, Eq)]
struct PosDecision { action: PosAction, deferred_primary: bool, deferred_secondary: Vec<isize> }

#[derive(Clone, Debug, PartialEq, Eq)]
enum TimerDecision { Ignore, Cancel, Run(WorkAreaDue) }

fn push_unique(list: &mut Vec<isize>, hwnd: isize) {
    if hwnd != 0 && !list.contains(&hwnd) { list.push(hwnd); }
}

fn extend_unique(dst: &mut Vec<isize>, src: &[isize]) {
    for &hwnd in src { push_unique(dst, hwnd); }
}

impl PosAction {
    fn any(&self) -> bool { self.force_sync || self.fix_drift || self.place_main || !self.secondary_hwnds.is_empty() }
}

impl WorkAreaSchedule {
    const fn new() -> Self {
        Self {
            check_drift: false, primary_pos: false, secondary_hwnds: Vec::new(),
            verified_primary: false, verified_secondary: Vec::new(),
            deferred_place: false, deferred_sync: false, due_ms: None, running: false, rate_limited: false,
        }
    }

    /// Records requested work and returns whether a new 150 ms timer needs to be armed.
    fn request(&mut self, check_drift: bool, primary_pos: bool, secondary_hwnd: Option<isize>) -> bool {
        self.check_drift |= check_drift;
        self.primary_pos |= primary_pos;
        if let Some(h) = secondary_hwnd { push_unique(&mut self.secondary_hwnds, h); }
        !self.running && self.due_ms.is_none() && !self.rate_limited
    }

    fn mark_armed(&mut self, ok: bool, now: u64) { self.due_ms = ok.then(|| now.saturating_add(MIN_FIRE_MS)); }
    fn has_verified(&self) -> bool { self.deferred_place || self.deferred_sync || self.verified_primary || !self.verified_secondary.is_empty() }
    fn has_pending(&self) -> bool { self.check_drift || self.primary_pos || !self.secondary_hwnds.is_empty() || self.has_verified() }

    /// Guards against closing, nested re-entrancy, and stale `WM_TIMER` ticks arriving before `due_ms`.
    fn on_timer(&mut self, closing: bool, now: u64) -> TimerDecision {
        if closing { *self = Self::new(); return TimerDecision::Cancel; }
        if self.running || self.due_ms.is_none_or(|d| now < d) { return TimerDecision::Ignore; }
        self.due_ms = None;
        self.running = true;
        self.rate_limited = false;
        TimerDecision::Run(WorkAreaDue {
            deferred_place: std::mem::take(&mut self.deferred_place),
            deferred_sync: std::mem::take(&mut self.deferred_sync),
            check_drift: std::mem::take(&mut self.check_drift),
            primary_pos: std::mem::take(&mut self.primary_pos),
            secondary_hwnds: std::mem::take(&mut self.secondary_hwnds),
            verified_primary: std::mem::take(&mut self.verified_primary),
            verified_secondary: std::mem::take(&mut self.verified_secondary),
        })
    }

    fn requeue_deferred(&mut self, primary: bool, secondary: &[isize]) {
        self.primary_pos |= primary;
        extend_unique(&mut self.secondary_hwnds, secondary);
        self.rate_limited = true;
    }

    fn requeue_rate_limited(&mut self, action: PosAction) {
        self.deferred_sync |= action.force_sync;
        self.check_drift |= action.fix_drift;
        self.verified_primary |= action.place_main;
        extend_unique(&mut self.verified_secondary, &action.secondary_hwnds);
        self.rate_limited = true;
    }

    fn take_unarmed_raw(&mut self) -> Option<(bool, Vec<isize>)> {
        if self.running || self.due_ms.is_some() || !self.has_pending() { return None; }
        self.check_drift = false;
        let pri = std::mem::take(&mut self.primary_pos) && !self.verified_primary;
        let sec: Vec<isize> = self.secondary_hwnds.drain(..).filter(|h| !self.verified_secondary.contains(h)).collect();
        if !pri && sec.is_empty() {
            if !self.has_verified() { self.rate_limited = false; }
            return None;
        }
        Some((pri, sec))
    }

    fn finish_fallback_probe(&mut self, pri_res: ProbeResult, sec_ch: &[isize], sec_def: &[isize]) -> bool {
        if pri_res == ProbeResult::Changed { self.verified_primary = true; } else if pri_res == ProbeResult::Deferred { self.primary_pos = true; }
        extend_unique(&mut self.verified_secondary, sec_ch);
        extend_unique(&mut self.secondary_hwnds, sec_def);
        let has_verified = self.has_verified();
        if !self.running && self.due_ms.is_none() {
            self.rate_limited = has_verified || self.primary_pos || !self.secondary_hwnds.is_empty();
        }
        has_verified
    }

    fn take_verified_fallback(&mut self) -> Option<(bool, Vec<isize>, bool)> {
        if self.running || self.due_ms.is_some() { return None; }
        let pri = std::mem::take(&mut self.verified_primary) | std::mem::take(&mut self.deferred_place);
        let sync = std::mem::take(&mut self.deferred_sync);
        let sec = std::mem::take(&mut self.verified_secondary);
        if !self.has_pending() { self.rate_limited = false; }
        (pri || sync || !sec.is_empty()).then_some((pri, sec, sync))
    }

    /// Ends the current run and returns whether a follow-up 150 ms timer should be armed for new events.
    fn finish_running(&mut self) -> bool { self.running = false; !self.rate_limited && self.has_pending() && self.due_ms.is_none() }
    fn cancel(&mut self) -> bool { let was_armed = self.due_ms.is_some(); *self = Self::new(); was_armed }
}

fn decide_pos_action(
    due: WorkAreaDue,
    drifted: bool,
    mut probe_main: impl FnMut() -> ProbeResult,
    mut probe_secondary: impl FnMut(&[isize]) -> (Vec<isize>, Vec<isize>),
) -> PosDecision {
    let (place_main, deferred_primary) = if due.deferred_place || due.verified_primary { (true, false) } else if due.primary_pos {
        match probe_main() { ProbeResult::Changed => (true, false), ProbeResult::Deferred => (false, true), ProbeResult::Unchanged => (false, false) }
    } else { (false, false) };
    let mut secondary_hwnds = due.verified_secondary;
    let unverified: Vec<isize> = due.secondary_hwnds.into_iter().filter(|h| !secondary_hwnds.contains(h)).collect();
    let deferred_secondary = if unverified.is_empty() { Vec::new() } else {
        let (changed, deferred) = probe_secondary(&unverified);
        extend_unique(&mut secondary_hwnds, &changed);
        deferred
    };
    PosDecision { action: PosAction { force_sync: due.deferred_sync, fix_drift: drifted, place_main, secondary_hwnds }, deferred_primary, deferred_secondary }
}

struct RunGuard(HWND);

impl Drop for RunGuard {
    fn drop(&mut self) {
        let rearm = WORK_AREA_SCHED.with_borrow_mut(WorkAreaSchedule::finish_running);
        if rearm && !CLOSING.load(Relaxed) && !self.0.is_null() {
            let ok = unsafe { SetTimer(self.0, WORK_AREA_TIMER, COALESCE_MS as u32, None) != 0 };
            WORK_AREA_SCHED.with_borrow_mut(|s| s.mark_armed(ok, unsafe { now_ms() }));
        }
    }
}

fn probe_fallback_in(
    sched: &RefCell<WorkAreaSchedule>,
    closing: impl Fn() -> bool,
    mut probe_main: impl FnMut() -> ProbeResult,
    mut probe_secondary: impl FnMut(&[isize]) -> (Vec<isize>, Vec<isize>),
) -> bool {
    let (pending, verified_ready) = {
        let mut s = sched.borrow_mut();
        if s.running || s.due_ms.is_some() { (None, false) } else { (s.take_unarmed_raw(), s.has_verified()) }
    };
    let Some((pri, sec)) = pending else { return verified_ready };
    let pri_res = if pri { probe_main() } else { ProbeResult::Unchanged };
    let (sec_ch, sec_def) = if sec.is_empty() { (Vec::new(), Vec::new()) } else { probe_secondary(&sec) };
    if closing() { return false; }
    sched.borrow_mut().finish_fallback_probe(pri_res, &sec_ch, &sec_def)
}

/// Probes flags left pending when `SetTimer` failed, paused, or `drift_gate` deferred work to the 1 s fallback.
pub(super) unsafe fn probe_fallback_pending() -> bool {
    WORK_AREA_SCHED.with(|s| probe_fallback_in(s, || CLOSING.load(Relaxed), || main_pos_changed(main_bar_hwnd()), |d| second::probe_bars(d)))
}

/// Takes only verified fallback work so unprobed or deferred notifications are never treated as dirty.
pub(super) fn take_verified_fallback() -> Option<(bool, Vec<isize>, bool)> {
    WORK_AREA_SCHED.with_borrow_mut(WorkAreaSchedule::take_verified_fallback)
}

unsafe fn request_work_area_check(hwnd: HWND, check_drift: bool, primary_pos: bool, secondary_hwnd: Option<isize>) {
    if CLOSING.load(Relaxed) { return; }
    let target = if !hwnd.is_null() { hwnd } else { main_bar_hwnd() };
    let arm = WORK_AREA_SCHED.with_borrow_mut(|s| s.request(check_drift, primary_pos, secondary_hwnd));
    if arm && !target.is_null() {
        let ok = SetTimer(target, WORK_AREA_TIMER, COALESCE_MS as u32, None) != 0;
        WORK_AREA_SCHED.with_borrow_mut(|s| s.mark_armed(ok, now_ms()));
    }
}

pub(crate) unsafe fn schedule_work_area_check(hwnd: HWND) { request_work_area_check(hwnd, true, false, None); }
pub(crate) unsafe fn schedule_primary_pos_check(hwnd: HWND) { request_work_area_check(hwnd, false, true, None); }
pub(crate) unsafe fn schedule_secondary_pos_check(hwnd: HWND) {
    request_work_area_check(null_mut(), false, false, (!hwnd.is_null()).then_some(hwnd as isize));
}

pub(super) unsafe fn schedule_deferred_place(hwnd: HWND) {
    if CLOSING.load(Relaxed) { return; }
    WORK_AREA_SCHED.with_borrow_mut(|s| s.deferred_place = true);
    request_work_area_check(hwnd, false, false, None);
}

pub(crate) unsafe fn schedule_deferred_sync() {
    if CLOSING.load(Relaxed) { return; }
    WORK_AREA_SCHED.with_borrow_mut(|s| s.deferred_sync = true);
    request_work_area_check(main_bar_hwnd(), false, false, None);
}

pub(crate) unsafe fn cancel_work_area_check(hwnd: HWND) {
    if WORK_AREA_SCHED.with_borrow_mut(WorkAreaSchedule::cancel) && !hwnd.is_null() {
        KillTimer(hwnd, WORK_AREA_TIMER);
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum PosDispatch {
    None,
    FixDrift { force_main_place: bool },
    PlaceMain,
    RepairSecondary,
}

fn dispatch_mode(action: &PosAction) -> PosDispatch {
    if action.fix_drift || action.force_sync {
        PosDispatch::FixDrift { force_main_place: action.place_main }
    } else if action.place_main {
        PosDispatch::PlaceMain
    } else if !action.secondary_hwnds.is_empty() {
        PosDispatch::RepairSecondary
    } else {
        PosDispatch::None
    }
}

pub(crate) unsafe fn on_work_area_timer(hwnd: HWND) {
    // A nested message pump must not probe, consume, or invalidate an in-flight reservation.
    if placing() || second::syncing() { return; }
    let due = match WORK_AREA_SCHED.with_borrow_mut(|s| s.on_timer(CLOSING.load(Relaxed), now_ms())) {
        TimerDecision::Ignore => return,
        TimerDecision::Cancel => { if !hwnd.is_null() { KillTimer(hwnd, WORK_AREA_TIMER); } return; }
        TimerDecision::Run(due) => due,
    };
    KillTimer(hwnd, WORK_AREA_TIMER);
    let _guard = RunGuard(hwnd);
    let decision = decide_pos_action(due, work_area_drifted_now(), || main_pos_changed(hwnd), |dirty| second::probe_bars(dirty));
    if decision.deferred_primary || !decision.deferred_secondary.is_empty() {
        WORK_AREA_SCHED.with_borrow_mut(|s| s.requeue_deferred(decision.deferred_primary, &decision.deferred_secondary));
    }
    let action = decision.action;
    if !action.any() { return; }
    if !may_fix_drift() {
        WORK_AREA_SCHED.with_borrow_mut(|s| s.requeue_rate_limited(action));
        return;
    }
    match dispatch_mode(&action) {
        PosDispatch::None => {}
        PosDispatch::FixDrift { force_main_place } => {
            fix_work_area_drift_inner(hwnd, &action.secondary_hwnds, force_main_place, action.force_sync);
        }
        PosDispatch::PlaceMain => {
            explorer_appbar::invalidate_pos(hwnd);
            place(hwnd);
        }
        PosDispatch::RepairSecondary => {
            second::repair_work_areas(&action.secondary_hwnds);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn work_area_schedule_coalesces_filters_stale_ticks_and_guards_reentrancy() {
        let mut s = WorkAreaSchedule::new();
        // First request arms; repeat ABN_POSCHANGED and SPI_SETWORKAREA coalesce without re-arming.
        assert!(s.request(false, true, None));
        s.mark_armed(true, 1_000);
        assert!(!s.request(false, false, Some(20)));
        assert!(!s.request(false, false, Some(20)));
        assert!(!s.request(true, false, Some(30)));

        // Queued old WM_TIMER arriving before due_ms is ignored and preserves pending flags and due_ms.
        assert_eq!(s.on_timer(false, 1_050), TimerDecision::Ignore);
        assert_eq!(s.on_timer(false, 1_119), TimerDecision::Ignore);
        assert_eq!(s.due_ms, Some(1_120));
        assert!(s.has_pending());

        // Reaching due_ms consumes all flags and enters running state.
        assert_eq!(
            s.on_timer(false, 1_120),
            TimerDecision::Run(WorkAreaDue { check_drift: true, primary_pos: true, secondary_hwnds: vec![20, 30], ..WorkAreaDue::default() })
        );
        assert!(s.running);
        assert_eq!(s.due_ms, None);

        // Nested WM_TIMER during execution is ignored while new requests accumulate and re-arm on exit.
        assert!(!s.request(false, true, None));
        assert_eq!(s.on_timer(false, 2_000), TimerDecision::Ignore);
        assert!(s.primary_pos);
        assert!(s.finish_running());
        assert!(!s.running);

        // Unchanged query probes must not consume drift_gate.
        let mut gate_calls = 0;
        let dec = decide_pos_action(
            WorkAreaDue { check_drift: false, primary_pos: true, secondary_hwnds: vec![20, 30], ..WorkAreaDue::default() },
            false,
            || explorer_appbar::ProbeResult::Unchanged,
            |_| (Vec::new(), Vec::new()),
        );
        if dec.action.any() { gate_calls += 1; }
        assert_eq!(gate_calls, 0);
        assert!(!dec.action.any());
    }

    #[test]
    fn work_area_schedule_keeps_rate_limited_and_failed_arm_for_fallback() {
        let mut s = WorkAreaSchedule::new();
        assert!(s.request(false, true, None));
        s.mark_armed(true, 500);
        let due = s.on_timer(false, 650);
        assert_eq!(due, TimerDecision::Run(WorkAreaDue { check_drift: false, primary_pos: true, secondary_hwnds: Vec::new(), ..WorkAreaDue::default() }));
        // Rate-limited action stays queued in verified lists for the 1 s fallback without spinning every 150 ms.
        let act = PosAction { force_sync: false, fix_drift: false, place_main: true, secondary_hwnds: vec![20, 30] };
        s.requeue_rate_limited(act);
        assert!(!s.finish_running());
        assert!(s.verified_primary && s.verified_secondary == vec![20, 30] && s.rate_limited);
        assert!(!s.primary_pos && s.secondary_hwnds.is_empty());
        assert_eq!(s.due_ms, None);
        assert!(!s.request(true, false, None));

        // Closing cancels and clears all pending work.
        assert_eq!(s.on_timer(true, 900), TimerDecision::Cancel);
        assert!(!s.has_pending());
        assert!(!s.rate_limited);

        // SetTimer failure leaves due_ms=None while keeping pending flags for the 1 s fallback.
        assert!(s.request(false, true, None));
        s.mark_armed(false, 1_000);
        assert_eq!(s.due_ms, None);
        assert!(s.has_pending());
        assert_eq!(s.on_timer(false, 2_000), TimerDecision::Ignore);
    }

    #[test]
    fn stale_tick_after_second_mark_armed_is_ignored_without_clearing_state() {
        let mut s = WorkAreaSchedule::new();
        assert!(s.request(false, true, None));
        s.mark_armed(true, 1_000);
        assert_eq!(
            s.on_timer(false, 1_120),
            TimerDecision::Run(WorkAreaDue { check_drift: false, primary_pos: true, secondary_hwnds: Vec::new(), ..WorkAreaDue::default() })
        );
        assert!(!s.finish_running());

        assert!(s.request(false, false, Some(20)));
        s.mark_armed(true, 1_200);
        assert_eq!(s.on_timer(false, 1_210), TimerDecision::Ignore);
        assert_eq!(s.due_ms, Some(1_320));
        assert_eq!(s.secondary_hwnds, vec![20]);
        assert!(!s.running);
    }

    #[test]
    fn three_monitors_only_passes_changed_secondary_hwnd_without_touching_others() {
        let mut s = WorkAreaSchedule::new();
        assert!(s.request(false, false, Some(102)));
        s.mark_armed(true, 1_000);
        assert!(!s.request(false, false, Some(103)));
        assert!(!s.request(false, false, Some(102)));
        let TimerDecision::Run(due) = s.on_timer(false, 1_150) else { panic!("expected run") };
        assert_eq!(due.secondary_hwnds, vec![102, 103]);

        // Only bar 103 actually moved; bar 101 (primary) and 102 remain untouched.
        let mut probed = Vec::new();
        let dec = decide_pos_action(due, false, || panic!("primary not due"), |list| {
            probed.extend_from_slice(list);
            (list.iter().copied().filter(|&h| h == 103).collect(), Vec::new())
        });
        assert_eq!(probed, vec![102, 103]);
        assert!(!dec.action.place_main);
        assert!(!dec.action.fix_drift);
        assert_eq!(dec.action.secondary_hwnds, vec![103]);
        assert!(dec.action.any());
        // Rate-limiting re-queues only the verified changed HWND so unchanged bars stay dropped.
        s.requeue_rate_limited(dec.action);
        assert!(s.secondary_hwnds.is_empty());
        assert_eq!(s.verified_secondary, vec![103]);
    }

    #[test]
    fn pause_keeps_deferred_secondary_for_fallback_without_spinning() {
        let mut slots = explorer_appbar::TestSlots::new(10, 100);
        let mb = [1920, 0, 3840, 1080];
        let mc = [-1920, 0, 0, 1080];
        let (hb, hc) = (102isize, 103isize);
        slots.set_positioned(hb, mb, [1920, 1032, 3840, 1080]);
        slots.set_positioned(hc, mc, [-1920, 1032, 0, 1080]);

        let sched = RefCell::new(WorkAreaSchedule::new());
        assert!(sched.borrow_mut().request(false, false, Some(hb)));
        sched.borrow_mut().mark_armed(true, 1_000);
        assert!(!sched.borrow_mut().request(false, false, Some(hc)));
        let TimerDecision::Run(due) = sched.borrow_mut().on_timer(false, 1_150) else { panic!("expected run") };

        // B times out during ABM_QUERYPOS, opening the 2 s same-PID pause; C returns Deferred in the same batch.
        let dec = decide_pos_action(due, false, || panic!("primary not due"), |dirty| {
            let mut ch = Vec::new();
            let mut def = Vec::new();
            for &h in dirty {
                if let Some(res) = slots.probe_skip(h, 1_450) {
                    if res == ProbeResult::Changed { ch.push(h); }
                    else if res == ProbeResult::Deferred { def.push(h); }
                } else if h == hb {
                    slots.note_timeout(hb, mb, 1_450);
                }
            }
            (ch, def)
        });
        assert!(!dec.action.any());
        assert_eq!(dec.deferred_secondary, vec![hc]);
        sched.borrow_mut().requeue_deferred(dec.deferred_primary, &dec.deferred_secondary);
        assert!(!sched.borrow_mut().finish_running());
        assert_eq!(sched.borrow().secondary_hwnds, vec![hc]);
        assert!(sched.borrow().rate_limited);

        // During pause (t = 2_450), 1 s fallback returns false and retains C without treating it as dirty.
        assert!(!probe_fallback_in(&sched, || false, || ProbeResult::Unchanged, |dirty| {
            assert_eq!(dirty, &[hc]);
            let mut def = Vec::new();
            if slots.probe_skip(hc, 2_450) == Some(ProbeResult::Deferred) { def.push(hc); }
            (Vec::new(), def)
        }));
        assert_eq!(sched.borrow().secondary_hwnds, vec![hc]);
        assert_eq!(sched.borrow_mut().take_verified_fallback(), None);

        // Once pause expires (t = 3_450), 1 s fallback probes C -> Changed -> verified [C].
        assert!(probe_fallback_in(&sched, || false, || ProbeResult::Unchanged, |dirty| {
            assert_eq!(dirty, &[hc]);
            assert_eq!(slots.probe_skip(hc, 3_450), None);
            (vec![hc], Vec::new())
        }));
        assert_eq!(sched.borrow_mut().take_verified_fallback(), Some((false, vec![hc], false)));
        assert!(!sched.borrow().rate_limited);
    }

    #[test]
    fn failed_set_timer_with_drift_does_not_mark_unchanged_bars_dirty() {
        use explorer_appbar::ProbeResult;
        let mut s = WorkAreaSchedule::new();
        assert!(s.request(false, true, Some(103)));
        s.mark_armed(false, 1_000);
        assert_eq!(s.due_ms, None);
        assert!(s.has_pending());

        // Even while B is drifting, 1 s fallback probes raw notifications and drops Unchanged main and C.
        assert_eq!(s.take_unarmed_raw(), Some((true, vec![103])));
        assert!(!s.finish_fallback_probe(ProbeResult::Unchanged, &[], &[]));
        assert_eq!(s.take_verified_fallback(), None);
        assert!(!s.has_pending());
        assert!(!s.rate_limited);
    }

    #[test]
    fn simultaneous_drift_and_primary_pos_change_uses_unified_recovery() {
        // Explorer restart / drift coinciding with a primary ABN_POSCHANGED must keep the drift path
        // (SPI retry, appbar_new, hide_taskbar) while forcing a single main-bar re-place.
        let both = decide_pos_action(
            WorkAreaDue { check_drift: true, primary_pos: true, secondary_hwnds: vec![102], ..WorkAreaDue::default() },
            true,
            || ProbeResult::Changed,
            |list| (list.to_vec(), Vec::new()),
        );
        assert!(both.action.fix_drift && both.action.place_main);
        assert_eq!(dispatch_mode(&both.action), PosDispatch::FixDrift { force_main_place: true });

        let verified_both = decide_pos_action(
            WorkAreaDue { check_drift: true, verified_primary: true, ..WorkAreaDue::default() },
            true,
            || panic!("verified primary must not re-probe"),
            |_| panic!("no secondary due"),
        );
        assert_eq!(dispatch_mode(&verified_both.action), PosDispatch::FixDrift { force_main_place: true });

        assert_eq!(
            dispatch_mode(&PosAction { force_sync: false, fix_drift: true, place_main: false, secondary_hwnds: vec![102] }),
            PosDispatch::FixDrift { force_main_place: false }
        );
        assert_eq!(
            dispatch_mode(&PosAction { force_sync: false, fix_drift: false, place_main: true, secondary_hwnds: vec![102] }),
            PosDispatch::PlaceMain
        );
        assert_eq!(
            dispatch_mode(&PosAction { force_sync: false, fix_drift: false, place_main: false, secondary_hwnds: vec![102] }),
            PosDispatch::RepairSecondary
        );
        assert_eq!(
            dispatch_mode(&PosAction { force_sync: false, fix_drift: false, place_main: false, secondary_hwnds: Vec::new() }),
            PosDispatch::None
        );
    }

    #[test]
    fn repeated_geometry_reentry_runs_twice_then_survives_timer_and_unarmed_fallback() {
        for place in [true, false] {
            let (busy, pending) = (Cell::new(false), Cell::new(false));
            let mut calls = 0;
            let mut sched = WorkAreaSchedule::new();
            run_bounded(&busy, &pending, || {
                calls += 1;
                run_bounded(&busy, &pending, || panic!("nested pass"), || panic!("nested defer"));
            }, || {
                assert!(!busy.get());
                sched.deferred_place = place;
                sched.deferred_sync = !place;
            });
            assert_eq!(calls, 2);
            assert!(sched.has_pending());
            let fallback = RefCell::new(sched.clone());
            sched.mark_armed(true, 1000);
            let TimerDecision::Run(due) = sched.on_timer(false, 1150) else { panic!("missing timer") };
            let decision = decide_pos_action(due, false, || panic!("no main probe"), |_| panic!("no panel probe"));
            assert!(decision.action.any());
            assert_eq!(decision.action.place_main, place);
            assert_eq!(decision.action.force_sync, !place);
            assert!(!decision.action.fix_drift);
            sched.requeue_rate_limited(decision.action);
            assert!(!sched.finish_running());
            assert_eq!(sched.take_verified_fallback(), Some((place, Vec::new(), !place)));
            fallback.borrow_mut().mark_armed(false, 2000);
            assert!(probe_fallback_in(&fallback, || false, || panic!("unexpected query"), |_| panic!("unexpected query")));
            assert_eq!(fallback.borrow_mut().take_verified_fallback(), Some((place, Vec::new(), !place)));
            assert!(!fallback.borrow().has_pending());
        }
    }
}
