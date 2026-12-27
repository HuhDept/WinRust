//! The layout being edited and where its handles are on the screen. Pure: no Windows calls.
use crate::snapview::zones::Plan;
use winrust_common::zones::{Class, Grid, Zones};

/// left, top, right, bottom in pixels
pub(super) type Rt = (i32, i32, i32, i32);

/// No column gets narrower than this many percent.
const LEAST: f64 = 5.0;
const MAX_COLS: usize = 8;
const MAX_ROWS: usize = 4;
const GAP_STEP: i32 = 4;
const MAX_GAP: i32 = 64;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Hit {
    /// the line right of column i: it can be dragged
    Line(usize),
    /// "+" in column i: divides it
    Split(usize),
    /// "×" in column i: its neighbour takes its place
    Remove(usize),
    FewerRows,
    MoreRows,
    LessGap,
    MoreGap,
    Cancel,
    Save,
}

#[derive(Clone, PartialEq, Debug)]
pub(super) struct Edit {
    pub(super) class: Class,
    /// percent, together 100
    pub(super) cols: Vec<f64>,
    pub(super) rows: usize,
    pub(super) gap: i32,
}

impl Edit {
    /// What the monitor has now; two halves when it has no zones yet.
    pub(super) fn new(z: &Zones, class: Class) -> Self {
        let g = z.grid(class);
        let cols = if g.is_off() { vec![1.0, 1.0] } else { g.cols.clone() };
        let sum: f64 = cols.iter().sum();
        Self { class, cols: cols.iter().map(|c| c * 100.0 / sum).collect(), rows: g.rows.max(1), gap: z.gap }
    }

    /// As it is written to the file: to a tenth of a percent, so that equal columns stay equal.
    pub(super) fn grid(&self) -> Grid {
        Grid { cols: self.cols.iter().map(|c| (c * 10.0).round() / 10.0).collect(), rows: self.rows }
    }

    pub(super) fn plan(&self, monitor: Rt, work: Rt, dpi: i32) -> Option<Plan> {
        let exact = Grid { cols: self.cols.clone(), rows: self.rows };
        Plan::new(&Zones::default().with(self.class, exact, self.gap), monitor, work, dpi)
    }

    /// Moves the line right of column `i` to `percent` of the width, on a whole percent and not over its neighbours.
    pub(super) fn move_line(&mut self, i: usize, percent: f64) {
        if i + 1 >= self.cols.len() {
            return;
        }
        let from: f64 = self.cols[..i].iter().sum();
        let to = from + self.cols[i] + self.cols[i + 1];
        if to - from < 2.0 * LEAST {
            return;
        }
        let at = percent.round().clamp(from + LEAST, to - LEAST);
        (self.cols[i], self.cols[i + 1]) = (at - from, to - at);
    }

    pub(super) fn act(&mut self, h: Hit) {
        match h {
            Hit::Split(i) if self.cols.len() < MAX_COLS && self.cols.get(i).is_some_and(|c| *c >= 2.0 * LEAST) => {
                self.cols[i] /= 2.0;
                self.cols.insert(i, self.cols[i]);
            }
            Hit::Remove(i) if self.cols.len() > 1 && i < self.cols.len() => {
                let c = self.cols.remove(i);
                let heir = i.min(self.cols.len() - 1);
                self.cols[heir] += c;
            }
            Hit::FewerRows => self.rows = self.rows.saturating_sub(1).max(1),
            Hit::MoreRows => self.rows = (self.rows + 1).min(MAX_ROWS),
            Hit::LessGap => self.gap = ((self.gap - 1).div_euclid(GAP_STEP) * GAP_STEP).max(0),
            Hit::MoreGap => self.gap = ((self.gap / GAP_STEP + 1) * GAP_STEP).min(MAX_GAP.max(self.gap)),
            _ => {}
        }
    }
}

/// The percent of the width (without the gaps) a line lies at when the pointer drags it to `x`.
pub(super) fn percent_at(xs: &[(i32, i32)], i: usize, x: i32) -> f64 {
    let room: i32 = xs.iter().map(|c| c.1 - c.0).sum();
    let gap = if xs.len() > 1 { xs[1].0 - xs[0].1 } else { 0 };
    // where the line would be with the gaps left of it taken out
    f64::from(x - xs[0].0 - gap * i as i32 - gap / 2) * 100.0 / f64::from(room.max(1))
}

/// Everything that can be clicked, in the order it is asked. `zones`: the plan's columns and the top row.
pub(super) fn handles(xs: &[(i32, i32)], top_row: (i32, i32), work: Rt, dpi: i32) -> Vec<(Hit, Rt)> {
    let s = |v: i32| v * dpi / 96;
    let mut v = Vec::new();
    let (mid, y) = ((work.0 + work.2) / 2, work.3 - s(96));
    let mut x = mid - s(320);
    for (h, w, space) in [
        (Hit::FewerRows, 40, 110), (Hit::MoreRows, 40, 24), (Hit::LessGap, 40, 110), (Hit::MoreGap, 40, 24), (Hit::Cancel, 100, 12), (Hit::Save, 100, 0),
    ] {
        v.push((h, (x, y, x + s(w), y + s(40))));
        x += s(w + space);
    }
    let cy = (top_row.0 + top_row.1) / 2 + s(44);
    for (i, c) in xs.iter().enumerate() {
        let cx = (c.0 + c.1) / 2;
        v.push((Hit::Split(i), (cx - s(40), cy, cx - s(4), cy + s(36))));
        v.push((Hit::Remove(i), (cx + s(4), cy, cx + s(40), cy + s(36))));
    }
    for (i, c) in xs.windows(2).enumerate() {
        let line = (c[0].1 + c[1].0) / 2;
        v.push((Hit::Line(i), (line - s(14), work.1, line + s(14), work.3)));
    }
    v
}

