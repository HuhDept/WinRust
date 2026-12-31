//! Pure per-monitor bar visibility state machine and self-healing reconciler.
//!
//! Replaces scattered hide decisions with one deterministic transition function shared by
//! primary and secondary bars. Normal and borderless fullscreen demotes the bar in Z-order
//! (leaving it visible so a missed exit event cannot strand it invisible); confirmed
//! exclusive Direct3D fullscreen may use `SW_HIDE`. Whenever nothing live covers the monitor
//! and auto-hide does not want it hidden, the reconciler enforces visibility unconditionally.

/// Logical visibility state of a taskbar on one monitor.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BarVisibility {
    Visible,
    AutoHidden,
    Covered,
}

/// How the bar stays out of the way when covered or hidden.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum HideMethod {
    /// Normal topmost band, on screen.
    Topmost,
    /// Keep the window visible, drop it behind the fullscreen window in Z-order.
    DemoteZOrder,
    /// Hide the window completely (`SW_HIDE`); reserved for exclusive D3D fullscreen.
    HideWindow,
}

/// Live snapshot of one monitor's fullscreen and bar state (no sticky caches).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct MonitorSnapshot {
    /// A live, visible, non-minimized, non-cloaked fullscreen window covers this monitor.
    pub(crate) covered: bool,
    /// User/flyout/shortcut explicitly holds the bar above fullscreen or auto-hide.
    pub(crate) revealed: bool,
    /// Auto-hide policy wants the bar hidden right now (outside fullscreen).
    pub(crate) autohide_wants_hide: bool,
    /// Confirmed exclusive Direct3D fullscreen or presentation mode.
    pub(crate) exclusive_d3d: bool,
    /// Current Win32 `IsWindowVisible(hwnd) != 0`.
    pub(crate) bar_visible: bool,
    /// Bar window sits at its expected on-screen position.
    pub(crate) bar_at_pos: bool,
    /// Current slide progress (`0.0` hidden .. `1.0` shown).
    pub(crate) bar_p: f32,
    /// A slide animation is currently in flight.
    pub(crate) sliding: bool,
}

/// Concrete actions produced by `reconcile_monitor`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct ReconcileAction {
    pub(crate) state: BarVisibility,
    pub(crate) method: HideMethod,
    /// Force `ShowWindow(SW_SHOWNOACTIVATE)` and `bar_p = 1.0` if stuck hidden.
    pub(crate) force_show: bool,
    /// Re-run `place(hwnd)` to restore position and reserved bounds.
    pub(crate) force_place: bool,
    /// Pause idle repaints, timers, and glass blur while covered or hidden.
    pub(crate) pause_effects: bool,
    /// Re-assert `HWND_TOPMOST` when visible and not covered.
    pub(crate) raise_topmost: bool,
}

/// Computes the authoritative visibility state and recovery actions for one monitor.
///
/// Invariant: when `covered` is false (or `revealed` is true) and auto-hide does not want
/// the bar hidden, the result is always `BarVisibility::Visible` with `HideMethod::Topmost`.
/// If the bar window is actually hidden or stuck at `bar_p <= 0.0` without an active slide,
/// `force_show`, `force_place`, and `raise_topmost` are set to self-heal immediately.
pub(crate) fn reconcile_monitor(snap: MonitorSnapshot) -> ReconcileAction {
    if snap.covered && !snap.revealed {
        let method = if snap.exclusive_d3d {
            HideMethod::HideWindow
        } else {
            HideMethod::DemoteZOrder
        };
        return ReconcileAction {
            state: BarVisibility::Covered,
            method,
            force_show: false,
            force_place: false,
            pause_effects: true,
            raise_topmost: false,
        };
    }
    if snap.autohide_wants_hide && !snap.revealed {
        return ReconcileAction {
            state: BarVisibility::AutoHidden,
            method: HideMethod::HideWindow,
            force_show: false,
            force_place: false,
            pause_effects: true,
            raise_topmost: false,
        };
    }
    let stuck_hidden = !snap.bar_visible || (snap.bar_p <= 0.0 && !snap.sliding);
    let misplaced = !snap.bar_at_pos && !snap.sliding;
    ReconcileAction {
        state: BarVisibility::Visible,
        method: HideMethod::Topmost,
        force_show: stuck_hidden,
        force_place: stuck_hidden || misplaced,
        pause_effects: false,
        raise_topmost: stuck_hidden || misplaced,
    }
}

/// Returns whether a bar window whose slide target is visible needs immediate self-healing.
#[cfg(test)]
pub(crate) fn needs_self_heal(
    covered: bool,
    revealed: bool,
    autohide_wants_hide: bool,
    bar_visible: bool,
    bar_p: f32,
    sliding: bool,
) -> bool {
    reconcile_monitor(MonitorSnapshot {
        covered,
        revealed,
        autohide_wants_hide,
        exclusive_d3d: false,
        bar_visible,
        bar_at_pos: true,
        bar_p,
        sliding,
    }).force_show
}


/// Applies the chosen `HideMethod` to a bar window without taking focus.
pub(crate) unsafe fn apply_hide_method(hwnd: super::HWND, method: HideMethod) {
    match method {
        HideMethod::HideWindow => {
            super::ShowWindow(hwnd, super::SW_HIDE);
        }
        HideMethod::DemoteZOrder => {
            super::SetWindowPos(
                hwnd,
                super::HWND_BOTTOM,
                0,
                0,
                0,
                0,
                super::SWP_NOMOVE | super::SWP_NOSIZE | super::SWP_NOACTIVATE,
            );
        }
        HideMethod::Topmost => {
            super::SetWindowPos(
                hwnd,
                super::HWND_TOPMOST,
                0,
                0,
                0,
                0,
                super::SWP_NOMOVE | super::SWP_NOSIZE | super::SWP_NOACTIVATE | super::SWP_SHOWWINDOW,
            );
        }
    }
}

#[cfg(test)]
mod tests {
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
}
