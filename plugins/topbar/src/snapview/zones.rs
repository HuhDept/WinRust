//! Zones for a Shift-drag: which pixels of a monitor each zone covers and which one the pointer picks. Pure; the layouts
//! themselves are in `winrust_common::zones`.
use super::*;
use winrust_common::zones::{Class, Zones};

/// Within this distance (px at 100 %) of the line between two zones the window takes both.
const BOTH: i32 = 20;
/// Zones narrower or lower than this (px) are of no use: none are offered.
const LEAST: i32 = 100;

/// The zones of one monitor: its columns (left, right) and rows (top, bottom).
#[derive(Clone, PartialEq, Eq, Debug)]
pub(crate) struct Plan {
    xs: Vec<(i32, i32)>,
    ys: Vec<(i32, i32)>,
}

/// Divides `from..to` by `shares` with `gap` before, between and after the parts.
fn divide(from: i32, to: i32, shares: &[f64], gap: i32) -> Option<Vec<(i32, i32)>> {
    let n = shares.len() as i32;
    let room = to - from - gap * (n + 1);
    if n == 0 || room < n * LEAST {
        return None;
    }
    let sum: f64 = shares.iter().sum();
    // each line is rounded from the start, so that the rounding never adds up and the last part ends on the margin
    let line = |upto: usize| (f64::from(room) * shares[..upto].iter().sum::<f64>() / sum).round() as i32;
    Some((0..shares.len()).map(|i| (from + gap * (i as i32 + 1) + line(i), from + gap * (i as i32 + 1) + line(i + 1))).collect())
}

/// The part `v` is on, or two neighbours together within `near` of the line between them.
fn span(parts: &[(i32, i32)], v: i32, near: i32) -> (i32, i32) {
    let mut on = parts[0];
    for p in parts.windows(2) {
        let mid = p[0].1 + (p[1].0 - p[0].1) / 2;
        if (v - mid).abs() <= near {
            return (p[0].0, p[1].1);
        }
        if v > mid {
            on = p[1];
        }
    }
    on
}

impl Plan {
    /// For a monitor with the work area `work`; None when it has no zones.
    pub(crate) fn new(z: &Zones, monitor: Rt, work: Rt, dpi: i32) -> Option<Self> {
        let grid = z.grid(Class::of(monitor.2 - monitor.0, monitor.3 - monitor.1));
        let gap = z.gap * dpi / 96;
        Some(Self { xs: divide(work.0, work.2, &grid.cols, gap)?, ys: divide(work.1, work.3, &vec![1.0; grid.rows], gap)? })
    }

    pub(crate) fn xs(&self) -> &[(i32, i32)] {
        &self.xs
    }

    pub(crate) fn ys(&self) -> &[(i32, i32)] {
        &self.ys
    }

    pub(crate) fn zones(&self) -> Vec<Rt> {
        self.ys.iter().flat_map(|y| self.xs.iter().map(move |x| (x.0, y.0, x.1, y.1))).collect()
    }

    /// The place for a pointer at `pt`: one zone, two near the line between them, four where the lines cross.
    pub(crate) fn pick(&self, pt: POINT, dpi: i32) -> Rt {
        let near = BOTH * dpi / 96;
        let (x, y) = (span(&self.xs, pt.x, near), span(&self.ys, pt.y, near));
        (x.0, y.0, x.1, y.1)
    }
}

/// Shift may be let go together with the button, and the drop is reported a moment later: this much later it still counts.
pub(crate) const SHIFT_GRACE_MS: u64 = 100;

