use super::*;

#[test]
fn pack_appbar_msg_matches_wire_parser() {
    let d = pack_appbar_msg(0x8001_0042, 0x8001, ABE_BOTTOM, [-1920, 1032, 0, 1080], ABM_SETPOS, 0x1234_5678, 999);
    let parsed = crate::tray::appbar::parse_appbar_msg(&d).expect("valid APPBARMSGDATAV2");
    assert_eq!(parsed.cb_size, transport::APPBAR_DATA_V2_SIZE);
    assert_eq!(parsed.hwnd, 0x8001_0042);
    assert_eq!(parsed.callback, 0x8001);
    assert_eq!(parsed.edge, ABE_BOTTOM);
    assert_eq!(parsed.rc, [-1920, 1032, 0, 1080]);
    assert_eq!(parsed.message, ABM_SETPOS);
    assert_eq!(parsed.shared, 0x1234_5678);
    assert_eq!(parsed.pid, 999);
}

#[test]
fn same_hwnd_with_new_explorer_pid_resets_slots_and_backoff() {
    let mut s = Slots::default();
    let m1 = [0, 0, 1920, 1080];
    s.sync_tray(100, 1000);
    s.set_state(1, m1, SlotState::Positioned(ABE_BOTTOM, [0, 1032, 1920, 1080]));
    s.note_slot_timeout(1, m1, 500, true);
    assert!(s.slot_in_backoff(1, 600));
    assert!(!s.is_registered(1));

    // Same HWND reused by a restarted Explorer PID must drop slots and backoff and re-register.
    let mut msgs = Vec::new();
    let ok = s.ensure_registered_with(100, 2000, 1, m1, || 600, |m| { msgs.push(m); SendOutcome::Ok });
    assert!(ok);
    assert_eq!(msgs, vec![ABM_NEW]);
    assert_eq!(s.pid_shared_timeouts, 0);
    assert_eq!(s.probe_after_ms, 0);
    assert_eq!(s.slot(1).map(|b| (b.state, b.fail_count, b.retry_after_ms)), Some((SlotState::Registered, 0, 0)));
}

#[test]
fn remove_timeout_is_decoupled_from_shared_budget_and_abm_new_backs_off() {
    let mut s = Slots::default();
    let m1 = [0, 0, 1920, 1080];
    s.sync_tray(100, 1000);
    s.set_state(1, m1, SlotState::Positioned(ABE_BOTTOM, [0, 1032, 1920, 1080]));
    assert!(!s.release_bar_with(1, true, || 1000, || SendOutcome::TimedOut));
    let slot = s.slot(1).expect("slot kept");
    assert_eq!(slot.state, SlotState::PendingRemove);
    assert_eq!(slot.remove_timeouts, 1);
    assert!(remove_blocked(slot, 2999));
    assert!(!remove_blocked(slot, 3000));
    assert_eq!(s.pid_shared_timeouts, 0);
    assert!(!s.slot_in_backoff(1, 2999));

    // ABM_NEW timeout backoff sequence: 2s, 5s, 15s, 30s, capped at 30s, without burning shared budget.
    let mut b = Slots::default();
    b.sync_tray(100, 1000);
    for (now, expected_wait) in [(0, 2_000), (10, 5_000), (20, 15_000), (30, 30_000), (40, 30_000)] {
        b.note_slot_timeout(1, m1, now, false);
        assert_eq!(b.slot(1).unwrap().retry_after_ms, now + expected_wait);
    }
    assert_eq!(b.pid_shared_timeouts, 0);
    b.note_slot_ok(1);
    assert_eq!(b.slot(1).unwrap().fail_count, 0);
    assert_eq!(b.slot(1).unwrap().retry_after_ms, 0);

    // ABM_NEW backoff suppresses new IPC until deadline; Unknown never hits the registered fast path.
    let mut r = Slots::default();
    r.sync_tray(100, 1000);
    r.note_slot_timeout(1, m1, 1000, false);
    let mut called = 0;
    assert!(!r.ensure_registered_with(100, 1000, 1, m1, || 2999, |_| { called += 1; SendOutcome::Ok }));
    assert_eq!(called, 0);
    let mut msgs = Vec::new();
    assert!(r.ensure_registered_with(100, 1000, 1, m1, || 3000, |m| { msgs.push(m); SendOutcome::Ok }));
    assert_eq!(msgs, vec![ABM_NEW]);
    assert_eq!(r.slot(1).map(|x| (x.state, x.fail_count)), Some((SlotState::Registered, 1)));
}

#[test]
fn querypos_ok_with_setpos_timeout_escalates_backoff_until_budget_cap() {
    let mut s = Slots::default();
    let m1 = [0, 0, 1920, 1080];
    let want = [0, 1032, 1920, 1080];
    s.sync_tray(100, 1000);
    let mut now = 1_000u64;
    for (idx, expected_wait) in [2_000u64, 5_000, 15_000, 30_000].into_iter().enumerate() {
        assert!(s.ensure_registered_with(100, 1000, 1, m1, || now, |_| SendOutcome::Ok));
        let res = s.sync_pos_with(
            1, m1, ABE_BOTTOM, 48, || now,
            || Ok(want),
            |rc| rc,
            |_| true,
            |_| Err(SendErr::TimedOut),
            |_| unreachable!("timeout must not drop via ABM_REMOVE"),
        );
        assert_eq!(res, None);
        assert_eq!(s.pid_shared_timeouts, idx as u32 + 1);
        assert_eq!(s.slot(1).map(|b| b.state), Some(SlotState::Unknown));
        assert!(s.slot_in_backoff(1, now + expected_wait - 1));
        assert!(!s.needs_recovery(now + expected_wait - 1));
        now += expected_wait;
        if s.pid_shared_timeouts < MAX_SHARED_TIMEOUTS {
            assert!(!s.slot_in_backoff(1, now));
            assert!(s.needs_recovery(now));
        } else {
            // Budget exhausted: stop issuing new SHAllocShared IPC until Explorer restarts.
            assert!(s.shared_budget_exhausted());
            assert!(s.slot_in_backoff(1, now + 3_600_000));
            assert!(!s.needs_recovery(now + 3_600_000));
            let mut called = 0;
            assert!(!s.ensure_registered_with(100, 1000, 1, m1, || now + 3_600_000, |_| { called += 1; SendOutcome::Ok }));
            assert_eq!(called, 0);
        }
    }

    // Restarting Explorer resets the budget and allows immediate recovery.
    assert!(s.ensure_registered_with(100, 2000, 1, m1, || now, |_| SendOutcome::Ok));
    assert_eq!(s.pid_shared_timeouts, 0);
    assert!(!s.needs_recovery(now));

    // A full cached-and-covered hit or SETPOS Ok resets only that slot's backoff, keeping pid_shared_timeouts.
    s.note_slot_timeout(1, m1, now, true);
    s.set_state(1, m1, SlotState::Positioned(ABE_BOTTOM, want));
    assert_eq!(
        s.sync_pos_with(1, m1, ABE_BOTTOM, 48, || now + 2_000, || Ok(want), |rc| rc, |_| true, |_| panic!("cache hit skips SETPOS"), |_| {}),
        Some(want)
    );
    assert_eq!(s.slot(1).unwrap().fail_count, 0);
    assert_eq!(s.pid_shared_timeouts, 1);
    s.note_slot_timeout(1, m1, now + 2_000, true);
    assert_eq!(
        s.sync_pos_with(1, m1, ABE_BOTTOM, 48, || now + 4_000, || Ok(want), |rc| rc, |_| false, |_| Ok(want), |_| {}),
        Some(want)
    );
    assert_eq!(s.slot(1).unwrap().fail_count, 0);
    assert_eq!(s.pid_shared_timeouts, 2);
}

