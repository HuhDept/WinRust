use super::*;

fn base_visible() -> MonitorSnapshot {
    MonitorSnapshot {
        covered: false,
        revealed: false,
        autohide_wants_hide: false,
        exclusive_d3d: false,
        bar_visible: true,
        bar_at_pos: true,
        bar_p: 1.0,
        sliding: false,
    }
}

#[test]
fn borderless_fullscreen_demotes_z_order_and_pauses_effects() {
    let act = reconcile_monitor(MonitorSnapshot { covered: true, ..base_visible() });
    assert_eq!(act.state, BarVisibility::Covered);
    assert_eq!(act.method, HideMethod::DemoteZOrder);
    assert!(act.pause_effects);
    assert!(!act.raise_topmost);
    assert!(!act.force_show);
}

#[test]
fn exclusive_d3d_uses_hide_window() {
    let act = reconcile_monitor(MonitorSnapshot { covered: true, exclusive_d3d: true, ..base_visible() });
    assert_eq!(act.state, BarVisibility::Covered);
    assert_eq!(act.method, HideMethod::HideWindow);
    assert!(act.pause_effects);
    assert!(!act.raise_topmost);
}

#[test]
fn reveal_overrides_fullscreen_and_autohide() {
    let fs = reconcile_monitor(MonitorSnapshot {
        covered: true,
        exclusive_d3d: true,
        revealed: true,
        bar_visible: false,
        bar_p: 0.0,
        ..base_visible()
    });
    assert_eq!(fs.state, BarVisibility::Visible);
    assert_eq!(fs.method, HideMethod::Topmost);
    assert!(fs.force_show);
    assert!(fs.force_place);
    assert!(fs.raise_topmost);
    assert!(!fs.pause_effects);

    let ah = reconcile_monitor(MonitorSnapshot { autohide_wants_hide: true, revealed: true, ..base_visible() });
    assert_eq!(ah.state, BarVisibility::Visible);
    assert_eq!(ah.method, HideMethod::Topmost);
}

#[test]
fn stuck_hidden_bar_after_fullscreen_exit_self_heals() {
    let act = reconcile_monitor(MonitorSnapshot {
        covered: false,
        exclusive_d3d: true,
        bar_visible: false,
        bar_at_pos: false,
        bar_p: 0.0,
        sliding: false,
        ..base_visible()
    });
    assert_eq!(act.state, BarVisibility::Visible);
    assert_eq!(act.method, HideMethod::Topmost);
    assert!(act.force_show);
    assert!(act.force_place);
    assert!(act.raise_topmost);
    assert!(!act.pause_effects);
}

#[test]
fn active_slide_does_not_force_show_mid_animation() {
    let act = reconcile_monitor(MonitorSnapshot {
        bar_visible: true,
        bar_at_pos: false,
        bar_p: 0.0,
        sliding: true,
        ..base_visible()
    });
    assert_eq!(act.state, BarVisibility::Visible);
    assert!(!act.force_show);
    assert!(!act.force_place);
    assert!(!act.raise_topmost);
}

#[test]
fn misplaced_visible_bar_replaces_without_hiding() {
    let act = reconcile_monitor(MonitorSnapshot { bar_at_pos: false, ..base_visible() });
    assert_eq!(act.state, BarVisibility::Visible);
    assert!(!act.force_show);
    assert!(act.force_place);
    assert!(act.raise_topmost);
}

#[test]
fn autohide_pauses_effects_outside_fullscreen() {
    let act = reconcile_monitor(MonitorSnapshot { autohide_wants_hide: true, ..base_visible() });
    assert_eq!(act.state, BarVisibility::AutoHidden);
    assert_eq!(act.method, HideMethod::HideWindow);
    assert!(act.pause_effects);
    assert!(!act.raise_topmost);
}

#[test]
fn needs_self_heal_helper_matches_reconciler() {
    assert!(needs_self_heal(false, false, false, false, 0.0, false));
    assert!(!needs_self_heal(true, false, false, false, 0.0, false));
    assert!(!needs_self_heal(false, false, true, false, 0.0, false));
    assert!(needs_self_heal(false, true, true, false, 0.0, false));
    assert!(!needs_self_heal(false, false, false, true, 1.0, false));
}

#[test]
fn bar_zorder_flag_suppresses_topmost_raise_during_capture() {
    assert_eq!(bar_zorder_flag(true, false), 0);
    assert_eq!(bar_zorder_flag(true, true), super::super::SWP_NOZORDER);
    assert_eq!(bar_zorder_flag(false, false), super::super::SWP_NOZORDER);
    assert_eq!(bar_zorder_flag(false, true), super::super::SWP_NOZORDER);
}
