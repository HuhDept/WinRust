//! Animacao com aceleracao e freio e rolagem de texto cortado.
use std::time::{Duration, Instant};

/// Valor que desliza ate o destino, acelerando e freando.
#[derive(Clone, Copy)]
pub struct Anim { from: f64, to: f64, start: Instant, ms: f64 }
impl Anim {
    pub fn at(v: f64) -> Anim { Anim { from: v, to: v, start: Instant::now(), ms: 0.0 } }
    pub fn go(&mut self, to: f64, ms: u64, delay: u64) {
        if self.to == to { return }
        *self = Anim { from: self.now(), to, start: Instant::now() + Duration::from_millis(delay), ms: ms as f64 };
    }
    pub fn now(&self) -> f64 {
        let p = Instant::now().saturating_duration_since(self.start).as_secs_f64() * 1000.0 / self.ms.max(0.001);
        if p >= 1.0 { return self.to }
        self.from + (self.to - self.from) * ease(p)
    }
    pub fn moving(&self) -> bool { self.from != self.to && self.start.elapsed().as_secs_f64() * 1000.0 < self.ms }
}

/// Curva cubica de entrada e saida para p em [0, 1].
pub(super) fn ease(p: f64) -> f64 {
    let p = p.clamp(0.0, 1.0);
    if p < 0.5 { 4.0 * p * p * p } else { 1.0 - (2.0 - 2.0 * p).powi(3) / 2.0 }
}

/// Os textos cortados deslizam ate o fim e voltam, a 30 px por segundo.
pub(super) fn slide(t: f64, extra: f64) -> f64 {
    let (go, wait) = ((extra / 30.0).max(0.6), 0.9);
    let t = t % (2.0 * wait + 2.0 * go);
    if t < wait { 0.0 } else if t < wait + go { extra * (t - wait) / go } else if t < 2.0 * wait + go { extra } else { extra * (1.0 - (t - 2.0 * wait - go) / go) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn ease_clamps_and_is_symmetric() {
        assert_eq!(ease(-0.5), 0.0);
        assert_eq!(ease(0.0), 0.0);
        assert!((ease(0.5) - 0.5).abs() < 1e-12);
        assert_eq!(ease(1.0), 1.0);
        assert_eq!(ease(1.5), 1.0);
        assert!((ease(0.25) - 0.0625).abs() < 1e-12);
        assert!((ease(0.25) + ease(0.75) - 1.0).abs() < 1e-12);
    }

    #[test]
    fn anim_at_is_stationary_and_go_ignores_same_target() {
        let mut a = Anim::at(10.0);
        assert_eq!(a.now(), 10.0);
        assert!(!a.moving());
        a.go(10.0, 200, 0);
        assert!(!a.moving());
        a.go(20.0, 500, 0);
        assert!(a.moving());
    }

    #[test]
    fn slide_waits_ramps_holds_and_returns() {
        let extra = 60.0; // go = 2.0s, wait = 0.9s, cycle = 5.8s
        assert_eq!(slide(0.0, extra), 0.0);
        assert_eq!(slide(0.8, extra), 0.0);
        assert!((slide(1.9, extra) - 30.0).abs() < 1e-9);
        assert_eq!(slide(3.0, extra), extra);
        assert!((slide(4.8, extra) - 30.0).abs() < 1e-9);
        assert!((slide(5.8, extra) - 0.0).abs() < 1e-9);
    }
}