#[test]
fn multi_slot_cache_hit_and_same_pid_hwnd_swap_preserve_shared_budget_and_pause() {
    let mut s = Slots::default();
    let m1 = [0, 0, 1920, 1080];
    let m2 = [1920, 0, 3840, 1080];
    let w1 = [0, 1032, 1920, 1080];
    let w2 = [1920, 1032, 3840, 1080];
    s.sync_tray(10, 100);
    s.set_state(1, m1, SlotState::Positioned(ABE_BOTTOM, w1));
    let mut now = 1_000u64;
    for (i, wait) in [2_000u64, 5_000, 15_000, 30_000].into_iter().enumerate() {
        assert_eq!(s.sync_pos_with(1, m1, ABE_BOTTOM, 48, || now, || Ok(w1), |r| r, |_| true, |_| panic!("cache hit"), |_| {}), Some(w1));
        assert!(s.ensure_registered_with(10, 100, 2, m2, || now, |_| SendOutcome::Ok));
        assert_eq!(s.sync_pos_with(2, m2, ABE_BOTTOM, 48, || now, || Ok(w2), |r| r, |_| true, |_| Err(SendErr::TimedOut), |_| {}), None);
        assert_eq!(s.pid_shared_timeouts, i as u32 + 1);
        assert!(s.probe_paused(now + 1_999));
        assert!(!s.probe_paused(now + 2_000));
        now += wait;
    }
    assert!(s.shared_budget_exhausted());
    assert!(!s.needs_recovery(now + 3_600_000));
    assert!(s.slot_in_backoff(1, now + 3_600_000));

    // Same PID with a new Shell_TrayWnd HWND clears slots but keeps pid_shared_timeouts and probe_after_ms.
    let saved_probe = s.probe_after_ms;
    s.sync_tray(20, 100);
    assert!(s.bars.is_empty());
    assert_eq!(s.pid_shared_timeouts, MAX_SHARED_TIMEOUTS);
    assert_eq!(s.probe_after_ms, saved_probe);
    // Changing Explorer PID resets both pid_shared_timeouts and probe_after_ms.
    s.sync_tray(20, 200);
    assert_eq!(s.pid_shared_timeouts, 0);
    assert_eq!(s.probe_after_ms, 0);

    // Non-zero pid_shared_timeouts with only Released/Positioned slots never triggers recovery.
    s.note_slot_timeout(9, m1, now, true);
    s.remove(9);
    s.set_state(1, m1, SlotState::Released);
    s.set_state(2, m2, SlotState::Positioned(ABE_BOTTOM, w2));
    assert_eq!(s.pid_shared_timeouts, 1);
    assert!(!s.needs_recovery(now + 60_000));
}

#[test]
fn direct_remove_runs_after_shared_budget_exhausted_and_bounds_remove_timeouts() {
    let mut s = Slots::default();
    let m1 = [0, 0, 1920, 1080];
    let m2 = [1920, 0, 3840, 1080];
    s.sync_tray(10, 100);
    for i in 0..MAX_SHARED_TIMEOUTS {
        s.note_slot_timeout(1, m1, 1_000 + i as u64 * 30_000, true);
    }
    assert!(s.shared_budget_exhausted());
    assert_eq!(s.slot(1).map(|b| b.state), Some(SlotState::Unknown));

    let mut removes = 0;
    assert!(s.release_bar_with(1, true, || 200_000, || { removes += 1; SendOutcome::Ok }));
    assert_eq!(removes, 1);
    assert_eq!(s.slot(1).map(|b| b.state), Some(SlotState::Released));
    assert_eq!(s.pid_shared_timeouts, MAX_SHARED_TIMEOUTS);

    // ABM_REMOVE timeouts are bounded per slot and never increment pid_shared_timeouts.
    let mut r = Slots::default();
    r.sync_tray(10, 100);
    r.note_slot_timeout(1, m1, 100, true);
    r.set_state(2, m2, SlotState::Positioned(ABE_BOTTOM, [1920, 1032, 3840, 1080]));
    let mut calls = 0;
    assert!(!r.release_bar_with(2, true, || 1_000, || { calls += 1; SendOutcome::TimedOut }));
    assert_eq!(calls, 1);
    assert_eq!(r.slot(2).unwrap().remove_timeouts, 1);
    assert!(!r.release_bar_with(2, true, || 2_999, || { calls += 1; SendOutcome::TimedOut }));
    assert_eq!(calls, 1);
    assert!(!r.release_bar_with(2, true, || 3_000, || { calls += 1; SendOutcome::TimedOut }));
    assert_eq!(calls, 2);
    assert_eq!(r.slot(2).unwrap().remove_timeouts, MAX_REMOVE_TIMEOUTS);
    assert!(!r.release_bar_with(2, true, || 3_600_000, || { calls += 1; SendOutcome::Ok }));
    assert_eq!(calls, 2);
    assert_eq!(r.pid_shared_timeouts, 1);
}

