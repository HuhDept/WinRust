//! How a drop moves. A knob (`Thumb`) follows the pointer, lifts while held and changes shape as it speeds up and slows
//! down; what marks the item under the pointer (`Glide`) runs from one to the next, its front edge ahead of its back.

use std::f32::consts::TAU;
use std::time::Instant;

/// A damped spring: its value and speed. The step is exact, so it is the same at any frame rate.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Spring {
    pub v: f32,
    pub speed: f32,
}

impl Spring {
    pub fn at(v: f32) -> Self { Self { v, speed: 0.0 } }

    /// `dt` seconds towards `to`. `response`: its period in seconds, `z`: 1 arrives without swinging. False once what is
    /// left of the motion stays within `near`: it stands.
    pub fn step(&mut self, to: f32, (response, z): (f32, f32), dt: f32, near: f32) -> bool {
        let (w, z) = (TAU / response.max(0.01), z.clamp(0.05, 0.999));
        let (x0, v0) = (self.v - to, self.speed);
        let wd = w * (1.0 - z * z).sqrt();
        let e = (-z * w * dt).exp();
        let (s, c) = (wd * dt).sin_cos();
        let b = (v0 + z * w * x0) / wd;
        let (x, v) = (e * (x0 * c + b * s), e * (v0 * c - (z * w * b + wd * x0) * s));
        if x.hypot((v + z * w * x) / wd) < near || !(x + v).is_finite() {
            *self = Self::at(to);
            return false;
        }
        (self.v, self.speed) = (to + x, v);
        true
    }
}

/// The time since the last frame. A first one after a rest is an ordinary frame.
fn since(last: &mut Option<Instant>) -> f32 {
    let now = Instant::now();
    last.replace(now).map_or(1.0 / 60.0, |l| (now - l).as_secs_f32()).min(0.05)
}

/// A knob as it is seen now, px.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seen {
    pub x: f32, // its middle
    pub w: f32,
    pub h: f32,
    pub lift: f32, // 0: the solid knob, 1: clear glass
    pub turn: f32, // how far its light turns with its speed, radians
    pub moving: bool,
}

impl Seen {
    /// Its place around the height `cy`.
    pub fn at(&self, cy: f32) -> [f32; 4] { [self.x - self.w / 2.0, cy - self.h / 2.0, self.w, self.h] }
}

/// The knob of a slider, a switch or a row of choices. Its numbers are those of rust-glass's `Thumb` and `ThumbFlex::THUMB`.
#[derive(Clone, Copy, Debug, Default)]
pub struct Thumb {
    pos: Option<Spring>,
    lift: Spring,
    chase: Spring, // follows the speed; how fast it changes itself is the acceleration that shapes the drop
    last: Option<Instant>,
}

const FLEX: f32 = 0.159; // how much it gives way
const FLEX_AT: f32 = 2.4; // the acceleration for three quarters of that, 1000 px/s²
const CHASE: (f32, f32) = (0.628, 0.5);
const SETTLE: (f32, f32) = (0.36, 0.76);
const UP: (f32, f32) = (0.27, 0.72);
/// How it follows: on its way after a click, and in the hand.
pub(super) const WAY: (f32, f32) = (0.34, 0.80);
pub(super) const HAND: (f32, f32) = (0.085, 0.92);

impl Thumb {
    /// It goes somewhere by a click: glass for the way.
    pub fn hop(&mut self) { self.lift.v = self.lift.v.max(0.31); }

    /// The next frame: towards `to` (px), `held` by the pointer. `sizes`: at rest and lifted, px; `k`: the scale.
    pub fn frame(&mut self, to: f32, held: bool, sizes: [(f32, f32); 2], k: f32) -> Seen {
        let still = !crate::motion::enabled();
        let dt = since(&mut self.last);
        let s = if still { self.stand(to, held, sizes) } else { self.step(to, held, sizes, k, dt) };
        if !s.moving { self.last = None; }
        s
    }

