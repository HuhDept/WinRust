//! The drop: where a panel's picture is on its way out of the button it belongs to. Nothing here knows of windows.

use super::funnel::Funnel;

/// left, top, right, bottom
pub(crate) type Area = [f32; 4];

const OPEN: [(f32, f32); 2] = [(19.0, 0.70), (16.5, 0.74)]; // how fast (1/s) and how damped: the length, then the width
const CLOSE: [(f32, f32); 2] = [(30.0, 0.98), (31.0, 0.98)]; // quicker, and it swings no more
const NECK: f32 = 1.75; // how narrow the end at the button stays on the way
const SWAY: f32 = 1.1; // px its waist gives per speed (1/s) of its length: it stretches thin and squashes wide, like jelly
const HANG: f32 = 0.35; // how long that end hangs on the button before it follows

/// A spring's place and speed.
pub(in crate::liquid) type Spring = (f32, f32);

/// The spring `(x, v)` after `dt` seconds on its way to `to`: exact, so frames of any length lead to the same place.
pub(in crate::liquid) fn spring((x, v): Spring, to: f32, (w, z): (f32, f32), dt: f32) -> Spring {
    let d = x - to;
    let wd = w * (1.0 - z * z).max(1e-6).sqrt();
    let e = (-z * w * dt).exp();
    let (sin, cos) = (wd * dt).sin_cos();
    let b = (v + z * w * d) / wd;
    let at = e * (d * cos + b * sin);
    (to + at, -z * w * at + e * wd * (b * cos - d * sin))
}

/// How far a pop is: 0 in the button, 1 the whole panel.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Motion {
    pub(super) long: Spring,
    pub(super) wide: Spring,
    pub(super) out: bool, // it opens
}

impl Motion {
    pub(super) const START: Motion = Motion { long: (0.0, 0.0), wide: (0.0, 0.0), out: true };
    pub(super) const WHOLE: Motion = Motion { long: (1.0, 0.0), wide: (1.0, 0.0), out: true };

    /// `dt` seconds later.
    pub(super) fn step(&mut self, dt: f32) {
        let (to, [l, w]) = if self.out { (1.0, OPEN) } else { (0.0, CLOSE) };
        self.long = spring(self.long, to, l, dt);
        self.wide = spring(self.wide, to, w, dt);
    }

    pub(super) fn over(&self) -> bool {
        let rests = |(x, v): Spring| (x - 1.0).abs() < 0.0015 && v.abs() < 0.06;
        if self.out { rests(self.long) && rests(self.wide) } else { self.long.0 < 0.04 }
    }

    /// How much of it is seen, 0..1.
    pub(super) fn alpha(&self) -> f32 {
        crate::smooth(0.0, 0.3, self.long.0)
    }

    /// Where `to` is now, coming out of `from`.
    pub(super) fn shape(&self, from: Area, to: Area) -> Shape {
        let (m, s) = (self.long.0.max(0.0), self.wide.0.max(0.0));
        let hangs = m - HANG * m * (1.0 - m).max(0.0);
        let mix = |i: usize, k: f32| from[i] + (to[i] - from[i]) * k;
        let mid = |a: Area, i: usize| (a[i] + a[i + 2]) / 2.0;
        // beside the panel (a dock at the left or right edge), or over or under it?
        let gap = |i: usize| (to[i] - from[i + 2]).max(from[i] - to[i + 2]);
        let beside = gap(0) > gap(1).max(0.0);
        let near = |i: usize| (mid(from, i) - to[i]).abs() <= (mid(from, i) - to[i + 2]).abs();
        let span = |i: usize| {
            let (a, b) = if near(i) { (hangs, m) } else { (m, hangs) };
            let (a, b) = (mix(i, a), mix(i + 2, b));
            if b - a < 2.0 { ((a + b) / 2.0 - 1.0, (a + b) / 2.0 + 1.0) } else { (a, b) }
        };
        if beside {
            let ((left, right), top, bottom) = (span(0), mix(1, s), mix(3, s));
            return Shape { top, bottom, left: [left; 2], right: [right; 2], s, neck: 0.0, top_near: true, sway: 0.0, funnel: None };
        }
        let (top, bottom) = span(1);
        let sway = (self.long.1 * SWAY).clamp(if self.out { -9.0 } else { -0.5 }, 9.0) * crate::smooth(0.7, 1.0, s);
        Shape { top, bottom, left: [from[0], to[0]], right: [from[2], to[2]], s, neck: NECK, top_near: near(1), sway, funnel: None }
    }
}

/// The outline of the drop: every row has its own left and right end.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Shape {
    pub(super) top: f32,
    pub(super) bottom: f32,
    left: [f32; 2],
    right: [f32; 2],
    s: f32,
    neck: f32,
    top_near: bool,
    sway: f32, // px its waist is drawn in
    funnel: Option<Funnel>, // a genie's: the rows run between its walls
}

impl Shape {
    /// A part of the funnel `f`.
    pub(super) fn of(f: Funnel, top: f32, bottom: f32) -> Shape {
        Shape { top, bottom, left: [0.0; 2], right: [0.0; 2], s: 1.0, neck: 0.0, top_near: false, sway: 0.0, funnel: Some(f) }
    }

    /// The ends of the row at `v` (0 the top one, 1 the last), before its corners are rounded.
    pub(super) fn row(&self, v: f32) -> (f32, f32) {
        if let Some(f) = &self.funnel { return f.at(self.top + v * (self.bottom - self.top)); }
        let far = if self.top_near { v } else { 1.0 - v };
        let s = self.s;
        // a neck, a shoulder and an even body
        let neck = 1.0 - crate::smooth(0.0, 0.75, far);
        let k = (s - (1.0 - s).max(0.0) * s * self.neck * neck).max(0.0);
        let mix = |e: [f32; 2]| e[0] + (e[1] - e[0]) * k;
        let waist = self.sway * (std::f32::consts::PI * v).sin();
        (mix(self.left) + waist, mix(self.right) - waist)
    }

    /// How far the row `dy` px from the nearer end of the drop is drawn in, for a round tip. `corner`: at rest.
    pub(super) fn inset(&self, dy: f32, corner: f32) -> f32 {
        let (l, r) = self.row(0.5);
        let round = (r - l).min(self.bottom - self.top) / 2.0;
        let r = corner.min(round).max((1.0 - self.s * self.s).clamp(0.0, 1.0) * round);
        if dy >= r { 0.0 } else { r - (r * r - (r - dy) * (r - dy)).max(0.0).sqrt() }
    }

    /// Its edges, for the tail on the one at the button.
    pub(super) fn edges(&self) -> Area {
        let (l, r) = self.row(0.5);
        [l, self.top, r, self.bottom]
    }

    /// The box around it.
    #[cfg(test)]
    pub(super) fn bounds(&self) -> Area {
        let rows = (0..=20).map(|i| self.row(i as f32 / 20.0));
        let (l, r) = rows.fold((f32::MAX, f32::MIN), |(a, b), (l, r)| (a.min(l), b.max(r)));
        [l, self.top, r, self.bottom]
    }
}
