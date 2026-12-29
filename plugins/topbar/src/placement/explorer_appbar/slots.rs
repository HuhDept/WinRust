//! Six-state direct AppBar slot machine and Explorer timeout backoff (pure logic, host-testable).

use super::transport::{SendErr, SendOutcome, rect_thickness};

const TIMEOUT_BACKOFF_MS: [u64; 4] = [2_000, 5_000, 15_000, 30_000];
pub(super) const MAX_SHARED_TIMEOUTS: u32 = 4;
pub(super) const MAX_REMOVE_TIMEOUTS: u32 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum SlotState {
    Registered,
    Positioned(u32, [i32; 4]),
    Released,
    Deferred,
    Unknown,
    PendingRemove,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) struct BarSlot {
    pub(super) hwnd: isize,
    pub(super) mon: [i32; 4],
    pub(super) state: SlotState,
    pub(super) fail_count: u32,
    pub(super) retry_after_ms: u64,
    pub(super) remove_timeouts: u32,
    pub(super) remove_retry_after_ms: u64,
}

impl BarSlot {
    pub(super) fn new(hwnd: isize, mon: [i32; 4], state: SlotState) -> Self {
        Self { hwnd, mon, state, fail_count: 0, retry_after_ms: 0, remove_timeouts: 0, remove_retry_after_ms: 0 }
    }
}

fn slot_backoff_active(slot: BarSlot, now: u64) -> bool { slot.fail_count > 0 && now < slot.retry_after_ms }

pub(super) fn remove_blocked(slot: BarSlot, now: u64) -> bool {
    slot.remove_timeouts >= MAX_REMOVE_TIMEOUTS || (slot.remove_timeouts > 0 && now < slot.remove_retry_after_ms)
}

#[derive(Default)]
pub(super) struct Slots {
    pub(super) tray: isize,
    pub(super) tray_pid: u32,
    pub(super) bars: Vec<BarSlot>,
    pub(super) pid_shared_timeouts: u32,
    pub(super) probe_after_ms: u64,
}

impl Slots {
    pub(super) fn sync_tray(&mut self, tray: isize, tray_pid: u32) {
        if self.tray_pid != tray_pid {
            self.tray = tray;
            self.tray_pid = tray_pid;
            self.bars.clear();
            self.pid_shared_timeouts = 0;
            self.probe_after_ms = 0;
        } else if self.tray != tray {
            self.tray = tray;
            self.bars.clear();
        }
    }

    pub(super) fn clear_if_pid(&mut self, gone_pid: u32) {
        if gone_pid == 0 || self.tray_pid == gone_pid {
            *self = Self::default();
        }
    }

    pub(super) fn shared_budget_exhausted(&self) -> bool { self.pid_shared_timeouts >= MAX_SHARED_TIMEOUTS }
    pub(super) fn probe_paused(&self, now: u64) -> bool { now < self.probe_after_ms }
    pub(super) fn slot_in_backoff(&self, hwnd: isize, now: u64) -> bool {
        self.shared_budget_exhausted() || self.slot(hwnd).is_some_and(|s| slot_backoff_active(s, now))
    }
    fn slot_needs_recovery(&self, b: BarSlot, now: u64) -> bool {
        match b.state {
            SlotState::Deferred | SlotState::Unknown => !self.shared_budget_exhausted()
                && !self.probe_paused(now)
                && !slot_backoff_active(b, now)
                && (b.remove_timeouts == 0 || !remove_blocked(b, now)),
            SlotState::PendingRemove => !remove_blocked(b, now),
            SlotState::Registered | SlotState::Positioned(..) | SlotState::Released => false,
        }
    }
    pub(super) fn needs_recovery(&self, now: u64) -> bool { self.bars.iter().any(|&b| self.slot_needs_recovery(b, now)) }
    pub(super) fn hwnd_needs_recovery(&self, hwnd: isize, now: u64) -> bool {
        self.slot(hwnd).is_some_and(|b| self.slot_needs_recovery(b, now))
    }
    fn slot_mut(&mut self, hwnd: isize, mon: [i32; 4]) -> &mut BarSlot {
        if let Some(idx) = self.bars.iter().position(|b| b.hwnd == hwnd) { &mut self.bars[idx] }
        else { self.bars.push(BarSlot::new(hwnd, mon, SlotState::Unknown)); self.bars.last_mut().expect("just pushed") }
    }

