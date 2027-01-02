//! Pure easing curves with Newton-Raphson + bisection cubic-Bezier evaluation.
//!
//! Zero Win32 dependencies; safe for unit tests and `panic = "unwind"` crates.

/// Timing function mapping normalized progress `t in [0.0, 1.0]` to eased progress in `[0.0, 1.0]`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Easing {
    /// Holds `0.0` until `t >= 1.0`, then jumps to `1.0` (classic instant transitions).
    StepEnd,
    /// Constant velocity `f(t) = t`.
    Linear,
    /// CSS/WinUI cubic-Bezier curve with endpoints `(0, 0)` and `(1, 1)`.
    CubicBezier { x1: f32, y1: f32, x2: f32, y2: f32 },
}

impl Easing {
    /// Windows 8 / Metro entrance curve `cubic-bezier(0.1, 0.9, 0.2, 1.0)`.
    pub const WIN8_ENTER: Self = Self::CubicBezier { x1: 0.1, y1: 0.9, x2: 0.2, y2: 1.0 };
    /// Windows 11 / Fluent direct-in curve `cubic-bezier(0.0, 0.0, 0.0, 1.0)`.
    pub const WIN11_DIRECT_IN: Self = Self::CubicBezier { x1: 0.0, y1: 0.0, x2: 0.0, y2: 1.0 };
    /// Windows 11 / Fluent point-to-point curve `cubic-bezier(0.55, 0.55, 0.0, 1.0)`.
    pub const WIN11_POINT_TO_POINT: Self = Self::CubicBezier { x1: 0.55, y1: 0.55, x2: 0.0, y2: 1.0 };
    /// Windows 11 / Fluent smooth-out exit curve `cubic-bezier(1.0, 0.0, 1.0, 1.0)`.
    pub const WIN11_SMOOTH_OUT: Self = Self::CubicBezier { x1: 1.0, y1: 0.0, x2: 1.0, y2: 1.0 };

    /// Samples the easing curve at normalized time `t`.
    ///
    /// Exact at endpoints (`t <= 0.0 => 0.0`, `t >= 1.0 => 1.0`) and clamped to `[0.0, 1.0]`.
    pub fn sample(self, t: f32) -> f32 {
        if !t.is_finite() || t <= 0.0 {
            return 0.0;
        }
        if t >= 1.0 {
            return 1.0;
        }
        match self {
            Self::StepEnd => 0.0,
            Self::Linear => t,
            Self::CubicBezier { x1, y1, x2, y2 } => eval_cubic_bezier(t, x1, y1, x2, y2).clamp(0.0, 1.0),
        }
    }
}

fn sample_poly(u: f32, p1: f32, p2: f32) -> f32 {
    let c = 3.0 * p1;
    let b = 3.0 * (p2 - p1) - c;
    let a = 1.0 - c - b;
    ((a * u + b) * u + c) * u
}

fn sample_deriv(u: f32, p1: f32, p2: f32) -> f32 {
    let c = 3.0 * p1;
    let b = 3.0 * (p2 - p1) - c;
    let a = 1.0 - c - b;
    (3.0 * a * u + 2.0 * b) * u + c
}

/// Solves `X(u) = target_x` using Newton-Raphson with a guaranteed-convergent bisection fallback,
/// then returns `Y(u)`.
fn eval_cubic_bezier(target_x: f32, x1: f32, y1: f32, x2: f32, y2: f32) -> f32 {
    const EPS: f32 = 1e-6;
    let x1 = x1.clamp(0.0, 1.0);
    let x2 = x2.clamp(0.0, 1.0);

    // Fast path: Newton-Raphson.
    let mut u = target_x;
    for _ in 0..8 {
        let err = sample_poly(u, x1, x2) - target_x;
        if err.abs() < EPS {
            return sample_poly(u, y1, y2);
        }
        let d = sample_deriv(u, x1, x2);
        if d.abs() < 1e-6 {
            break;
        }
        let next = u - err / d;
        if !(0.0..=1.0).contains(&next) {
            break;
        }
        u = next;
    }

    // Fallback: bisection on [0.0, 1.0] (always converges for monotonic X(u)).
    let (mut lo, mut hi) = (0.0f32, 1.0f32);
    u = 0.5;
    for _ in 0..24 {
        let x = sample_poly(u, x1, x2);
        let err = x - target_x;
        if err.abs() < EPS || (hi - lo) < EPS {
            break;
        }
        if x < target_x {
            lo = u;
        } else {
            hi = u;
        }
        u = 0.5 * (lo + hi);
    }
    sample_poly(u, y1, y2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn verified_bezier_curves_are_exact_at_endpoints_and_monotonic() {
        let curves = [
            Easing::WIN8_ENTER,
            Easing::WIN11_DIRECT_IN,
            Easing::WIN11_POINT_TO_POINT,
            Easing::WIN11_SMOOTH_OUT,
            Easing::Linear,
        ];
        for curve in curves {
            assert_eq!(curve.sample(-0.5), 0.0, "{curve:?}");
            assert_eq!(curve.sample(0.0), 0.0, "{curve:?}");
            assert_eq!(curve.sample(1.0), 1.0, "{curve:?}");
            assert_eq!(curve.sample(1.5), 1.0, "{curve:?}");
            assert_eq!(curve.sample(f32::NAN), 0.0, "{curve:?}");

            let mut prev = 0.0f32;
            for i in 1..=100 {
                let t = i as f32 / 100.0;
                let y = curve.sample(t);
                assert!((0.0..=1.0).contains(&y), "out of bounds {y} at t={t} for {curve:?}");
                assert!(y + 1e-5 >= prev, "non-monotonic {prev} -> {y} at t={t} for {curve:?}");
                prev = y;
            }
        }
        // Deceleration curves rise above linear at midpoint; exit curve stays below linear.
        assert!(Easing::WIN8_ENTER.sample(0.5) > 0.7);
        assert!(Easing::WIN11_DIRECT_IN.sample(0.5) > 0.7);
        assert!(Easing::WIN11_SMOOTH_OUT.sample(0.5) < 0.3);
    }

    #[test]
    fn step_end_jumps_to_one_only_at_end() {
        assert_eq!(Easing::StepEnd.sample(0.0), 0.0);
        assert_eq!(Easing::StepEnd.sample(0.5), 0.0);
        assert_eq!(Easing::StepEnd.sample(0.9999), 0.0);
        assert_eq!(Easing::StepEnd.sample(1.0), 1.0);
        assert_eq!(Easing::StepEnd.sample(2.0), 1.0);
    }
}
