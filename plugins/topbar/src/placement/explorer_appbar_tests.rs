use super::*;

#[test]
fn pack_appbar_msg_matches_wire_parser() {
    let d = pack_appbar_msg(0x8001_0042, 0x8001, ABE_BOTTOM, [-1920, 1032, 0, 1080], ABM_SETPOS, 0x1234_5678, 999);
    let parsed = crate::tray::appbar::parse_appbar_msg(&d).expect("valid APPBARMSGDATAV2");
    assert_eq!(parsed.cb_size, APPBAR_DATA_V2_SIZE);
    assert_eq!(parsed.hwnd, 0x8001_0042);
    assert_eq!(parsed.callback, 0x8001);
    assert_eq!(parsed.edge, ABE_BOTTOM);
    assert_eq!(parsed.rc, [-1920, 1032, 0, 1080]);
    assert_eq!(parsed.message, ABM_SETPOS);
    assert_eq!(parsed.shared, 0x1234_5678);
    assert_eq!(parsed.pid, 999);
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
    s.sync_tray(100);
    s.insert(1, m1);
    s.insert(2, m2);
    assert!(!s.manages_hwnd(1), "not managed until ABM_SETPOS succeeds");
    s.set_pos(1, m1, (ABE_BOTTOM, [0, 1032, 1920, 1080]));
    s.set_pos(2, m2, (ABE_BOTTOM, [1920, 1032, 3840, 1080]));
    assert!(s.manages_hwnd(1));
    assert!(s.manages_monitor(m2));

    // Invalidation clears cached position so drift repair re-sends ABM_SETPOS when a strip is actually lost.
    s.invalidate_pos(1);
    assert!(s.has(1));
    assert_eq!(s.last_pos(1), None);
    assert!(!s.manages_hwnd(1));

    // Explorer restart gives a new Shell_TrayWnd HWND: all stale slots clear.
    s.sync_tray(200);
    assert!(!s.has(1));
    assert!(!s.has(2));
    assert!(!s.manages_monitor(m1));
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
fn shared_appbar_rejects_zero_target_pid() {
    let buf = [0u8; APPBAR_DATA_V2_SIZE as usize];
    assert!(unsafe { SharedAppBar::new(&buf, 0) }.is_none());
}

#[test]
fn pack_appbar_msg_full_roundtrips_lparam_for_setstate() {
    let state = (ABS_AUTOHIDE | ABS_ALWAYSONTOP) as i64;
    let d = pack_appbar_msg_full(0x42, 0, 0, [0; 4], state, ABM_SETSTATE, 0, 777);
    let parsed = crate::tray::appbar::parse_appbar_msg(&d).expect("valid APPBARMSGDATAV2");
    assert_eq!(parsed.hwnd, 0x42);
    assert_eq!(parsed.lparam, state);
    assert_eq!(parsed.message, ABM_SETSTATE);
    assert_eq!(parsed.shared, 0);
    assert_eq!(parsed.pid, 777);
}

#[test]
fn slots_busy_cooldown_tracks_timeout_and_resets_on_response_or_tray_change() {
    let mut s = Slots::default();
    let m1 = [0, 0, 2560, 1600];
    s.sync_tray(100);
    s.insert(1, m1);
    assert!(s.tracks_hwnd(1));
    assert!(s.tracks_monitor(m1));
    assert!(!s.manages_hwnd(1));
    assert!(!s.is_busy(1_000));

    s.note_timeout(1_000);
    assert!(s.is_busy(1_000));
    assert!(s.is_busy(1_000 + BUSY_COOLDOWN_MS - 1));
    assert!(!s.is_busy(1_000 + BUSY_COOLDOWN_MS));
    // Registration stays intact across timeout (no ABM_REMOVE).
    assert!(s.tracks_hwnd(1));

    s.note_responsive();
    assert!(!s.is_busy(1_000));

    s.note_timeout(5_000);
    assert!(s.is_busy(5_500));
    // New Explorer Shell_TrayWnd clears both stale bars and busy cooldown.
    s.sync_tray(200);
    assert!(!s.is_busy(5_500));
    assert!(!s.tracks_hwnd(1));
}

#[test]
fn sync_result_skips_spi_on_applied_and_transient_timeout_only() {
    assert!(SyncResult::Applied([0, 1537, 2560, 1600]).skips_spi());
    assert!(SyncResult::TimedOut.skips_spi());
    assert!(!SyncResult::HungFallback.skips_spi());
    assert!(!SyncResult::NoExplorer.skips_spi());
    assert!(!SyncResult::Rejected.skips_spi());
}

#[test]
fn consecutive_timeouts_allow_spi_fallback_without_dropping_slots_until_responsive() {
    let mut s = Slots::default();
    let m1 = [0, 0, 2560, 1600];
    s.sync_tray(100);
    s.insert(1, m1);

    // Timeouts 1 and 2 stay in transient TimedOut mode (skips SPI_SETWORKAREA).
    for i in 1..FALLBACK_AFTER_TIMEOUTS {
        s.note_timeout(u64::from(i) * BUSY_COOLDOWN_MS);
        assert!(!s.allows_spi_fallback());
        assert_eq!(s.timeout_result(), SyncResult::TimedOut);
        assert!(s.tracks_hwnd(1));
    }

    // Timeout #3 enters HungFallback so SPI_SETWORKAREA can repair without ABM_REMOVE.
    s.note_timeout(u64::from(FALLBACK_AFTER_TIMEOUTS) * BUSY_COOLDOWN_MS);
    assert!(s.allows_spi_fallback());
    assert_eq!(s.timeout_result(), SyncResult::HungFallback);
    assert!(!s.timeout_result().skips_spi());
    assert!(s.tracks_hwnd(1));

    // Once Explorer responds again, consecutive timeout count and fallback reset.
    s.note_responsive();
    assert!(!s.allows_spi_fallback());
    assert_eq!(s.timeout_result(), SyncResult::TimedOut);

    // New Explorer tray HWND also clears hung fallback state.
    for i in 1..=FALLBACK_AFTER_TIMEOUTS {
        s.note_timeout(10_000 + u64::from(i) * BUSY_COOLDOWN_MS);
    }
    assert!(s.allows_spi_fallback());
    s.sync_tray(200);
    assert!(!s.allows_spi_fallback());
}

#[test]
fn taskbar_state_timeout_uses_full_budget_for_set_and_forced_reads() {
    assert_eq!(taskbar_state_timeout_ms(false, false), STATE_TIMEOUT_MS);
    assert_eq!(taskbar_state_timeout_ms(false, true), TIMEOUT_MS);
    assert_eq!(taskbar_state_timeout_ms(true, false), TIMEOUT_MS);
    assert_eq!(taskbar_state_timeout_ms(true, true), TIMEOUT_MS);
}

#[test]
fn send_flags_never_set_smto_block() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{SMTO_ABORTIFHUNG, SMTO_BLOCK, SMTO_ERRORONEXIT};
    assert_eq!(SEND_FLAGS & SMTO_BLOCK, 0, "SMTO_BLOCK deadlocks against Explorer's SPIF_SENDCHANGE");
    assert_ne!(SEND_FLAGS & SMTO_ABORTIFHUNG, 0);
    assert_ne!(SEND_FLAGS & SMTO_ERRORONEXIT, 0);
}