    pub(super) fn note_slot_timeout(&mut self, hwnd: isize, mon: [i32; 4], now: u64, shared: bool) {
        let slot = self.slot_mut(hwnd, mon);
        let idx = (slot.fail_count as usize).min(TIMEOUT_BACKOFF_MS.len() - 1);
        slot.fail_count = slot.fail_count.saturating_add(1);
        slot.retry_after_ms = now.saturating_add(TIMEOUT_BACKOFF_MS[idx]);
        slot.state = SlotState::Unknown;
        self.probe_after_ms = self.probe_after_ms.max(now.saturating_add(TIMEOUT_BACKOFF_MS[0]));
        if shared {
            self.pid_shared_timeouts = self.pid_shared_timeouts.saturating_add(1);
        }
    }

    pub(super) fn note_remove_timeout(&mut self, hwnd: isize, mon: [i32; 4], now: u64, next: SlotState) {
        let slot = self.slot_mut(hwnd, mon);
        slot.remove_timeouts = slot.remove_timeouts.saturating_add(1);
        slot.remove_retry_after_ms = now.saturating_add(TIMEOUT_BACKOFF_MS[0]);
        slot.state = next;
    }

    pub(super) fn note_remove_failed(&mut self, hwnd: isize, mon: [i32; 4], next: SlotState) {
        let slot = self.slot_mut(hwnd, mon);
        slot.remove_timeouts = MAX_REMOVE_TIMEOUTS;
        slot.state = next;
    }

    pub(super) fn note_slot_ok(&mut self, hwnd: isize) {
        if let Some(slot) = self.bars.iter_mut().find(|b| b.hwnd == hwnd) {
            slot.fail_count = 0;
            slot.retry_after_ms = 0;
            slot.remove_timeouts = 0;
            slot.remove_retry_after_ms = 0;
        }
    }

    pub(super) fn slot(&self, hwnd: isize) -> Option<BarSlot> {
        self.bars.iter().copied().find(|b| b.hwnd == hwnd)
    }

    pub(super) fn slot_on_monitor(&self, hwnd: isize, mon: [i32; 4]) -> bool {
        self.bars.iter().any(|b| b.hwnd == hwnd && b.mon == mon && matches!(b.state, SlotState::Positioned(..)))
    }

    pub(super) fn is_registered(&self, hwnd: isize) -> bool {
        matches!(self.slot(hwnd).map(|b| b.state), Some(SlotState::Registered | SlotState::Positioned(..)))
    }

    pub(super) fn set_state(&mut self, hwnd: isize, mon: [i32; 4], state: SlotState) {
        if let Some(slot) = self.bars.iter_mut().find(|b| b.hwnd == hwnd) {
            slot.mon = mon;
            slot.state = state;
        } else {
            self.bars.push(BarSlot::new(hwnd, mon, state));
        }
    }

    pub(super) fn remove(&mut self, hwnd: isize) -> Option<BarSlot> {
        let idx = self.bars.iter().position(|b| b.hwnd == hwnd)?;
        Some(self.bars.swap_remove(idx))
    }

    pub(super) fn invalidate_pos(&mut self, hwnd: isize) {
        if let Some(slot) = self.bars.iter_mut().find(|b| b.hwnd == hwnd) {
            if matches!(slot.state, SlotState::Positioned(..)) {
                slot.state = SlotState::Registered;
            }
        }
    }

    pub(super) fn invalidate_for_fallback(&mut self, hwnd: isize) {
        match self.slot(hwnd).map(|s| s.state) {
            Some(SlotState::Released) => { self.remove(hwnd); }
            Some(SlotState::Positioned(..)) => self.invalidate_pos(hwnd),
            _ => {}
        }
    }

    pub(super) fn clear_cache(&mut self) {
        for slot in &mut self.bars {
            if matches!(slot.state, SlotState::Positioned(..)) {
                slot.state = SlotState::Registered;
            }
        }
    }

    pub(super) fn manages_hwnd(&self, hwnd: isize) -> bool {
        self.bars.iter().any(|b| b.hwnd == hwnd && matches!(b.state, SlotState::Positioned(..)))
    }

