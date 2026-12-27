//! topbar: getting out of the way of full screen windows.
//! (split out of main.rs; shares its items through `super::*`).

use super::*;

thread_local! {
    pub(super) static AUTOHIDE: Cell<autohide::AutoHideState> = const { Cell::new(autohide::AutoHideState::new()) }; // primary bar auto-hide countdown state
    pub(super) static FS_OFF: Cell<u64> = const { Cell::new(0) }; // when a fullscreen window was last missing, ms (0 = it is there)
    pub(super) static FS_POLL: Cell<bool> = const { Cell::new(true) }; // timer 3 runs (set in main)
    pub(super) static BAR_REVEAL: Cell<bool> = const { Cell::new(false) }; // explicit taskbar reveal shortcut hold (#2950)
    static FS_FRONT: Cell<(isize, u64)> = const { Cell::new((0, 0)) }; // the window that holds the front and since when, ms
    static SCREEN_WAS_OWNED: Cell<bool> = const { Cell::new(false) }; // screen_owned() on the previous look
    static STRAY_REFIT_UNTIL: Cell<u64> = const { Cell::new(0) }; // brief window after a fullscreen state ends: re-seat stray windows
}


mod autohide;
mod capture;
mod detect;
mod dock;
mod exclusive;
mod rules;

pub(crate) use autohide::{AutoHideState, KeepOpen, classic_menu_on, keep_bar_awake, on_monitor, pointer_over_secondary_popup, primary_keep_open, primary_over_edge, should_dismiss_tray_flyout, step_primary_autohide, tray_in_use};
pub(crate) use capture::capture_overlay_fullscreen;
pub(crate) use detect::{desktop_class, fullscreen_now, fullscreen_monitors, bare, covers_monitor};
pub(crate) use exclusive::{exclusive_fullscreen, quns_exclusive_fullscreen, quns_fullscreen};
#[cfg(test)]
pub(crate) use detect::keeps_fullscreen;
pub(crate) use rules::{needs_fs_poll, shell_hook_checks_fullscreen};
#[cfg(test)]
pub(crate) use rules::{back_to_own_window, left_for_real};
#[cfg(test)]
pub(crate) use exclusive::{quns_is_exclusive_fullscreen, quns_is_fullscreen};
pub(crate) use dock::{bar_revealed, clear_bar_reveal, front_covers, fs_update, hide_delay, keep_in_place, toggle_bar_reveal};
#[cfg(test)]
pub(crate) use dock::{in_the_way, hide_for_fullscreen};

/// True for a short time after a fullscreen app, the clip overlay or a capture overlay released the screen: the only
/// time stray maximized windows that kept the fullscreen frame are re-seated. Outside it the timer enumerates nothing.
pub(crate) fn stray_refit_due() -> bool {
    unsafe { now_ms() < STRAY_REFIT_UNTIL.get() }
}

/// True while a fullscreen app, the WinRust clip overlay, or a capture overlay owns the screen. Windows sets the
/// work area to the whole monitor for them: that is not drift to correct, and the maximized windows are left alone
/// until the fullscreen state is over.
pub(crate) unsafe fn screen_owned() -> bool {
    let bar = BAR.load(Relaxed) as HWND;
    let owned = FULLSCREEN.load(Relaxed) || clip::running() || capture_overlay_fullscreen() || (!bar.is_null() && !fullscreen_monitors(bar).is_empty());
    if SCREEN_WAS_OWNED.replace(owned) && !owned {
        // A fullscreen app or capture overlay resets the work area by design: the drift left when it ends is a new
        // event, not Explorer answering a failed correction. Give it a fresh correction budget so rapid F11/overlay
        // cycles are not delayed by the anti-fight backoff, and arm the brief stray-window refit.
        reset_drift_gate();
        STRAY_REFIT_UNTIL.set(unsafe { now_ms() } + 5000);
    }
    owned
}

#[cfg(test)]
mod quns_tests {
    use super::{quns_is_exclusive_fullscreen, quns_is_fullscreen};

    #[test]
    fn matches_fullscreen_and_presentation_states() {
        assert!(!quns_is_fullscreen(1)); // QUNS_NOT_PRESENT
        assert!(quns_is_fullscreen(2));  // QUNS_BUSY
        assert!(quns_is_fullscreen(3));  // QUNS_RUNNING_D3D_FULL_SCREEN
        assert!(quns_is_fullscreen(4));  // QUNS_PRESENTATION_MODE
        assert!(!quns_is_fullscreen(5)); // QUNS_ACCEPTS_NOTIFICATIONS
        assert!(!quns_is_fullscreen(6)); // QUNS_QUIET_TIME
        assert!(!quns_is_fullscreen(7)); // QUNS_APP
    }

    #[test]
    fn exclusive_quns_excludes_borderless_busy_and_desktop_states() {
        assert!(!quns_is_exclusive_fullscreen(0)); // unknown
        assert!(!quns_is_exclusive_fullscreen(1)); // QUNS_NOT_PRESENT
        assert!(!quns_is_exclusive_fullscreen(2)); // QUNS_BUSY (borderless windowed game / video)
        assert!(quns_is_exclusive_fullscreen(3));  // QUNS_RUNNING_D3D_FULL_SCREEN
        assert!(quns_is_exclusive_fullscreen(4));  // QUNS_PRESENTATION_MODE
        assert!(!quns_is_exclusive_fullscreen(5)); // QUNS_ACCEPTS_NOTIFICATIONS
        assert!(!quns_is_exclusive_fullscreen(6)); // QUNS_QUIET_TIME
        assert!(!quns_is_exclusive_fullscreen(7)); // QUNS_APP
    }
}
