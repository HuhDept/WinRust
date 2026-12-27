//! The outline of a drop, and curves worked out once for all its pixels.

/// A rounded rectangle with the corners of rust-glass's `Corner::Capsule` and `Corner::Radius`: superellipses.
pub(super) struct Shape { pub(super) hw: f32, pub(super) hh: f32, rx: f32, ry: f32, round: Table<3> }

impl Shape {
    #[inline]
    pub(super) fn of(w: f32, h: f32, rad: f32) -> Shape {
        let (hw, hh) = (w / 2.0, h / 2.0);
        let half = hw.min(hh);
        let (rx, ry, n) = if rad >= half {
            // round ends, drawn out along the long side; a nearly square one stays a circle
            let long = ((hw.max(hh) / half.max(0.05) - 1.0) / 0.3).clamp(0.0, 1.0);
            let out = |side: f32| half + ((half * 1.16).min(side) - half) * long;
            (out(hw), out(hh), 2.0 + 0.18 * long)
        } else {
            let room = ((half - rad) / (rad * 0.35).max(0.01)).clamp(0.0, 1.0);
            let r = rad * (1.0 + 0.35 * room);
            (r, r, 2.0 + 0.83 * room)
        };
        // a corner at a point `u` as far along its longer side as 1 along the other: how far out, and where it faces there
        let round = Table::of(0.0, 1.0, 256.0, |u| {
            let l = (1.0 + u.powf(n)).powf(1.0 / n);
            [l, (1.0 / l).powf(n - 1.0), (u / l).powf(n - 1.0)]
        });
        Shape { hw, hh, rx: rx.max(0.01), ry: ry.max(0.01), round }
    }

    /// How far outside its outline a point is (negative: inside), and the way out.
    #[inline]
    pub(super) fn dist(&self, x: f32, y: f32) -> (f32, f32, f32) {
        let (qx, qy) = (x.abs() - (self.hw - self.rx), y.abs() - (self.hh - self.ry));
        let (sx, sy) = (if x < 0.0 { -1.0 } else { 1.0 }, if y < 0.0 { -1.0 } else { 1.0 });
        if qx > 0.0 && qy > 0.0 {
            let (ux, uy) = (qx / self.rx, qy / self.ry);
            let most = ux.max(uy);
            let [l, a, b] = self.round.at(ux.min(uy) / most);
            let l = l * most;
            let (gx, gy) = if ux > uy { (a / self.rx, b / self.ry) } else { (b / self.rx, a / self.ry) };
            let g = gx.hypot(gy).max(1e-5);
            ((l - 1.0) / g, sx * gx / g, sy * gy / g)
        } else if qx - self.rx > qy - self.ry {
            (qx - self.rx, sx, 0.0)
        } else {
            (qy - self.ry, 0.0, sy)
        }
    }
}

/// `N` curves over the same line, read between their points.
pub(super) struct Table<const N: usize> { from: f32, fine: f32, all: Vec<[f32; N]> }

impl<const N: usize> Table<N> {
    /// From `from` to `to`, `fine` points to one.
    pub(super) fn of(from: f32, to: f32, fine: f32, f: impl Fn(f32) -> [f32; N]) -> Self {
        Table { from, fine, all: (0..((to - from).max(0.0) * fine) as usize + 3).map(|i| f(from + i as f32 / fine)).collect() }
    }

    #[inline]
    pub(super) fn at(&self, x: f32) -> [f32; N] {
        let x = ((x - self.from) * self.fine).clamp(0.0, (self.all.len() - 2) as f32);
        let (i, t) = (x as usize, x.fract());
        let (a, b) = (&self.all[i], &self.all[i + 1]);
        std::array::from_fn(|n| a[n] + (b[n] - a[n]) * t)
    }
}
