//! Pure motion policy derived from theme capabilities and elapsed-time animation tracks.
//!
//! Designed to pair with `common::frames::next` + `std::time::Instant`, while honoring
//! Windows' reduced-motion setting (`SPI_GETCLIENTAREAANIMATION`) by collapsing all visual
//! animation durations to `0 ms`.

use crate::style::spec::{BarSurfaceKind, ChromeKind};

use super::curve::Easing;

/// Semantic role of a UI transition or delay.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum MotionRole {
    ControlState,
    Enter,
    PointToPoint,
    Exit,
    Fade,
    HoverDelay,
}

/// Duration and easing pair for one visual transition role.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct MotionSpec {
    pub duration_ms: u32,
    pub easing: Easing,
}

/// Complete kinetic policy derived from resolved theme capabilities (pure, no `Style::*`).
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct MotionPolicy {
    pub control_state: MotionSpec,
    pub enter: MotionSpec,
    pub point_to_point: MotionSpec,
    pub exit: MotionSpec,
    pub fade: MotionSpec,
    pub hover_delay_ms: u32,
}

impl MotionPolicy {
    /// Derives a `MotionPolicy` from chrome and bar-surface capabilities without matching `Style::*`.
    pub const fn derive_from(window_chrome: ChromeKind, bar_surface: BarSurfaceKind) -> Self {
        match (window_chrome, bar_surface) {
            (ChromeKind::Win98Bevel | ChromeKind::WinXpLuna, _)
            | (_, BarSurfaceKind::Win98Bevel | BarSurfaceKind::WinXpLuna) => Self::classic_instant(),
            (ChromeKind::Win7Gloss, _)
            | (_, BarSurfaceKind::Win7Aero | BarSurfaceKind::Win7Dark) => Self::aero_win7(),
            (ChromeKind::Glass, _) | (_, BarSurfaceKind::LiquidGlass) => Self::liquid_glass(),
            (ChromeKind::Modern, _) => Self::modern_fluent(),
        }
    }

    /// Returns the `MotionSpec` configured for `role`.
    pub const fn spec(&self, role: MotionRole) -> MotionSpec {
        match role {
            MotionRole::ControlState => self.control_state,
            MotionRole::Enter => self.enter,
            MotionRole::PointToPoint => self.point_to_point,
            MotionRole::Exit => self.exit,
            MotionRole::Fade => self.fade,
            MotionRole::HoverDelay => MotionSpec { duration_ms: self.hover_delay_ms, easing: Easing::StepEnd },
        }
    }

    /// Returns the effective duration in milliseconds for `role`.
    ///
    /// Collapses to `0` for all visual roles (`ControlState | Enter | PointToPoint | Exit | Fade`)
    /// when `reduced_motion == true`, while preserving `HoverDelay` timing.
    pub const fn effective_duration_ms(&self, role: MotionRole, reduced_motion: bool) -> u32 {
        match role {
            MotionRole::HoverDelay => self.hover_delay_ms,
            _ if reduced_motion => 0,
            MotionRole::ControlState => self.control_state.duration_ms,
            MotionRole::Enter => self.enter.duration_ms,
            MotionRole::PointToPoint => self.point_to_point.duration_ms,
            MotionRole::Exit => self.exit.duration_ms,
            MotionRole::Fade => self.fade.duration_ms,
        }
    }

    /// Creates a `MotionTrack` for `role`.
    pub const fn track(&self, role: MotionRole) -> MotionTrack {
        MotionTrack::from_spec(self.spec(role))
    }

    const fn modern_fluent() -> Self {
        Self {
            control_state: MotionSpec { duration_ms: 83, easing: Easing::Linear },
            enter: MotionSpec { duration_ms: 250, easing: Easing::WIN11_DIRECT_IN },
            point_to_point: MotionSpec { duration_ms: 187, easing: Easing::WIN11_POINT_TO_POINT },
            exit: MotionSpec { duration_ms: 167, easing: Easing::WIN11_SMOOTH_OUT },
            fade: MotionSpec { duration_ms: 150, easing: Easing::Linear },
            hover_delay_ms: 300,
        }
    }

    const fn aero_win7() -> Self {
        Self {
            control_state: MotionSpec { duration_ms: 120, easing: Easing::Linear },
            enter: MotionSpec { duration_ms: 200, easing: Easing::WIN8_ENTER },
            point_to_point: MotionSpec { duration_ms: 180, easing: Easing::WIN8_ENTER },
            exit: MotionSpec { duration_ms: 150, easing: Easing::Linear },
            fade: MotionSpec { duration_ms: 180, easing: Easing::Linear },
            hover_delay_ms: 400,
        }
    }