#[test]
fn autohide_released_and_edge_change_fallback_prevent_stale_masking() {
    let mut s = Slots::default();
    let m1 = [0, 0, 1920, 1080];
    s.sync_tray(100, 1000);
    s.set_state(1, m1, SlotState::Positioned(ABE_BOTTOM, [0, 1032, 1920, 1080]));
    let mut removes = 0;
    assert!(s.release_bar_with(1, true, || 100, || { removes += 1; SendOutcome::Ok }));
    assert_eq!(removes, 1);
    assert_eq!(s.slot(1).map(|b| b.state), Some(SlotState::Released));
    assert!(!s.manages_hwnd(1));
    assert!(matches_slot(s.slot(1), true, m1, m1, m1, m1));
    assert!(!matches_slot(s.slot(1), false, m1, m1, m1, [0, 0, 1920, 1032]));

    // Repeated place() calls while auto-hidden must not re-send ABM_REMOVE.
    assert!(s.release_bar_with(1, true, || 200, || { removes += 1; SendOutcome::Ok }));
    assert_eq!(removes, 1);
    assert!(!s.is_registered(1));

    // Released -> SPI fallback -> autohide: invalidate_for_fallback drops Released so restore cannot be skipped.
    s.invalidate_for_fallback(1);
    assert!(s.slot(1).is_none());
    assert!(!s.release_bar_with(1, true, || 300, || { removes += 1; SendOutcome::Ok }));
    assert_eq!(removes, 1);
    assert!(!matches_slot(s.slot(1), true, m1, m1, m1, [0, 0, 1920, 1032]));

    // Positioned(Bottom) -> move to Top -> SPI fallback -> reset: downgrades to Registered so drift is detected.
    s.set_state(1, m1, SlotState::Positioned(ABE_BOTTOM, [0, 1032, 1920, 1080]));
    s.invalidate_for_fallback(1);
    assert_eq!(s.slot(1).map(|b| b.state), Some(SlotState::Registered));
    assert!(!s.manages_hwnd(1));
    assert!(!matches_slot(s.slot(1), true, m1, [0, 48, 1920, 1080], [0, 48, 1920, 1080], m1));
    assert!(!matches_slot(s.slot(1), true, m1, [0, 48, 1920, 1080], [0, 48, 1920, 1080], [0, 0, 1920, 1032]));

    // Deferred, Unknown, PendingRemove, and Registered keep their state and backoff counts on invalidate_for_fallback.
    for state in [SlotState::Deferred, SlotState::Unknown, SlotState::PendingRemove, SlotState::Registered] {
        let mut t = Slots::default();
        t.bars.push(BarSlot { hwnd: 5, mon: m1, state, fail_count: 2, retry_after_ms: 9_000, remove_timeouts: 1, remove_retry_after_ms: 8_000 });
        t.invalidate_for_fallback(5);
        assert_eq!(t.slot(5).map(|b| (b.state, b.fail_count, b.retry_after_ms, b.remove_timeouts, b.remove_retry_after_ms)), Some((state, 2, 9_000, 1, 8_000)));
    }
}

#[test]
fn main_autohide_move_with_secondary_unknown_matches_per_hwnd_and_monitor() {
    let m1 = [0, 0, 1920, 1080];
    let own = [0, 0, 1920, 1032];
    let mut s = Slots::default();
    s.sync_tray(100, 1000);
    // Main bar auto-hid on m1 (leaving Released); a new secondary bar on m1 is Unknown after timeout.
    s.set_state(1, m1, SlotState::Released);
    s.set_state(2, m1, SlotState::Unknown);
    let secondary_slot = s.slot(2).filter(|b| b.mon == m1);
    assert_eq!(secondary_slot.map(|b| b.state), Some(SlotState::Unknown));
    assert!(!matches_slot(secondary_slot, true, m1, own, own, m1), "old Released main must not mask Unknown secondary");
    assert!(matches_slot(s.slot(1).filter(|b| b.mon == m1), true, m1, m1, m1, m1));
    // Same hwnd on a different monitor must not match m1 after moving screens.
    assert!(!matches_slot(s.slot(1).filter(|b| b.mon == [1920, 0, 3840, 1080]), true, m1, own, own, m1));
}

#[test]
fn same_pid_timeout_pause_defers_unregistered_and_keeps_healthy_positioned_bars() {
    let mut s = Slots::default();
    let m1 = [0, 0, 1920, 1080];
    let m2 = [1920, 0, 3840, 1080];
    let m3 = [-1920, 0, 0, 1080];
    let w2 = [1920, 1032, 3840, 1080];
    s.sync_tray(10, 100);
    s.set_state(2, m2, SlotState::Positioned(ABE_BOTTOM, w2));

    // Monitor 1 times out -> sets probe_after_ms = 1_000 + 2_000 = 3_000.
    s.note_slot_timeout(1, m1, 1_000, true);
    assert_eq!(s.probe_after_ms, 3_000);
    assert_eq!(s.pid_shared_timeouts, 1);

    // Unregistered monitor 3 is Deferred with 0 IPC and 0 extra shared budget.
    let mut ipc = 0;
    assert!(!s.ensure_registered_with(10, 100, 3, m3, || 1_500, |_| { ipc += 1; SendOutcome::Ok }));
    assert_eq!(ipc, 0);
    assert_eq!(s.slot(3).map(|b| b.state), Some(SlotState::Deferred));
    assert_eq!(s.pid_shared_timeouts, 1);

    // A Released slot entering ensure_registered_with during pause also becomes Deferred with 0 IPC.
    s.set_state(4, m3, SlotState::Released);
    assert!(!s.ensure_registered_with(10, 100, 4, m3, || 1_500, |_| { ipc += 1; SendOutcome::Ok }));
    assert_eq!(ipc, 0);
    assert_eq!(s.slot(4).map(|b| b.state), Some(SlotState::Deferred));

    // Healthy Positioned bar 2 stays positioned with 0 IPC (and never touches a third-party AppBar when covered).
    assert_eq!(
        s.sync_pos_with(2, m2, ABE_BOTTOM, 48, || 1_500, || panic!("no query during pause"), |r| r, |_| true, |_| panic!("no setpos"), |_| panic!("no remove")),
        Some(w2)
    );
    assert_eq!(s.slot(2).map(|b| b.state), Some(SlotState::Positioned(ABE_BOTTOM, w2)));

    // Before deadline: neither Unknown nor Deferred asks for recovery; once expired, both do and re-register cleanly.
    assert!(!s.needs_recovery(2_999));
    assert!(!s.hwnd_needs_recovery(3, 2_999));
    assert!(s.needs_recovery(3_000));
    assert!(s.hwnd_needs_recovery(3, 3_000));
    assert!(s.ensure_registered_with(10, 100, 3, m3, || 3_000, |_| { ipc += 1; SendOutcome::Ok }));
    assert_eq!(ipc, 1);
    assert_eq!(s.slot(3).map(|b| b.state), Some(SlotState::Registered));

    // Deferred slot cleaned up via autohide release sends 0 IPC and returns false so caller cleans SPI.
    let mut removes = 0;
    assert!(!s.release_bar_with(4, true, || 1_600, || { removes += 1; SendOutcome::Ok }));
    assert_eq!(removes, 0);
    assert!(s.slot(4).is_none());

    // During pause, a registered-but-uncovered slot moves to Unknown without consuming shared budget.
    s.note_slot_timeout(1, m1, 4_000, false);
    assert_eq!(s.pid_shared_timeouts, 1);
    assert_eq!(
        s.sync_pos_with(2, m2, ABE_TOP, 48, || 4_500, || panic!("no query during pause"), |r| r, |_| false, |_| panic!("no setpos"), |_| {}),
        None
    );
    assert_eq!(s.slot(2).map(|b| b.state), Some(SlotState::Unknown));
    assert_eq!(s.pid_shared_timeouts, 1);
    // While in backoff after edge change, Positioned(Bottom) downgrades to Registered so stale direction cannot linger.
    s.set_state(5, m2, SlotState::Positioned(ABE_BOTTOM, w2));
    s.note_slot_timeout(5, m2, 4_500, false);
    s.set_state(5, m2, SlotState::Positioned(ABE_BOTTOM, w2));
    assert_eq!(
        s.sync_pos_with(5, m2, ABE_TOP, 48, || 4_600, || panic!("backed off"), |r| r, |_| false, |_| panic!("backed off"), |_| {}),
        None
    );
    assert_eq!(s.slot(5).map(|b| b.state), Some(SlotState::Registered));
}