pub(crate) fn shift_counts(held: bool, seen: Option<u64>, now: u64) -> bool {
    held || seen.is_some_and(|t| now.saturating_sub(t) <= SHIFT_GRACE_MS)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ASUS: Rt = (0, 0, 5120, 1440);

    fn plan(text: &str, m: Rt, dpi: i32) -> Option<Plan> {
        Plan::new(&Zones::parse(text), m, m, dpi)
    }
    fn at(p: &Plan, x: i32, y: i32) -> Rt {
        p.pick(POINT { x, y }, 96)
    }

    #[test]
    fn a_super_ultrawide_gets_a_wide_middle() {
        let z = plan("", ASUS, 96).unwrap().zones();
        assert_eq!(z, [(16, 16, 1280, 1424), (1296, 16, 3824, 1424), (3840, 16, 5104, 1424)]);
        // the gap grows with the scale; a bar takes its strip off the work area
        let z = Plan::new(&Zones::default(), ASUS, (0, 60, 5120, 1440), 120).unwrap().zones();
        assert_eq!((z[0].0, z[0].1, z[2].2, z[2].3), (20, 80, 5100, 1420));
        assert!(z.windows(2).all(|p| p[1].0 - p[0].2 == 20));
        // no gap: the zones touch and fill the screen
        let z = plan("gap = 0", ASUS, 96).unwrap().zones();
        assert_eq!(z, [(0, 0, 1280, 1440), (1280, 0, 3840, 1440), (3840, 0, 5120, 1440)]);
    }

    #[test]
    fn a_monitor_left_of_the_primary_one_has_negative_coordinates() {
        let p = plan("", (-5120, 0, 0, 1440), 96).unwrap();
        let z = p.zones();
        assert_eq!((z[0].0, z[2].2, at(&p, -2560, 700)), (-5104, -16, z[1]));
    }

    #[test]
    fn each_kind_of_monitor_has_its_own_layout() {
        let (lg, hd) = ((5120, 0, 7680, 1080), (0, 0, 1920, 1080));
        assert!(plan("", lg, 96).is_none() && plan("", hd, 96).is_none());
        let t = "ultrawide = 1 1 1\nother = 60 40";
        assert_eq!([ASUS, lg, hd].map(|m| plan(t, m, 96).unwrap().zones().len()), [3, 3, 2]);
        assert!(plan("super-ultrawide = off", ASUS, 96).is_none());
    }

    #[test]
    fn rows_make_a_grid() {
        let p = plan("other = 1 1 x 2\ngap = 0", (0, 0, 1920, 1080), 96).unwrap();
        assert_eq!(p.zones(), [(0, 0, 960, 540), (960, 0, 1920, 540), (0, 540, 960, 1080), (960, 540, 1920, 1080)]);
        assert_eq!(at(&p, 1500, 900), (960, 540, 1920, 1080));
        assert_eq!(at(&p, 960, 100), (0, 0, 1920, 540));
        assert_eq!(at(&p, 100, 540), (0, 0, 960, 1080));
        assert_eq!(at(&p, 960, 540), (0, 0, 1920, 1080));
    }

    #[test]
    fn zones_too_small_to_use_are_not_offered() {
        assert!(plan("super-ultrawide = 1 1 1 1 1 1 1 1 1 1 1 1", (0, 0, 1200, 400), 96).is_none());
        assert!(plan("other = 1 x 6", (0, 0, 800, 600), 96).is_none());
    }

    #[test]
    fn the_pointer_picks_one_zone_or_two_on_the_line() {
        let p = plan("", ASUS, 96).unwrap();
        let z = p.zones();
        assert_eq!([0, 1200, 2560, 5119, 3832 + BOTH + 1].map(|x| at(&p, x, 700)), [z[0], z[0], z[1], z[2], z[2]]);
        assert_eq!(at(&p, 1288, 700), (16, 16, 3824, 1424));
        assert_eq!(at(&p, 3832 + BOTH, 700), (1296, 16, 5104, 1424));
    }

    #[test]
    fn shift_let_go_with_the_button_still_counts() {
        assert!(shift_counts(true, None, 5_000));
        assert!(shift_counts(false, Some(4_950), 5_000));
        assert!(!shift_counts(false, Some(4_000), 5_000)); // let go on purpose: the window drops where it is
        assert!(!shift_counts(false, None, 5_000));
    }
}