    fn stand(&mut self, to: f32, held: bool, [rest, up]: [(f32, f32); 2]) -> Seen {
        (self.pos, self.lift, self.chase) = (Some(Spring::at(to)), Spring::at(held as u8 as f32), Spring::default());
        let (w, h) = if held { up } else { rest };
        Seen { x: to, w, h, lift: self.lift.v, turn: 0.0, moving: false }
    }

    pub(super) fn step(&mut self, to: f32, held: bool, [rest, up]: [(f32, f32); 2], k: f32, dt: f32) -> Seen {
        let k = k.max(0.5);
        let pos = self.pos.get_or_insert(Spring::at(to));
        let follow = if held {
            // tight in the hand, loose while it catches up with a press elsewhere
            let gap = ((((pos.v - to).abs() / up.0.max(1.0)) - 0.4) / 1.2).clamp(0.0, 1.0);
            (HAND.0 + 0.16 * gap * gap * (3.0 - 2.0 * gap), HAND.1)
        } else { WAY };
        let mut moving = pos.step(to, follow, dt, 0.02 * k);
        let far = (pos.v - to).abs() > rest.0 * 0.18;
        let raised = held || far && self.lift.v > 0.3; // up until it is nearly home
        moving |= self.lift.step(raised as u8 as f32, if raised { UP } else { SETTLE }, dt, 0.004);
        moving |= self.chase.step(pos.speed / k, CHASE, dt, 6.0);
        let lift = self.lift.v.clamp(0.0, 1.2);
        let part = |i: fn((f32, f32)) -> f32| i(rest) + (i(up) - i(rest)) * lift;
        let at = FLEX_AT * (rest.1 / k / 24.0).clamp(1.0, 3.0);
        let give = FLEX * (self.chase.speed / 1000.0 / at).tanh();
        let wide = 1.0 + give * (0.2 + 0.8 * lift.min(1.0));
        Seen { x: pos.v, w: part(|s| s.0) * wide, h: part(|s| s.1) / wide, lift: lift.min(1.0), turn: (pos.speed / k / 1800.0).clamp(-0.35, 0.35), moving }
    }
}

/// The mark on the item under the pointer or chosen by a key. It comes and goes where it is, and runs from one to the next.
#[derive(Clone, Copy, Debug, Default)]
pub struct Glide {
    edges: [Spring; 4], // left, top, right, bottom
    here: Spring,       // how much of it is there
    last: Option<Instant>,
}

const FRONT: (f32, f32) = (0.17, 0.90);
const BACK: (f32, f32) = (0.27, 0.90);
const COMES: (f32, f32) = (0.14, 0.999);

impl Glide {
    /// The next frame: towards `to` (left, top, width, height in px), or away. Where it is and how much of it is there,
    /// while there is any; and whether another frame is needed.
    pub fn frame(&mut self, to: Option<[f32; 4]>) -> (Option<([f32; 4], f32)>, bool) {
        let still = !crate::motion::enabled();
        let dt = if still { 10.0 } else { since(&mut self.last) };
        let out = self.step(to, dt);
        if !out.1 { self.last = None; }
        out
    }

    /// What it lies on was scrolled by `dy` px: it goes along.
    pub fn shift(&mut self, dy: f32) {
        self.edges[1].v += dy;
        self.edges[3].v += dy;
    }

    pub(super) fn step(&mut self, to: Option<[f32; 4]>, dt: f32) -> (Option<([f32; 4], f32)>, bool) {
        let mut moving = false;
        if let Some([x, y, w, h]) = to {
            let to = [x, y, x + w, y + h];
            if self.here.v < 0.05 { self.edges = to.map(Spring::at); } // it was away: it comes where it is wanted
            for (i, s) in self.edges.iter_mut().enumerate() {
                // the edge that leads the way is the quicker one
                let leads = (to[i] > s.v) == (i >= 2);
                moving |= s.step(to[i], if leads { FRONT } else { BACK }, dt, 0.1);
            }
        }
        moving |= self.here.step(to.is_some() as u8 as f32, COMES, dt, 0.01);
        let [l, t, r, b] = self.edges.map(|s| s.v);
        let here = self.here.v.clamp(0.0, 1.0);
        ((here > 0.0 && r > l && b > t).then_some(([l, t, r - l, b - t], here)), moving)
    }
}