#[test]
fn invalidate_pos_only_downgrades_positioned_and_preserves_backoff() {
    let m1 = [0, 0, 1920, 1080];
    let mut s = Slots::default();
    s.bars.push(BarSlot { hwnd: 1, mon: m1, state: SlotState::Positioned(ABE_BOTTOM, [0, 1032, 1920, 1080]), fail_count: 2, retry_after_ms: 9_000, remove_timeouts: 1, remove_retry_after_ms: 8_000 });
    s.invalidate_pos(1);
    assert_eq!(
        s.slot(1).map(|b| (b.state, b.fail_count, b.retry_after_ms, b.remove_timeouts, b.remove_retry_after_ms)),
        Some((SlotState::Registered, 2, 9_000, 1, 8_000))
    );
    for state in [SlotState::Registered, SlotState::Released, SlotState::Deferred, SlotState::Unknown, SlotState::PendingRemove] {
        let mut t = Slots::default();
        t.bars.push(BarSlot { hwnd: 2, mon: m1, state, fail_count: 1, retry_after_ms: 4_000, remove_timeouts: 1, remove_retry_after_ms: 5_000 });
        t.invalidate_pos(2);
        assert_eq!(
            t.slot(2).map(|b| (b.state, b.fail_count, b.retry_after_ms, b.remove_timeouts, b.remove_retry_after_ms)),
            Some((state, 1, 4_000, 1, 5_000))
        );
    }
}

#[test]
fn main_move_to_secondary_monitor_and_old_restore_rules() {
    let m1 = [0, 0, 1920, 1080];
    let m2 = [1920, 0, 3840, 1080];
    // Old monitor restore skips unplugged screens, same monitor, and Explorer-owned unstacked monitors.
    assert!(!reservation::should_restore_old_monitor(m1, m2, false, false, true, true, m1));
    assert!(!reservation::should_restore_old_monitor(m2, m2, true, false, true, true, m2));
    assert!(!reservation::should_restore_old_monitor(m1, m2, true, false, true, true, m1));
    // Must restore via SPI when legacy was active, Explorer did not own old, or a third-party AppBar remains.
    assert!(reservation::should_restore_old_monitor(m1, m2, true, true, true, true, m1));
    assert!(reservation::should_restore_old_monitor(m1, m2, true, false, false, true, m1));
    assert!(reservation::should_restore_old_monitor(m1, m2, true, false, true, false, m1));
    assert!(reservation::should_restore_old_monitor(m1, m2, true, false, true, true, [40, 0, 1920, 1080]));

    // After secondary bar on m2 is removed before main claims m2, only main remains on m2.
    let mut s = Slots::default();
    s.sync_tray(100, 1000);
    s.set_state(1, m1, SlotState::Positioned(ABE_BOTTOM, [0, 1032, 1920, 1080]));
    s.set_state(2, m2, SlotState::Positioned(ABE_BOTTOM, [1920, 1032, 3840, 1080]));
    s.remove(2);
    s.set_state(1, m2, SlotState::Positioned(ABE_BOTTOM, [1920, 1032, 3840, 1080]));
    assert_eq!(s.bars.iter().filter(|b| b.mon == m2).count(), 1);
    assert!(s.slot_on_monitor(1, m2));
}

#[test]
fn same_edge_appbar_and_last_third_party_exit_match_correctly() {
    let mon = [0, 0, 1920, 1080];
    let own = [0, 0, 1920, 1032];
    let stacked_same_edge = [0, 0, 1920, 992];
    let stacked_other_edge = [40, 0, 1920, 1032];
    let lost = [0, 0, 1920, 1080];
    let slot = Some(BarSlot::new(1, mon, SlotState::Positioned(ABE_BOTTOM, [0, 1032, 1920, 1080])));

    assert!(edge_covers(ABE_BOTTOM, own, stacked_same_edge));
    assert!(!edge_covers(ABE_BOTTOM, own, lost));
    assert!(edge_covers(ABE_LEFT, [60, 0, 1920, 1080], [100, 0, 1920, 1080]));
    assert!(!edge_covers(ABE_LEFT, [60, 0, 1920, 1080], [0, 0, 1920, 1080]));
    assert!(edge_covers(ABE_TOP, [0, 48, 1920, 1080], [0, 80, 1920, 1080]));
    assert!(edge_covers(ABE_RIGHT, [0, 0, 1860, 1080], [0, 0, 1820, 1080]));

    // Same-edge and other-edge Explorer AppBars match when no local AppBar is hosted; lost edge never matches.
    assert!(matches_slot(slot, true, mon, own, own, stacked_same_edge));
    assert!(matches_slot(slot, true, mon, own, own, stacked_other_edge));
    assert!(!matches_slot(slot, true, mon, own, own, lost));
    assert!(!query_position_changed([0, 1032, 1920, 1080], ABE_BOTTOM, [0, 1032, 1920, 1080], mon, workarea::Edge::Bottom, Some(stacked_same_edge)));
    assert!(query_position_changed([0, 992, 1920, 1040], ABE_BOTTOM, [0, 1032, 1920, 1080], mon, workarea::Edge::Bottom, Some(own)));
    assert!(query_position_changed([0, 1032, 1920, 1080], ABE_BOTTOM, [0, 1032, 1920, 1080], mon, workarea::Edge::Bottom, Some(lost)));
    assert_eq!(reservation::intersect_work(stacked_same_edge, own), stacked_same_edge);
    assert_eq!(reservation::intersect_work(lost, own), own);
    assert_eq!(reservation::intersect_work([0, 0, 1920, 1040], mon), [0, 0, 1920, 1040]);
    assert_eq!(reservation::intersect_work([1920, 0, 2560, 1080], own), own);
    // While a local third-party AppBar is hosted, Explorer does not own work and exact rect is required.
    assert!(!reservation::explorer_owns_work(true, own, stacked_other_edge));
    assert!(!matches_slot(slot, true, mon, own, stacked_other_edge, own));
    assert!(matches_slot(slot, true, mon, own, stacked_other_edge, stacked_other_edge));
    // Once the last local third-party AppBar exits, Explorer owns work again and unstacked own matches.
    assert!(reservation::explorer_owns_work(true, own, own));
    assert!(matches_slot(slot, true, mon, own, own, own));
    assert!(matches_slot(Some(BarSlot::new(1, mon, SlotState::Unknown)), true, mon, own, own, own));
    assert!(!matches_slot(Some(BarSlot::new(1, mon, SlotState::Unknown)), true, mon, own, own, stacked_other_edge));
    // Stale bottom-edge Positioned slot must not mask a top-edge reservation via strip_intact.
    assert!(!matches_slot(slot, true, mon, [0, 48, 1920, 1080], [0, 48, 1920, 1080], [0, 0, 1920, 1032]));
}

