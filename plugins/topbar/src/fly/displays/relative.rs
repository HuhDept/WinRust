//! Pure relative multi-monitor brightness scaling (analogous to Windows audio mixer master + per-source ratios).
//!
//! Each display keeps a ratio `level_i / max(levels)` in `0.0..=1.0`. Moving the master slider scales every monitor
//! proportionally around `master` (`1..=100`), preserving their relative brightness even across low-end clamping
//! (`1%`) and hardware refresh echo-backs. Adjusting an individual monitor or observing an external hardware change
//! re-anchors the ratios and master level from the live monitor levels.

#[derive(Clone, Debug, Default)]
pub(super) struct RelativeScale {
    ratios: Vec<(isize, f32)>,
    last_applied: Vec<(isize, i32)>,
    master: i32,
}

impl RelativeScale {
    pub(super) const fn new() -> Self {
        Self { ratios: Vec::new(), last_applied: Vec::new(), master: -1 }
    }

    /// Recomputes `master = max(levels)` and each display's relative ratio from the current display list.
    pub(super) fn anchor(&mut self, displays: &[(isize, i32)]) -> i32 {
        if displays.is_empty() {
            self.ratios.clear();
            self.last_applied.clear();
            self.master = -1;
            return -1;
        }
        let max_level = displays.iter().map(|&(_, l)| l.clamp(0, 100)).max().unwrap_or(0);
        if max_level == 0 {
            self.master = 1;
            self.ratios = displays.iter().map(|&(id, _)| (id, 1.0)).collect();
            self.last_applied = displays.iter().map(|&(id, l)| (id, l.clamp(0, 100))).collect();
            return 1;
        }
        self.master = max_level;
        let denom = max_level as f32;
        self.ratios = displays.iter().map(|&(id, l)| (id, (l.clamp(0, 100) as f32 / denom).clamp(0.0, 1.0))).collect();
        self.last_applied = displays.iter().map(|&(id, l)| (id, l.clamp(0, 100))).collect();
        self.master
    }

    /// Applies a new `master` level (`1..=100`) proportionally across `displays`, returning `(id, target_level)` pairs.
    pub(super) fn apply(&mut self, master: i32, displays: &[(isize, i32)]) -> Vec<(isize, i32)> {
        let master = master.clamp(1, 100);
        if displays.is_empty() {
            self.master = master;
            return Vec::new();
        }
        if !self.same_ids(displays) {
            self.anchor(displays);
        }
        self.master = master;
        let mut out = Vec::with_capacity(displays.len());
        for &(id, _) in displays {
            let ratio = self.ratios.iter().find(|&&(rid, _)| rid == id).map_or(1.0, |&(_, r)| r);
            let target = if ratio <= 0.0 {
                0
            } else {
                ((master as f32 * ratio).round() as i32).clamp(1, 100)
            };
            out.push((id, target));
        }
        self.last_applied = out.clone();
        out
    }

    /// Updates ratios and returns the new `master` after one monitor's own slider changed.
    pub(super) fn on_single_change(&mut self, displays: &[(isize, i32)]) -> i32 {
        self.anchor(displays)
    }

    /// Reconciles a hardware brightness refresh (`read_displays`).
    ///
    /// Preserves the stored ratios and `master` when every monitor matches the last applied level within `±1`
    /// (so low-end clamping like `[2, 1]` never collapses ratios on write-completion refresh). Re-anchors when
    /// monitors change or brightness was modified externally.
    pub(super) fn on_deliver(&mut self, displays: &[(isize, i32)]) -> i32 {
        if displays.is_empty() {
            return self.anchor(displays);
        }
        if self.master > 0 && self.matches_applied(displays) {
            return self.master;
        }
        self.anchor(displays)
    }

    fn same_ids(&self, displays: &[(isize, i32)]) -> bool {
        self.ratios.len() == displays.len() && displays.iter().all(|&(id, _)| self.ratios.iter().any(|&(rid, _)| rid == id))
    }