pub(super) fn hit(handles: &[(Hit, Rt)], x: i32, y: i32) -> Option<Hit> {
    handles.iter().find(|(_, r)| x >= r.0 && x < r.2 && y >= r.1 && y < r.3).map(|h| h.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ASUS: Rt = (0, 0, 5120, 1440);

    fn edit(cols: &[f64]) -> Edit {
        Edit { class: Class::SuperUltrawide, cols: cols.to_vec(), rows: 1, gap: 16 }
    }

    #[test]
    fn a_monitor_without_zones_starts_with_halves() {
        let e = Edit::new(&Zones::default(), Class::Other);
        assert_eq!((e.cols, e.rows, e.gap), (vec![50.0, 50.0], 1, 16));
        let e = Edit::new(&Zones::parse("super-ultrawide = 1 2 1 x 2\ngap = 8"), Class::SuperUltrawide);
        assert_eq!((e.cols, e.rows, e.gap), (vec![25.0, 50.0, 25.0], 2, 8));
    }

    #[test]
    fn a_line_moves_only_between_its_neighbours() {
        let mut e = edit(&[25.0, 50.0, 25.0]);
        e.move_line(0, 30.4);
        assert_eq!(e.cols, [30.0, 45.0, 25.0]);
        e.move_line(0, 99.0);
        assert_eq!(e.cols, [70.0, 5.0, 25.0]);
        e.move_line(1, -50.0);
        assert_eq!(e.cols, [70.0, 5.0, 25.0]);
        e.move_line(2, 50.0); // there is no line right of the last one
        assert_eq!(e.cols, [70.0, 5.0, 25.0]);
    }

    #[test]
    fn columns_are_divided_and_removed_and_always_fill_the_screen() {
        let mut e = edit(&[25.0, 50.0, 25.0]);
        e.act(Hit::Split(1));
        assert_eq!(e.cols, [25.0; 4]);
        e.act(Hit::Remove(3));
        assert_eq!(e.cols, [25.0, 25.0, 50.0]);
        e.act(Hit::Remove(0));
        e.act(Hit::Remove(0));
        assert_eq!(e.cols, [100.0]);
        e.act(Hit::Remove(0));
        assert_eq!(e.cols, [100.0]);
        for _ in 0..20 { e.act(Hit::Split(0)); }
        assert!(e.cols.len() <= MAX_COLS && e.cols.iter().all(|c| *c >= LEAST));
        assert!((e.cols.iter().sum::<f64>() - 100.0).abs() < 1e-9);
    }

    #[test]
    fn rows_and_gap_stay_in_their_range() {
        let mut e = edit(&[100.0]);
        for _ in 0..30 { e.act(Hit::MoreRows); e.act(Hit::MoreGap); }
        assert_eq!((e.rows, e.gap), (MAX_ROWS, MAX_GAP));
        for _ in 0..30 { e.act(Hit::FewerRows); e.act(Hit::LessGap); }
        assert_eq!((e.rows, e.gap), (1, 0));
        e.gap = 10; // typed by hand: on to the next step
        e.act(Hit::LessGap);
        assert_eq!(e.gap, 8);
        e.gap = 150;
        e.act(Hit::MoreGap);
        assert_eq!(e.gap, 150);
    }

    #[test]
    fn what_is_saved_reads_back_the_same() {
        let mut e = edit(&[100.0 / 3.0; 3]);
        assert_eq!(e.grid().text(), "33.3 33.3 33.3");
        e.cols = vec![27.5, 45.0, 27.5];
        e.rows = 2;
        assert_eq!(e.grid().text(), "27.5 45 27.5 x 2");
        assert!(Grid::parse(&e.grid().text()).unwrap().same(&e.grid()));
    }

    #[test]
    fn dragging_a_line_to_where_it_is_leaves_it_there() {
        let e = edit(&[25.0, 50.0, 25.0]);
        let p = e.plan(ASUS, ASUS, 96).unwrap();
        for (i, want) in [(0, 25.0), (1, 75.0)] {
            let line = (p.xs()[i].1 + p.xs()[i + 1].0) / 2;
            assert!((percent_at(p.xs(), i, line) - want).abs() < 0.1, "{i}");
        }
    }

    #[test]
    fn buttons_come_before_the_lines_and_do_not_cover_each_other() {
        let p = edit(&[25.0, 25.0, 25.0, 25.0]).plan(ASUS, ASUS, 96).unwrap();
        let h = handles(p.xs(), p.ys()[0], ASUS, 96);
        let buttons: Vec<_> = h.iter().filter(|h| !matches!(h.0, Hit::Line(_))).collect();
        for (i, a) in buttons.iter().enumerate() {
            assert_eq!(hit(&h, (a.1.0 + a.1.2) / 2, (a.1.1 + a.1.3) / 2), Some(a.0));
            for b in &buttons[i + 1..] {
                assert!(a.1.2 <= b.1.0 || b.1.2 <= a.1.0 || a.1.3 <= b.1.1 || b.1.3 <= a.1.1, "{a:?} {b:?}");
            }
        }
        assert_eq!(hit(&h, 1284, 100), Some(Hit::Line(0)));
        assert_eq!(hit(&h, 600, 100), None);
    }
}