#[test]
fn clamp_queried_rect_handles_all_edges_negative_coords_and_insane_offsets() {
    let mon = [-1920, 0, 0, 1080];
    assert_eq!(clamp_queried_rect(mon, workarea::Edge::Top, 48, [-1920, 30, 0, 78]), [-1920, 30, 0, 78]);
    assert_eq!(clamp_queried_rect(mon, workarea::Edge::Top, 48, [-1920, 600, 0, 648]), [-1920, 0, 0, 48]);
    assert_eq!(clamp_queried_rect(mon, workarea::Edge::Bottom, 48, [-1920, 1000, 0, 1048]), [-1920, 1000, 0, 1048]);
    assert_eq!(clamp_queried_rect(mon, workarea::Edge::Bottom, 48, [-1920, 200, 0, 248]), [-1920, 1032, 0, 1080]);
    assert_eq!(clamp_queried_rect(mon, workarea::Edge::Left, 60, [-1880, 0, -1820, 1080]), [-1880, 0, -1820, 1080]);
    assert_eq!(clamp_queried_rect(mon, workarea::Edge::Right, 60, [-100, 0, -40, 1080]), [-100, 0, -40, 1080]);
}

#[test]
fn slots_track_bars_and_reset_when_explorer_restarts() {
    let mut s = Slots::default();
    let m1 = [0, 0, 1920, 1080];
    let m2 = [1920, 0, 3840, 1080];
    s.sync_tray(100, 1000);
    s.set_state(1, m1, SlotState::Registered);
    s.set_state(2, m2, SlotState::Registered);
    assert!(!s.manages_hwnd(1), "not managed until ABM_SETPOS succeeds");
    s.set_state(1, m1, SlotState::Positioned(ABE_BOTTOM, [0, 1032, 1920, 1080]));
    s.set_state(2, m2, SlotState::Positioned(ABE_BOTTOM, [1920, 1032, 3840, 1080]));
    assert!(s.manages_hwnd(1));
    assert!(s.slot_on_monitor(2, m2));

    // Invalidation clears cached position so drift repair re-sends ABM_SETPOS when a strip is actually lost.
    s.invalidate_pos(1);
    assert!(s.is_registered(1));
    assert_eq!(s.slot(1).unwrap().state, SlotState::Registered);
    assert!(!s.manages_hwnd(1));

    // Explorer restart gives a new Shell_TrayWnd HWND: all stale slots clear.
    s.sync_tray(200, 2000);
    assert!(s.slot(1).is_none());
    assert!(s.slot(2).is_none());
    assert!(!s.slot_on_monitor(1, m1));
}

#[test]
fn extreme_coordinates_edges_and_negative_monitors_never_overflow() {
    assert_eq!(edge_code(workarea::Edge::Left), ABE_LEFT);
    assert_eq!(edge_code(workarea::Edge::Top), ABE_TOP);
    assert_eq!(edge_code(workarea::Edge::Right), ABE_RIGHT);
    assert_eq!(edge_code(workarea::Edge::Bottom), ABE_BOTTOM);
    assert!(edge_matches(ABE_LEFT, [10, 0, 100, 100], [10, 20, 80, 90]));
    assert!(!edge_matches(99, [10, 0, 100, 100], [10, 0, 100, 100]));

    let mon = [-1920, 0, 0, 1080];
    let extreme = [i32::MIN, i32::MIN, i32::MAX, i32::MAX];
    for edge in [workarea::Edge::Left, workarea::Edge::Top, workarea::Edge::Right, workarea::Edge::Bottom] {
        let er = edge_rect(extreme, edge, i32::MAX);
        let q = clamp_queried_rect(extreme, edge, i32::MAX, [i32::MIN, i32::MAX, i32::MAX, i32::MIN]);
        let _ = work_excluding_bar(extreme, edge, er);
        let _ = work_excluding_bar(extreme, edge, q);
        let _ = clamp_queried_rect(mon, edge, 48, [i32::MIN, i32::MIN, i32::MAX, i32::MAX]);
    }
}

#[test]
fn pending_remove_backoff_and_failed_remove_prevent_recovery_spin() {
    let mut s = Slots::default();
    let m1 = [0, 0, 1920, 1080];
    s.sync_tray(100, 1000);
    s.set_state(1, m1, SlotState::Positioned(ABE_BOTTOM, [0, 1032, 1920, 1080]));
    assert!(!s.release_bar_with(1, true, || 1_000, || SendOutcome::TimedOut));
    assert_eq!(s.slot(1).map(|b| b.state), Some(SlotState::PendingRemove));
    assert!(!s.needs_recovery(1_000));
    assert!(!s.needs_recovery(2_999));
    assert!(s.needs_recovery(3_000));

    assert!(!s.release_bar_with(1, true, || 3_000, || SendOutcome::TimedOut));
    assert_eq!(s.slot(1).map(|b| b.remove_timeouts), Some(MAX_REMOVE_TIMEOUTS));
    assert!(!s.needs_recovery(3_000));
    assert!(!s.needs_recovery(3_600_000));

    // Re-enabling reservation (strip > 0) still re-registers a PendingRemove slot.
    assert!(!s.is_registered(1));
    assert!(s.ensure_registered_with(100, 1000, 1, m1, || 3_600_000, |m| { assert_eq!(m, ABM_NEW); SendOutcome::Ok }));
    assert_eq!(s.slot(1).map(|b| b.state), Some(SlotState::Registered));
    let want = [0, 1032, 1920, 1080];
    assert_eq!(
        s.sync_pos_with(1, m1, ABE_BOTTOM, 48, || 3_600_000, || Ok(want), |rc| rc, |_| false, |_| Ok(want), |_| {}),
        Some(want)
    );
    assert_eq!(s.slot(1).map(|b| (b.remove_timeouts, b.remove_retry_after_ms)), Some((0, 0)));

    // Explicit SendOutcome::Failed also stops recovery spinning and caps ABM_REMOVE retries.
    let mut f = Slots::default();
    f.sync_tray(100, 1000);
    f.set_state(1, m1, SlotState::Positioned(ABE_BOTTOM, [0, 1032, 1920, 1080]));
    assert!(!f.release_bar_with(1, true, || 1_000, || SendOutcome::Failed));
    assert_eq!(f.slot(1).map(|b| (b.state, b.remove_timeouts)), Some((SlotState::PendingRemove, MAX_REMOVE_TIMEOUTS)));
    assert!(!f.needs_recovery(1_000));
    assert!(!f.needs_recovery(3_600_000));
    assert!(!f.release_bar_with(1, true, || 3_600_000, || panic!("failed remove must stay capped")));
}