    pub(super) fn ensure_registered_with(
        &mut self,
        tray: isize,
        pid: u32,
        hwnd: isize,
        mon: [i32; 4],
        mut now: impl FnMut() -> u64,
        mut send: impl FnMut(u32) -> SendOutcome,
    ) -> bool {
        use windows_sys::Win32::UI::Shell::{ABM_NEW, ABM_REMOVE};
        let t = now();
        self.sync_tray(tray, pid);
        if self.is_registered(hwnd) { return true; }
        if self.slot(hwnd).is_some_and(|s| s.state == SlotState::PendingRemove) { self.set_state(hwnd, mon, SlotState::Unknown); }
        if self.slot_in_backoff(hwnd, t) { return false; }
        if self.probe_paused(t) {
            if let Some(slot) = self.bars.iter_mut().find(|b| b.hwnd == hwnd) {
                slot.mon = mon;
                if slot.state == SlotState::Released { slot.state = SlotState::Deferred; }
            } else {
                self.bars.push(BarSlot::new(hwnd, mon, SlotState::Deferred));
            }
            return false;
        }
        match send(ABM_NEW) {
            SendOutcome::Ok => { self.set_state(hwnd, mon, SlotState::Registered); true }
            SendOutcome::TimedOut => { self.note_slot_timeout(hwnd, mon, now(), false); false }
            SendOutcome::Failed => {
                if self.slot(hwnd).is_some_and(|s| remove_blocked(s, t)) { return false; }
                match send(ABM_REMOVE) {
                    SendOutcome::TimedOut => { self.note_remove_timeout(hwnd, mon, now(), SlotState::Unknown); false }
                    SendOutcome::Failed => { self.note_remove_failed(hwnd, mon, SlotState::Unknown); false }
                    SendOutcome::Ok => match send(ABM_NEW) {
                        SendOutcome::Ok => { self.set_state(hwnd, mon, SlotState::Registered); true }
                        SendOutcome::TimedOut => { self.note_slot_timeout(hwnd, mon, now(), false); false }
                        SendOutcome::Failed => { self.remove(hwnd); false }
                    },
                }
            }
        }
    }

    /// Runs `ABM_QUERYPOS` and (unless cached and covered) `ABM_SETPOS`; only that slot resets on success.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn sync_pos_with(
        &mut self,
        hwnd: isize,
        mon: [i32; 4],
        code: u32,
        strip: i32,
        mut now: impl FnMut() -> u64,
        query: impl FnOnce() -> Result<[i32; 4], SendErr>,
        clamp: impl Fn([i32; 4]) -> [i32; 4],
        mut covered: impl FnMut([i32; 4]) -> bool,
        setpos: impl FnOnce([i32; 4]) -> Result<[i32; 4], SendErr>,
        drop_failed: impl FnOnce(&mut Self),
    ) -> Option<[i32; 4]> {
        let t = now();
        if self.probe_paused(t) {
            if let Some(SlotState::Positioned(prev_code, prev_rc)) = self.slot(hwnd).filter(|b| b.mon == mon).map(|b| b.state) {
                if prev_code == code && rect_thickness(code, prev_rc) == strip && covered(prev_rc) {
                    return Some(prev_rc);
                }
            }
        }
        if self.slot_in_backoff(hwnd, t) {
            if self.slot(hwnd).is_some_and(|b| matches!(b.state, SlotState::Positioned(prev_code, _) if b.mon != mon || prev_code != code)) {
                self.invalidate_pos(hwnd);
            }
            return None;
        }
        if self.probe_paused(t) {
            self.set_state(hwnd, mon, SlotState::Unknown);
            return None;
        }
        let queried = match query() {
            Ok(rc) => rc,
            Err(SendErr::TimedOut) => { self.note_slot_timeout(hwnd, mon, now(), true); return None; }
            Err(SendErr::Failed) => { drop_failed(self); return None; }
        };
        let want = clamp(queried);
        let cached = self.slot(hwnd).is_some_and(|slot| slot.mon == mon && slot.state == SlotState::Positioned(code, want));
        if cached && covered(want) {
            self.note_slot_ok(hwnd);
            return Some(want);
        }
        let applied = match setpos(want) {
            Ok(rc) => { self.note_slot_ok(hwnd); rc }
            Err(SendErr::TimedOut) => { self.note_slot_timeout(hwnd, mon, now(), true); return None; }
            Err(SendErr::Failed) => { drop_failed(self); return None; }
        };
        let final_rc = clamp(applied);
        self.set_state(hwnd, mon, SlotState::Positioned(code, final_rc));
        Some(final_rc)
    }

    pub(super) fn release_bar_with(
        &mut self,
        hwnd: isize,
        alive: bool,
        mut now: impl FnMut() -> u64,
        mut send_remove: impl FnMut() -> SendOutcome,
    ) -> bool {
        let Some(slot) = self.slot(hwnd) else { return false };
        if slot.state == SlotState::Deferred { self.remove(hwnd); return false; }
        if !alive { return false; }
        if slot.state == SlotState::Released { return true; }
        if remove_blocked(slot, now()) { self.set_state(hwnd, slot.mon, SlotState::PendingRemove); return false; }
        match send_remove() {
            SendOutcome::Ok => { self.note_slot_ok(hwnd); self.set_state(hwnd, slot.mon, SlotState::Released); true }
            SendOutcome::TimedOut => { self.note_remove_timeout(hwnd, slot.mon, now(), SlotState::PendingRemove); false }
            SendOutcome::Failed => { self.note_remove_failed(hwnd, slot.mon, SlotState::PendingRemove); false }
        }
    }
}