    const fn liquid_glass() -> Self {
        Self {
            control_state: MotionSpec { duration_ms: 140, easing: Easing::WIN11_DIRECT_IN },
            enter: MotionSpec { duration_ms: 240, easing: Easing::WIN11_DIRECT_IN },
            point_to_point: MotionSpec { duration_ms: 220, easing: Easing::WIN11_POINT_TO_POINT },
            exit: MotionSpec { duration_ms: 160, easing: Easing::WIN11_SMOOTH_OUT },
            fade: MotionSpec { duration_ms: 180, easing: Easing::Linear },
            hover_delay_ms: 250,
        }
    }

    pub const fn classic_instant() -> Self {
        let zero = MotionSpec { duration_ms: 0, easing: Easing::StepEnd };
        Self {
            control_state: zero,
            enter: zero,
            point_to_point: zero,
            exit: zero,
            fade: zero,
            hover_delay_ms: 0,
        }
    }
}

/// Pure elapsed-time animation track driven by `common::frames::next` + `std::time::Instant`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct MotionTrack {
    pub duration_ms: u32,
    pub easing: Easing,
}

impl MotionTrack {
    pub const fn new(duration_ms: u32, easing: Easing) -> Self {
        Self { duration_ms, easing }
    }

    pub const fn from_spec(spec: MotionSpec) -> Self {
        Self { duration_ms: spec.duration_ms, easing: spec.easing }
    }

    /// Evaluates eased progress in `[0.0, 1.0]` at `elapsed_ms`.
    ///
    /// Returns `1.0` immediately when `reduced_motion == true` or `duration_ms == 0`.
    pub fn progress(&self, elapsed_ms: u32, reduced_motion: bool) -> f32 {
        if reduced_motion || self.duration_ms == 0 || elapsed_ms >= self.duration_ms {
            return 1.0;
        }
        self.easing.sample(elapsed_ms as f32 / self.duration_ms as f32)
    }

    /// Returns `true` when the track has reached its end state.
    pub const fn is_done(&self, elapsed_ms: u32, reduced_motion: bool) -> bool {
        reduced_motion || self.duration_ms == 0 || elapsed_ms >= self.duration_ms
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reduced_motion_collapses_all_visual_roles_to_zero() {
        let visual_roles = [
            MotionRole::ControlState,
            MotionRole::Enter,
            MotionRole::PointToPoint,
            MotionRole::Exit,
            MotionRole::Fade,
        ];
        for (chrome, surface) in [
            (ChromeKind::Modern, BarSurfaceKind::Frosted),
            (ChromeKind::Win7Gloss, BarSurfaceKind::Win7Aero),
            (ChromeKind::Glass, BarSurfaceKind::LiquidGlass),
            (ChromeKind::Win98Bevel, BarSurfaceKind::Win98Bevel),
        ] {
            let policy = MotionPolicy::derive_from(chrome, surface);
            for role in visual_roles {
                assert_eq!(policy.effective_duration_ms(role, true), 0, "{chrome:?}/{role:?}");
                let track = policy.track(role);
                assert_eq!(track.progress(0, true), 1.0, "{chrome:?}/{role:?}");
                assert!(track.is_done(0, true), "{chrome:?}/{role:?}");
            }
        }
    }

    #[test]
    fn motion_track_advances_monotonically_and_finishes() {
        let policy = MotionPolicy::derive_from(ChromeKind::Modern, BarSurfaceKind::Frosted);
        let track = policy.track(MotionRole::Enter);
        assert_eq!(track.duration_ms, 250);
        assert!(!track.is_done(0, false));
        assert_eq!(track.progress(0, false), 0.0);
        let mid = track.progress(125, false);
        assert!(mid > 0.0 && mid < 1.0);
        assert!(!track.is_done(249, false));
        assert!(track.is_done(250, false));
        assert_eq!(track.progress(250, false), 1.0);
        assert_eq!(track.progress(500, false), 1.0);
    }

    #[test]
    fn classic_bevel_policy_is_instant() {
        let policy = MotionPolicy::derive_from(ChromeKind::Win98Bevel, BarSurfaceKind::Win98Bevel);
        assert_eq!(policy.effective_duration_ms(MotionRole::Enter, false), 0);
        let track = policy.track(MotionRole::Enter);
        assert_eq!(track.progress(0, false), 1.0);
        assert!(track.is_done(0, false));
    }
}