#[test]
fn ensure_registered_remove_timeout_is_bounded_and_respects_cap() {
    let mut s = Slots::default();
    let m1 = [0, 0, 1920, 1080];
    s.sync_tray(100, 1000);

    let mut msgs = Vec::new();
    let ok = s.ensure_registered_with(100, 1000, 1, m1, || 1_000, |m| {
        msgs.push(m);
        if m == ABM_NEW { SendOutcome::Failed } else { SendOutcome::TimedOut }
    });
    assert!(!ok);
    assert_eq!(msgs, vec![ABM_NEW, ABM_REMOVE]);
    assert_eq!(s.slot(1).map(|b| (b.state, b.remove_timeouts)), Some((SlotState::Unknown, 1)));
    assert_eq!(s.pid_shared_timeouts, 0);
    assert!(!s.needs_recovery(1_000));
    assert!(!s.needs_recovery(2_999));
    assert!(s.needs_recovery(3_000));

    msgs.clear();
    let ok = s.ensure_registered_with(100, 1000, 1, m1, || 3_000, |m| {
        msgs.push(m);
        if m == ABM_NEW { SendOutcome::Failed } else { SendOutcome::TimedOut }
    });
    assert!(!ok);
    assert_eq!(msgs, vec![ABM_NEW, ABM_REMOVE]);
    assert_eq!(s.slot(1).map(|b| (b.state, b.remove_timeouts)), Some((SlotState::Unknown, MAX_REMOVE_TIMEOUTS)));
    assert_eq!(s.pid_shared_timeouts, 0);
    assert!(!s.needs_recovery(3_000));
    assert!(!s.needs_recovery(3_600_000));

    msgs.clear();
    let ok = s.ensure_registered_with(100, 1000, 1, m1, || 10_000, |m| {
        msgs.push(m);
        SendOutcome::Failed
    });
    assert!(!ok);
    assert_eq!(msgs, vec![ABM_NEW]);
}

#[test]
fn pending_remove_reentered_with_exhausted_budget_becomes_unknown_without_spinning() {
    let mut s = Slots::default();
    let m1 = [0, 0, 1920, 1080];
    s.sync_tray(100, 1000);
    s.pid_shared_timeouts = MAX_SHARED_TIMEOUTS;
    assert!(s.shared_budget_exhausted());
    s.set_state(1, m1, SlotState::Positioned(ABE_BOTTOM, [0, 1032, 1920, 1080]));

    assert!(!s.release_bar_with(1, true, || 1_000, || SendOutcome::TimedOut));
    assert_eq!(s.slot(1).map(|b| (b.state, b.remove_timeouts)), Some((SlotState::PendingRemove, 1)));
    assert!(s.needs_recovery(3_000));

    let mut calls = 0;
    assert!(!s.ensure_registered_with(100, 1000, 1, m1, || 1_500, |_| { calls += 1; SendOutcome::Ok }));
    assert_eq!(calls, 0);
    assert_eq!(s.slot(1).map(|b| (b.state, b.remove_timeouts)), Some((SlotState::Unknown, 1)));
    assert!(!s.needs_recovery(3_000));
    assert!(!s.needs_recovery(3_600_000));
}

#[test]
fn ensure_registered_mixed_remove_timeout_then_failed_caps_retries() {
    let mut s = Slots::default();
    let m1 = [0, 0, 1920, 1080];
    s.sync_tray(100, 1000);

    let mut msgs = Vec::new();
    let ok = s.ensure_registered_with(100, 1000, 1, m1, || 1_000, |m| {
        msgs.push(m);
        if m == ABM_NEW { SendOutcome::Failed } else { SendOutcome::TimedOut }
    });
    assert!(!ok);
    assert_eq!(msgs, vec![ABM_NEW, ABM_REMOVE]);
    assert_eq!(s.slot(1).map(|b| (b.state, b.remove_timeouts)), Some((SlotState::Unknown, 1)));

    msgs.clear();
    let ok = s.ensure_registered_with(100, 1000, 1, m1, || 3_000, |m| {
        msgs.push(m);
        SendOutcome::Failed
    });
    assert!(!ok);
    assert_eq!(msgs, vec![ABM_NEW, ABM_REMOVE]);
    assert_eq!(s.slot(1).map(|b| (b.state, b.remove_timeouts)), Some((SlotState::Unknown, MAX_REMOVE_TIMEOUTS)));
    assert!(!s.needs_recovery(3_000));
    assert!(!s.needs_recovery(3_600_000));

    msgs.clear();
    let ok = s.ensure_registered_with(100, 1000, 1, m1, || 10_000, |m| {
        msgs.push(m);
        SendOutcome::Failed
    });
    assert!(!ok);
    assert_eq!(msgs, vec![ABM_NEW]);
}

#[test]
fn ensure_registered_remove_ok_then_second_new_failed_drops_stale_unknown() {
    let mut s = Slots::default();
    let m1 = [0, 0, 1920, 1080];
    s.sync_tray(100, 1000);

    let mut msgs = Vec::new();
    let ok = s.ensure_registered_with(100, 1000, 1, m1, || 1_000, |m| {
        msgs.push(m);
        if m == ABM_NEW { SendOutcome::Failed } else { SendOutcome::TimedOut }
    });
    assert!(!ok);
    assert_eq!(msgs, vec![ABM_NEW, ABM_REMOVE]);
    assert_eq!(s.slot(1).map(|b| (b.state, b.remove_timeouts)), Some((SlotState::Unknown, 1)));
    assert!(s.needs_recovery(3_000));

    let mut seq = [SendOutcome::Failed, SendOutcome::Ok, SendOutcome::Failed].into_iter();
    msgs.clear();
    let ok = s.ensure_registered_with(100, 1000, 1, m1, || 3_000, |m| {
        msgs.push(m);
        seq.next().expect("expected outcome")
    });
    assert!(!ok);
    assert_eq!(msgs, vec![ABM_NEW, ABM_REMOVE, ABM_NEW]);
    assert!(s.slot(1).is_none());
    assert!(!s.needs_recovery(3_000));
    assert!(!s.needs_recovery(3_600_000));
}

#[test]
fn release_during_remove_backoff_after_reenter_restores_pending_remove() {
    let mut s = Slots::default();
    let m1 = [0, 0, 1920, 1080];
    s.sync_tray(100, 1000);
    s.pid_shared_timeouts = MAX_SHARED_TIMEOUTS;
    s.set_state(1, m1, SlotState::Positioned(ABE_BOTTOM, [0, 1032, 1920, 1080]));

    assert!(!s.release_bar_with(1, true, || 1_000, || SendOutcome::TimedOut));
    assert_eq!(
        s.slot(1).map(|b| (b.state, b.remove_timeouts, b.remove_retry_after_ms)),
        Some((SlotState::PendingRemove, 1, 3_000))
    );

    let mut calls = 0;
    assert!(!s.ensure_registered_with(100, 1000, 1, m1, || 1_500, |_| { calls += 1; SendOutcome::Ok }));
    assert_eq!(calls, 0);
    assert_eq!(s.slot(1).map(|b| b.state), Some(SlotState::Unknown));

    let mut removes = 0;
    assert!(!s.release_bar_with(1, true, || 2_000, || { removes += 1; SendOutcome::Ok }));
    assert_eq!(removes, 0);
    assert_eq!(
        s.slot(1).map(|b| (b.state, b.remove_timeouts, b.remove_retry_after_ms)),
        Some((SlotState::PendingRemove, 1, 3_000))
    );
    assert!(!s.needs_recovery(2_999));
    assert!(s.needs_recovery(3_000));

    assert!(s.release_bar_with(1, true, || 3_000, || { removes += 1; SendOutcome::Ok }));
    assert_eq!(removes, 1);
    assert_eq!(s.slot(1).map(|b| b.state), Some(SlotState::Released));
    assert!(!s.needs_recovery(3_000));
}

