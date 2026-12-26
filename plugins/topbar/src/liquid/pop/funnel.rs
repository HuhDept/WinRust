//! The genie: how a window's picture bends into a neck and runs down into its dock icon. Nothing here knows of windows.

use super::shape::{Area, Shape, Spring, spring};

const AWAY: (f32, f32) = (15.0, 0.97); // how fast (1/s) and how damped
const BACK: (f32, f32) = (17.0, 0.8); // it swings a little past the window's edges
const SWING: f32 = 0.35; // how much of that swing is seen

/// Where a window is between its place (0) and its icon (1).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Genie {
    pub(super) p: Spring,
    pub(super) away: bool,
}

/// The walls the rows run down between: the window's ends at `top`, the icon's at `foot`.
#[derive(Clone, Copy, Debug)]
pub(super) struct Funnel { win: (f32, f32), icon: (f32, f32), top: f32, foot: f32, bend: f32 }

impl Funnel {
    /// The left and right wall at `y`.
    pub(super) fn at(&self, y: f32) -> (f32, f32) {
        let k = crate::smooth(self.top, self.foot, y) * self.bend;
        (self.win.0 + (self.icon.0 - self.win.0) * k, self.win.1 + (self.icon.1 - self.win.1) * k)
    }
}

impl Genie {
    pub(super) const HERE: Genie = Genie { p: (0.0, 0.0), away: true };
    pub(super) const GONE: Genie = Genie { p: (1.0, 0.0), away: false };

    pub(super) fn step(&mut self, dt: f32) {
        self.p = if self.away { spring(self.p, 1.0, AWAY, dt) } else { spring(self.p, 0.0, BACK, dt) };
    }

    /// It is all in the icon, or back at rest.
    pub(super) fn over(&self) -> bool {
        if self.away { self.p.0 > 0.985 } else { self.p.0.abs() < 0.002 && self.p.1.abs() < 0.08 }
    }

    /// How much of it is seen: it fades only within the icon.
    pub(super) fn alpha(&self) -> f32 { 1.0 - crate::smooth(0.86, 1.0, self.p.0) }

    /// The window `win` on its way into `icon`, which lies below it.
    pub(super) fn shape(&self, win: Area, icon: Area) -> Shape {
        let p = self.p.0.min(1.0);
        if p <= 0.0 {
            // the swing: a little larger than the window, on all sides alike
            let d = (-p * SWING * 0.5 * (win[2] - win[0]).min(win[3] - win[1])).min(24.0);
            let f = Funnel { win: (win[0] - d, win[2] + d), icon: (win[0] - d, win[2] + d), top: win[1] - d, foot: win[3] + d, bend: 0.0 };
            return Shape::of(f, win[1] - d, win[3] + d);
        }
        let foot = (icon[1] + icon[3]) / 2.0;
        let mix = |a: f32, b: f32, k: f32| a + (b - a) * k;
        let bottom = mix(win[3], foot, crate::smooth(0.0, 0.55, p));
        let top = mix(win[1], foot - 2.0, crate::smooth(0.22, 1.0, p).powf(1.25));
        let f = Funnel { win: (win[0], win[2]), icon: (icon[0], icon[2]), top: win[1], foot: foot.max(win[1] + 1.0), bend: crate::smooth(0.0, 0.45, p) };
        Shape::of(f, top, bottom.max(top + 2.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const WIN: Area = [300.0, 100.0, 1500.0, 900.0];
    const ICON: Area = [980.0, 1010.0, 1030.0, 1060.0];

    fn run(mut g: Genie, dt: f32) -> (f32, f32) {
        let (mut t, mut low) = (0.0, 0.0f32);
        while !g.over() { g.step(dt); t += dt; low = low.min(g.p.0); assert!(t < 1.5); }
        (t, low)
    }

    #[test]
    fn it_starts_as_the_window_and_ends_in_the_icon() {
        let s = Genie::HERE.shape(WIN, ICON);
        assert_eq!((s.top, s.bottom, s.row(0.0), s.row(1.0)), (100.0, 900.0, (300.0, 1500.0), (300.0, 1500.0)));
        let s = Genie::GONE.shape(WIN, ICON);
        assert!(s.top >= 1010.0 && s.bottom <= 1060.0, "{s:?}");
        let (l, r) = s.row(1.0);
        assert!((l - 980.0).abs() < 1.0 && (r - 1030.0).abs() < 1.0);
    }

    #[test]
    fn the_lower_end_goes_first_and_narrows() {
        let s = Genie { p: (0.45, 0.0), away: true }.shape(WIN, ICON);
        let w = |v| { let (l, r) = s.row(v); r - l };
        assert!(s.bottom > 960.0 && s.top < 250.0, "{s:?}");
        assert!(w(0.0) > 1000.0 && w(1.0) < 160.0 && w(0.5) < w(0.0) && w(0.5) > w(1.0));
    }

    #[test]
    fn it_takes_as_long_at_any_rate_and_swings_once() {
        for (from, most) in [(Genie::HERE, 0.45), (Genie::GONE, 0.6)] {
            let t = [60.0, 100.0, 144.0].map(|hz| run(from, 1.0 / hz).0);
            assert!(t[0] < most, "{t:?}");
            assert!((t[0] - t[2]).abs() < 0.03, "{t:?}");
        }
        let low = run(Genie::GONE, 0.01).1;
        assert!(low < 0.0 && low > -0.04, "{low}");
    }

    #[test]
    fn it_turns_round_without_a_jump() {
        let mut g = Genie::HERE;
        for _ in 0..12 { g.step(0.01); }
        let a = g.shape(WIN, ICON);
        g.away = false;
        g.step(0.001);
        let b = g.shape(WIN, ICON);
        assert!((a.top - b.top).abs() < 12.0 && (a.bottom - b.bottom).abs() < 12.0, "{a:?} {b:?}");
    }

    #[test]
    fn rows_never_cross_or_leave_the_way() {
        for i in 0..=100 {
            let s = Genie { p: (i as f32 / 100.0, 0.0), away: true }.shape(WIN, ICON);
            for v in 0..=10 {
                let (l, r) = s.row(v as f32 / 10.0);
                assert!(l < r && l >= 299.0 && r <= 1501.0 && s.top < s.bottom && s.top >= 99.0 && s.bottom <= 1061.0);
            }
        }
    }
}
