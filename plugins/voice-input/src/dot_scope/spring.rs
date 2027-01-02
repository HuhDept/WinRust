//! Analytical damped harmonic oscillator ported from Hex (MIT License).
//! Source: https://github.com/anomalyco/hex (src/rune_hud/spring.rs)

use std::f32::consts::TAU;

#[derive(Debug, Clone, Copy)]
pub(crate) struct Spec {
    pub(crate) response: f32,
    pub(crate) bounce: f32,
}

impl Spec {
    pub(crate) const fn new(response: f32, bounce: f32) -> Self {
        Self { response, bounce }
    }

    pub(crate) const MORPH: Self = Self::new(0.30, 0.15);
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Spring {
    value: f32,
    velocity: f32,
    target: f32,
}

impl Spring {
    pub(crate) const fn new(value: f32) -> Self {
        Self { value, velocity: 0.0, target: value }
    }

    pub(crate) fn value(self) -> f32 {
        self.value
    }

    pub(crate) fn set_target(&mut self, target: f32) {
        self.target = target;
    }

    pub(crate) fn snap(&mut self, value: f32) {
        self.value = value;
        self.velocity = 0.0;
        self.target = value;
    }

    pub(crate) fn settled(self) -> bool {
        (self.value - self.target).abs() < 5e-4 && self.velocity.abs() < 5e-3
    }

    pub(crate) fn step(&mut self, dt: f32, spec: Spec) -> f32 {
        if dt <= 0.0 {
            return self.value;
        }
        let dt = dt.min(0.05);
        let omega = TAU / spec.response.max(1e-3);
        let zeta = (1.0 - spec.bounce).clamp(0.05, 1.5);
        let x0 = self.value - self.target;
        let v0 = self.velocity;

        let (x, v) = if (zeta - 1.0).abs() < 1e-4 {
            let e = (-omega * dt).exp();
            let a = x0;
            let b = v0 + omega * x0;
            (e * (a + b * dt), e * (b - omega * (a + b * dt)))
        } else if zeta < 1.0 {
            let wd = omega * (1.0 - zeta * zeta).sqrt();
            let e = (-zeta * omega * dt).exp();
            let a = x0;
            let b = (v0 + zeta * omega * x0) / wd;
            let (s, c) = (wd * dt).sin_cos();
            let x = e * (a * c + b * s);
            let v = e * ((b * wd - a * zeta * omega) * c - (a * wd + b * zeta * omega) * s);
            (x, v)
        } else {
            let sq = (zeta * zeta - 1.0).sqrt();
            let r1 = -omega * (zeta - sq);
            let r2 = -omega * (zeta + sq);
            let c1 = (v0 - r2 * x0) / (r1 - r2);
            let c2 = x0 - c1;
            let e1 = (r1 * dt).exp();
            let e2 = (r2 * dt).exp();
            (c1 * e1 + c2 * e2, c1 * r1 * e1 + c2 * r2 * e2)
        };

        self.value = self.target + x;
        self.velocity = v;
        if self.settled() {
            self.value = self.target;
            self.velocity = 0.0;
        }
        self.value
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn spring_reaches_target_and_settles() {
        let mut s = Spring::new(0.0);
        s.set_target(1.0);
        for _ in 0..180 {
            s.step(1.0 / 60.0, Spec::MORPH);
        }
        assert!(s.settled());
        assert!((s.value() - 1.0).abs() < 1e-3);
    }
}