#[test]
fn strip_intact_detects_lost_edge_and_allows_third_party_appbars() {
    let mon = [0, 0, 1920, 1080];
    let bottom = [0, 0, 1920, 1032];
    assert!(strip_intact(mon, bottom, bottom));
    assert!(strip_intact(mon, bottom, [0, 32, 1920, 1032]), "third-party top AppBar shrinks further");
    assert!(!strip_intact(mon, bottom, mon), "full-monitor reset loses bottom strip");
    assert!(!strip_intact(mon, bottom, [0, 0, 1920, 1050]), "partial intrusion loses bottom strip");

    let top = [0, 48, 1920, 1080];
    assert!(strip_intact(mon, top, [0, 48, 1880, 1080]));
    assert!(!strip_intact(mon, top, mon));

    let left_mon = [-1920, 0, 0, 1080];
    assert!(strip_intact(left_mon, [-1872, 0, 0, 1080], [-1872, 0, 0, 1080]));
    assert!(!strip_intact(left_mon, [-1872, 0, 0, 1080], left_mon));

    assert!(strip_intact(mon, [0, 0, 1872, 1080], [0, 0, 1872, 1080]));
    assert!(!strip_intact(mon, [0, 0, 1872, 1080], mon));

    // Autohide / floating bar reserves no strip.
    assert!(strip_intact(mon, mon, mon));
}

#[test]
fn remove_appbar_wrapper_skips_legacy_when_direct_only_and_guards_blocked_slots() {
    let m1 = [0, 0, 1920, 1080];
    let run_destroy = |slots: &mut Slots, hwnd: isize, alive: bool, now: u64, had_legacy: bool| {
        let mut direct_ipc = 0;
        let mut legacy_calls = 0;
        let removed = reservation::remove_appbar_with(
            had_legacy,
            || {
                let slot = slots.remove(hwnd);
                match remove_decision(slot, alive, now) {
                    Some(done) => done,
                    None => { direct_ipc += 1; true }
                }
            },
            || { legacy_calls += 1; },
        );
        (removed, direct_ipc, legacy_calls)
    };

    // 1) Pure direct bar that reached MAX_REMOVE_TIMEOUTS = 2: 0 direct IPC, 0 legacy calls, returns false.
    let mut s = Slots::default();
    s.sync_tray(100, 1000);
    s.set_state(1, m1, SlotState::Positioned(ABE_BOTTOM, [0, 1032, 1920, 1080]));
    assert!(!s.release_bar_with(1, true, || 1_000, || SendOutcome::TimedOut));
    assert!(!s.release_bar_with(1, true, || 3_000, || SendOutcome::TimedOut));
    assert_eq!(s.slot(1).map(|b| (b.state, b.remove_timeouts)), Some((SlotState::PendingRemove, MAX_REMOVE_TIMEOUTS)));
    assert_eq!(run_destroy(&mut s, 1, true, 10_000, false), (false, 0, 0));
    assert!(s.slot(1).is_none());

    // 2) Deferred main bar: 0 direct IPC, 0 legacy calls, returns false.
    s.set_state(2, m1, SlotState::Deferred);
    assert_eq!(run_destroy(&mut s, 2, true, 10_000, false), (false, 0, 0));
    assert!(s.slot(2).is_none());

    // 3) Released main bar: 0 direct IPC, 0 legacy calls, returns true.
    s.set_state(3, m1, SlotState::Released);
    assert_eq!(run_destroy(&mut s, 3, true, 10_000, false), (true, 0, 0));
    assert!(s.slot(3).is_none());

    // 4) Legacy state active: runs bounded direct removal AND legacy cleanup, returns false.
    s.set_state(4, m1, SlotState::Positioned(ABE_BOTTOM, [0, 1032, 1920, 1080]));
    assert_eq!(run_destroy(&mut s, 4, true, 10_000, true), (false, 1, 1));
    assert!(s.slot(4).is_none());

    // 5) Empty slot (e.g. never registered, or Deferred already dropped by release_bar_with): 0 direct IPC, 0 legacy calls.
    s.set_state(5, m1, SlotState::Deferred);
    assert!(!s.release_bar_with(5, true, || 10_000, || panic!("Deferred release sends 0 IPC")));
    assert!(s.slot(5).is_none());
    assert_eq!(run_destroy(&mut s, 5, true, 10_000, false), (false, 0, 0));
    assert_eq!(run_destroy(&mut s, 99, false, 10_000, false), (false, 0, 0));

    // 6) Active slot with dead tray (alive = false): 0 direct IPC, 0 legacy calls, returns false.
    s.set_state(6, m1, SlotState::Positioned(ABE_BOTTOM, [0, 1032, 1920, 1080]));
    assert_eq!(run_destroy(&mut s, 6, false, 10_000, false), (false, 0, 0));
    assert!(s.slot(6).is_none());
}

