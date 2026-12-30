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


/// Returns `SWP_NOZORDER` when raising is disabled or a screen-capture overlay is active,
/// preventing taskbars from jumping above an active snipping overlay.
/// Use this when `SetWindowPos` still moves, resizes, or shows the bar; use `raise_bar_topmost` for Z-order-only raises.
pub(crate) fn bar_zorder_flag(raise: bool, capture_active: bool) -> u32 {
    if raise && !capture_active { 0 } else { super::SWP_NOZORDER }
}

/// Raises a bar window to `HWND_TOPMOST` (Z-order only) unless a screen-capture overlay is currently active.
pub(crate) unsafe fn raise_bar_topmost(hwnd: super::HWND) {
    if super::capture_overlay_active() {
        return;
    }
    super::SetWindowPos(
        hwnd,
        super::HWND_TOPMOST,
        0,
        0,
        0,
        0,
        super::SWP_NOMOVE | super::SWP_NOSIZE | super::SWP_NOACTIVATE,
    );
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
            let z = bar_zorder_flag(!super::fly::metro_fullscreen_open(), super::capture_overlay_active());
            super::SetWindowPos(
                hwnd,
                super::HWND_TOPMOST,
                0,
                0,
                0,
                0,
                super::SWP_NOMOVE | super::SWP_NOSIZE | super::SWP_NOACTIVATE | super::SWP_SHOWWINDOW | z,
            );
        }
    }
}

static PRIMARY_DEMOTED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

/// True when confirmed exclusive Direct3D fullscreen or QUNS presentation mode is active.
pub(crate) unsafe fn is_exclusive_fs() -> bool {
    super::exclusive_fullscreen() || super::quns_exclusive_fullscreen()
}

/// True when the primary bar was demoted behind a borderless/normal fullscreen window.
pub(crate) fn primary_demoted() -> bool {
    PRIMARY_DEMOTED.load(std::sync::atomic::Ordering::Relaxed)
}

/// Applies `HideMethod` to the primary bar and tracks whether it is currently Z-order demoted.
pub(crate) unsafe fn apply_primary_method(hwnd: super::HWND, method: HideMethod) {
    PRIMARY_DEMOTED.store(method == HideMethod::DemoteZOrder, std::sync::atomic::Ordering::Relaxed);
    apply_hide_method(hwnd, method);
}

/// Restores a stuck-hidden or Z-order-demoted primary bar immediately without taking focus.
pub(crate) unsafe fn restore_primary_bar(hwnd: super::HWND) {
    super::BAR_P.set(1.0);
    super::ShowWindow(hwnd, super::SW_SHOWNOACTIVATE);
    super::place(hwnd);
    apply_primary_method(hwnd, HideMethod::Topmost);
    super::InvalidateRect(hwnd, super::null(), 0);
}

#[cfg(test)]
#[path = "visibility_tests.rs"]
mod tests;