    fn matches_applied(&self, displays: &[(isize, i32)]) -> bool {
        self.last_applied.len() == displays.len()
            && displays.iter().all(|&(id, lvl)| {
                self.last_applied
                    .iter()
                    .find(|&&(aid, _)| aid == id)
                    .is_some_and(|&(_, expected)| (lvl.clamp(0, 100) - expected).abs() <= 1)
            })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn master_scales_monitors_proportionally_and_survives_low_end_clamping() {
        let mut s = RelativeScale::new();
        assert_eq!(s.on_deliver(&[(1, 80), (2, 40)]), 80);

        // Halving master halves both monitors (2:1 ratio preserved).
        assert_eq!(s.apply(40, &[(1, 80), (2, 40)]), vec![(1, 40), (2, 20)]);

        // Raising master to 100% brings the brightest monitor to 100% and the second to 50%.
        assert_eq!(s.apply(100, &[(1, 40), (2, 20)]), vec![(1, 100), (2, 50)]);

        // Dragging down to 1% clamps both to 1%, but preserves the underlying 1.0 / 0.5 ratios.
        assert_eq!(s.apply(1, &[(1, 100), (2, 50)]), vec![(1, 1), (2, 1)]);

        // Hardware refresh echoing [1, 1] does not collapse the remembered ratios.
        assert_eq!(s.on_deliver(&[(1, 1), (2, 1)]), 1);

        // Dragging back up to 80% restores [80, 40] cleanly.
        assert_eq!(s.apply(80, &[(1, 1), (2, 1)]), vec![(1, 80), (2, 40)]);
    }

    #[test]
    fn individual_monitor_change_reanchors_ratios_and_master() {
        let mut s = RelativeScale::new();
        assert_eq!(s.on_deliver(&[(1, 80), (2, 40)]), 80);

        // User raises monitor 2 from 40 to 60: master stays 80, ratios become 1.0 and 0.75.
        assert_eq!(s.on_single_change(&[(1, 80), (2, 60)]), 80);
        assert_eq!(s.apply(40, &[(1, 80), (2, 60)]), vec![(1, 40), (2, 30)]);

        // User raises monitor 2 above monitor 1: master becomes 100, ratios become 0.5 and 1.0.
        assert_eq!(s.on_single_change(&[(1, 50), (2, 100)]), 100);
        assert_eq!(s.apply(60, &[(1, 50), (2, 100)]), vec![(1, 30), (2, 60)]);
    }

    #[test]
    fn external_hardware_change_reanchors_while_ddc_rounding_echo_keeps_ratios() {
        let mut s = RelativeScale::new();
        assert_eq!(s.on_deliver(&[(1, 100), (2, 20)]), 100);
        assert_eq!(s.apply(10, &[(1, 100), (2, 20)]), vec![(1, 10), (2, 2)]);

        // +/-1 DDC/CI rounding on refresh keeps the saved 1.0 / 0.2 ratios and master 10.
        assert_eq!(s.on_deliver(&[(1, 10), (2, 3)]), 10);
        assert_eq!(s.apply(50, &[(1, 10), (2, 3)]), vec![(1, 50), (2, 10)]);

        // Large external change (e.g. hardware button / rust-settings) re-anchors cleanly.
        assert_eq!(s.on_deliver(&[(1, 50), (2, 50)]), 50);
        assert_eq!(s.apply(80, &[(1, 50), (2, 50)]), vec![(1, 80), (2, 80)]);
    }

    #[test]
    fn single_monitor_and_zero_level_edge_cases() {
        let mut s = RelativeScale::new();
        assert_eq!(s.on_deliver(&[(1, 65)]), 65);
        assert_eq!(s.apply(30, &[(1, 65)]), vec![(1, 30)]);

        // Monitor explicitly at 0 stays at 0 while the other scales.
        let mut s0 = RelativeScale::new();
        assert_eq!(s0.on_deliver(&[(1, 80), (2, 0)]), 80);
        assert_eq!(s0.apply(40, &[(1, 80), (2, 0)]), vec![(1, 40), (2, 0)]);

        // All monitors at 0 lift together when master moves up.
        let mut all0 = RelativeScale::new();
        assert_eq!(all0.on_deliver(&[(1, 0), (2, 0)]), 1);
        assert_eq!(all0.apply(50, &[(1, 0), (2, 0)]), vec![(1, 50), (2, 50)]);

        // Empty list clears master to -1.
        assert_eq!(all0.on_deliver(&[]), -1);
    }
}