#[cfg(test)]
mod tests {
    use super::super::SLIDER;
    use super::*;

    #[test]
    fn a_knob_lifts_in_the_hand_follows_and_comes_to_rest() {
        for (k, hz) in [(1.0, 60.0), (1.5, 144.0), (2.0, 30.0)] {
            let mut t = Thumb::default();
            let sizes = SLIDER.map(|s| (s.0 * k, s.1 * k));
            let s = t.step(100.0, false, sizes, k, 1.0 / hz);
            assert_eq!((s.x, s.w, s.lift, s.moving), (100.0, sizes[0].0, 0.0, false)); // it begins where it belongs
            let mut wide = (f32::MAX, 0.0f32);
            for i in 0..(hz as i32) {
                let s = t.step(100.0 + 90.0 * k * (i as f32 / hz * 9.0).sin(), true, sizes, k, 1.0 / hz);
                if i as f32 > hz / 3.0 {
                    assert!(s.lift > 0.9 && (s.w * s.h / (sizes[1].0 * sizes[1].1) - 1.0).abs() < 0.08, "{s:?}");
                    wide = (wide.0.min(s.w), wide.1.max(s.w));
                }
            }
            assert!(wide.1 > wide.0 * 1.05, "it gives way: {wide:?}");
            let mut n = 0;
            while t.step(40.0, false, sizes, k, 1.0 / hz).moving { n += 1; assert!(n < 3 * hz as i32, "it never stops"); }
            let s = t.step(40.0, false, sizes, k, 1.0 / hz);
            assert_eq!((s.x, s.w, s.h, s.lift), (40.0, sizes[0].0, sizes[0].1, 0.0));
        }
    }

    #[test]
    fn a_click_makes_it_glass_for_the_way() {
        let mut t = Thumb::default();
        t.step(0.0, false, SLIDER, 1.0, 0.016);
        t.hop();
        let most = (0..60).map(|_| t.step(120.0, false, SLIDER, 1.0, 0.016).lift).fold(0.0, f32::max);
        assert!(most > 0.6, "{most}");
    }

    #[test]
    fn the_mark_comes_in_place_runs_with_its_front_ahead_and_goes() {
        let mut g = Glide::default();
        assert_eq!(g.step(None, 0.016), (None, false)); // nothing to mark: no frames
        let (at, _) = g.step(Some([10.0, 10.0, 100.0, 30.0]), 0.016);
        assert_eq!(at.unwrap().0, [10.0, 10.0, 100.0, 30.0]);
        while g.step(Some([10.0, 10.0, 100.0, 30.0]), 0.016).1 {}
        let (mid, moving) = (0..4).map(|_| g.step(Some([10.0, 100.0, 100.0, 30.0]), 0.016)).last().unwrap();
        let mid = mid.unwrap().0;
        assert!(moving && mid[1] > 10.0 && mid[1] < 100.0 && mid[3] > 32.0, "{mid:?}"); // longer on its way
        let mut n = 0;
        while g.step(Some([10.0, 100.0, 100.0, 30.0]), 0.016).1 { n += 1; assert!(n < 60); }
        assert_eq!(g.step(Some([10.0, 100.0, 100.0, 30.0]), 0.016), (Some(([10.0, 100.0, 100.0, 30.0], 1.0)), false));
        while g.step(None, 0.016).1 { n += 1; assert!(n < 120); }
        assert_eq!(g.step(None, 0.016), (None, false));
        // one long frame, as with Windows' animation effects off
        assert_eq!(g.step(Some([1.0, 2.0, 3.0, 4.0]), 10.0), (Some(([1.0, 2.0, 3.0, 4.0], 1.0)), false));
    }
}