#[test]
fn timeout_backoff_and_pause_measure_from_post_timeout_clock() {
    let m1 = [0, 0, 1920, 1080];
    let want = [0, 1032, 1920, 1080];

    // 1) ABM_NEW timeout advancing clock 1000 -> 1300 sets full 2000 ms pause & backoff ending at 3300.
    let clk = Cell::new(1_000u64);
    let mut s = Slots::default();
    assert!(!s.ensure_registered_with(10, 100, 1, m1, || clk.get(), |_| { clk.set(clk.get() + 300); SendOutcome::TimedOut }));
    assert_eq!(s.probe_after_ms, 3_300);
    assert_eq!(s.slot(1).unwrap().retry_after_ms, 3_300);

    // 2) Remedial ABM_REMOVE timeout in ensure_registered_with uses post-timeout clock (1300 -> 3300).
    let clk = Cell::new(1_000u64);
    let mut s = Slots::default();
    assert!(!s.ensure_registered_with(10, 100, 1, m1, || clk.get(), |msg| {
        if msg == ABM_NEW { SendOutcome::Failed } else { clk.set(clk.get() + 300); SendOutcome::TimedOut }
    }));
    assert_eq!(s.slot(1).unwrap().remove_retry_after_ms, 3_300);

    // 3) Second ABM_NEW timeout after remedial ABM_REMOVE Ok uses post-timeout clock (1300 -> 3300).
    let clk = Cell::new(1_000u64);
    let mut s = Slots::default();
    let mut seq = [SendOutcome::Failed, SendOutcome::Ok, SendOutcome::TimedOut].into_iter();
    assert!(!s.ensure_registered_with(10, 100, 1, m1, || clk.get(), |_| {
        let out = seq.next().unwrap();
        if out == SendOutcome::TimedOut { clk.set(clk.get() + 300); }
        out
    }));
    assert_eq!(s.probe_after_ms, 3_300);
    assert_eq!(s.slot(1).unwrap().retry_after_ms, 3_300);

    // 4) ABM_QUERYPOS timeout in sync_pos_with uses post-timeout clock (1300 -> 3300).
    let clk = Cell::new(1_000u64);
    let mut s = Slots::default();
    s.sync_tray(10, 100);
    s.set_state(1, m1, SlotState::Registered);
    assert_eq!(s.sync_pos_with(1, m1, ABE_BOTTOM, 48, || clk.get(), || { clk.set(clk.get() + 300); Err(SendErr::TimedOut) }, |r| r, |_| true, |_| Ok(want), |_| {}), None);
    assert_eq!(s.probe_after_ms, 3_300);
    assert_eq!(s.slot(1).unwrap().retry_after_ms, 3_300);

    // 5) ABM_SETPOS timeout in sync_pos_with uses post-timeout clock (1300 -> 3300).
    let clk = Cell::new(1_000u64);
    let mut s = Slots::default();
    s.sync_tray(10, 100);
    s.set_state(1, m1, SlotState::Registered);
    assert_eq!(s.sync_pos_with(1, m1, ABE_BOTTOM, 48, || clk.get(), || Ok(want), |r| r, |_| false, |_| { clk.set(clk.get() + 300); Err(SendErr::TimedOut) }, |_| {}), None);
    assert_eq!(s.probe_after_ms, 3_300);
    assert_eq!(s.slot(1).unwrap().retry_after_ms, 3_300);

    // 6) release_bar_with ABM_REMOVE timeout uses post-timeout clock (1300 -> 3300).
    let clk = Cell::new(1_000u64);
    let mut s = Slots::default();
    s.sync_tray(10, 100);
    s.set_state(1, m1, SlotState::Positioned(ABE_BOTTOM, want));
    assert!(!s.release_bar_with(1, true, || clk.get(), || { clk.set(clk.get() + 300); SendOutcome::TimedOut }));
    assert_eq!(s.slot(1).unwrap().remove_retry_after_ms, 3_300);
}

#[test]
fn zero_strip_requires_a_confirmed_hwnd_release_even_with_all_extras_positioned() {
    let m = [0, 0, 1920, 1080];
    let mut slots = Slots::default();
    slots.sync_tray(10, 101);
    assert_eq!(release_status(None, true), HwndRelease::NeverRegistered);
    slots.set_state(1, m, SlotState::Positioned(ABE_BOTTOM, [0, 1032, 1920, 1080]));
    slots.set_state(2, m, SlotState::Positioned(ABE_TOP, [0, 40, 1920, 88]));
    assert!(!slots.release_bar_with(1, true, || 100, || SendOutcome::TimedOut));
    assert_eq!(slots.slot(1).unwrap().state, SlotState::PendingRemove);
    let status = release_status(slots.slot(1), true);
    assert_eq!(status, HwndRelease::PendingOrActive);
    let main = Reservation::released(workarea::Edge::Bottom, false, status);
    assert!(!main.direct && main.pending);
    assert!(slots.slot_on_monitor(2, m));
    assert!(!slots.hwnd_needs_recovery(1, 2099));
    assert!(slots.hwnd_needs_recovery(1, 2100));
    assert!(slots.release_bar_with(1, true, || 2100, || SendOutcome::Ok));
    assert_eq!(release_status(slots.slot(1), true), HwndRelease::ConfirmedReleased);
}

#[test]
fn a_timed_out_companion_leaves_main_and_another_same_monitor_slot_alone() {
    let m = [0, 0, 1920, 1080];
    let mut slots = Slots::default();
    slots.sync_tray(10, 101);
    let healthy = [(1, ABE_BOTTOM, [0, 1032, 1920, 1080]), (3, ABE_RIGHT, [1872, 0, 1920, 1080])];
    for (w, code, r) in healthy { slots.set_state(w, m, SlotState::Positioned(code, r)); }
    slots.note_slot_timeout(2, m, 1000, true);
    for (w, code, r) in healthy {
        assert_eq!(probe_skip(&slots, w, 2999), Some(ProbeResult::Deferred));
        assert!(slots.ensure_registered_with(10, 101, w, m, || 2999, |_| panic!("unexpected IPC")));
        let rc = slots.sync_pos_with(w, m, code, 48, || 2999, || panic!("unexpected query"),
            |r| r, |_| true, |_| panic!("unexpected set"), |_| panic!("unexpected removal"));
        assert_eq!(rc, Some(r));
    }
    let due: Vec<_> = [1, 2, 3].into_iter().filter(|&h| slots.hwnd_needs_recovery(h, 3000)).collect();
    assert_eq!(due, [2]);
    assert!(slots.ensure_registered_with(10, 101, 2, m, || 3000, |_| SendOutcome::Ok));
    assert!(slots.slot_on_monitor(1, m) && slots.slot_on_monitor(3, m));
}

#[test]
fn fourth_timeout_stays_on_spi_until_a_new_pid_without_blocking_pending_remove() {
    let m = [0, 0, 1920, 1080];
    let mut slots = Slots::default();
    slots.sync_tray(10, 101);
    for at in [100, 3000, 9000, 25000] { slots.note_slot_timeout(2, m, at, true); }
    slots.set_state(3, m, SlotState::Deferred);
    slots.set_state(1, m, SlotState::PendingRemove);
    assert!(slots.hwnd_needs_recovery(1, 100_000));
    assert!(slots.release_bar_with(1, true, || 100_000, || SendOutcome::Ok));
    assert!(!slots.needs_recovery(200_000));
    for w in [2, 3] {
        assert!(!slots.ensure_registered_with(10, 101, w, m, || 200_000, |_| panic!("budget exhausted")));
    }
    let want = [0, 88, 1920, 1080];
    assert!(main_work_matches(false, true, want, want, || panic!("SPI must use exact bounds")));
    assert!(slots.ensure_registered_with(10, 102, 2, m, || 200_001, |_| SendOutcome::Ok));
    assert!(!slots.shared_budget_exhausted());
}

#[test]
fn ipc_reads_the_previous_snapshot_without_borrowing_slots_across_callbacks() {
    let mon = [0, 0, 1920, 1080];
    edit_slots(|s| s.set_state(42, mon, SlotState::Registered));
    let result = unsafe { with_ipc(|local| {
        local.set_state(42, mon, SlotState::Released);
        assert!(SLOTS.with_borrow(|s| s.is_registered(42)));
        true
    }) };
    assert!(result);
    assert_eq!(SLOTS.take().slot(42).unwrap().state, SlotState::Released);
}
