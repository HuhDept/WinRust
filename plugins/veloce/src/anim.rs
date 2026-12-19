//! Time-based fades (hover, flyout appearing). Pure, tested. The window code steps them from a 60 Hz timer that
//! runs only while one is moving, so an idle bar does no animation work.

/// How long a full fade takes.
pub const FADE_MS: f32 = 120.0;
/// The animation timer's period.
pub const FRAME_MS: u32 = 16;

/// A value moving linearly toward its target; `eased` gives the curve to draw with.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Fade {
    pub value: f32,
    pub target: f32,
}

impl Fade {
    pub fn at(v: f32) -> Fade {
        Fade { value: v, target: v }
    }

    pub fn to(&mut self, target: f32) {
        self.target = target.clamp(0.0, 1.0);
    }

    pub fn moving(&self) -> bool {
        self.value != self.target
    }

    /// Advances by `dt_ms`; a whole fade takes `FADE_MS`. True while still moving.
    pub fn step(&mut self, dt_ms: f32) -> bool {
        let step = (dt_ms.max(0.0) / FADE_MS).min(1.0);
        if self.value < self.target {
            self.value = (self.value + step).min(self.target);
        } else if self.value > self.target {
            self.value = (self.value - step).max(self.target);
        }
        self.moving()
    }

    /// Smoothstep of the value: starts and ends gently.
    pub fn eased(&self) -> f32 {
        let t = self.value.clamp(0.0, 1.0);
        t * t * (3.0 - 2.0 * t)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reaches_target_in_fade_time() {
        let mut f = Fade::at(0.0);
        f.to(1.0);
        assert!(f.moving());
        assert!(f.step(FADE_MS / 2.0));
        assert!((f.value - 0.5).abs() < 1e-6);
        assert!(!f.step(FADE_MS), "overshoot stops at the target");
        assert_eq!(f.value, 1.0);
    }

    #[test]
    fn reverses_from_where_it_is() {
        let mut f = Fade::at(0.0);
        f.to(1.0);
        f.step(30.0);
        let mid = f.value;
        f.to(0.0);
        f.step(30.0);
        assert!(f.value < mid);
        assert!(!f.step(1000.0));
        assert_eq!(f.value, 0.0);
    }

    #[test]
    fn easing_keeps_ends() {
        assert_eq!(Fade::at(0.0).eased(), 0.0);
        assert_eq!(Fade::at(1.0).eased(), 1.0);
        assert_eq!(Fade::at(0.5).eased(), 0.5);
        assert!(Fade::at(0.1).eased() < 0.1);
    }

    #[test]
    fn target_is_clamped_and_time_never_goes_back() {
        let mut f = Fade::at(0.0);
        f.to(5.0);
        assert_eq!(f.target, 1.0);
        f.step(-10.0);
        assert_eq!(f.value, 0.0);
    }
}
