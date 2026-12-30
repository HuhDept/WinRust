//! Pure layout math for XP-style wide taskbar buttons (`TaskbarAppsStyle::WideTextButtons`)
//! and 200 ms title-change debouncing to prevent repaint storms when apps animate window titles.

use std::collections::HashMap;
use std::collections::hash_map::DefaultHasher;
use std::hash::{Hash, Hasher};

/// Maximum logical width (DIP) for a horizontal wide taskbar button.
pub const MAX_WIDE_BTN_DIP: i32 = 160;
/// Minimum normal logical width (DIP) before compacting further to protect the systray.
pub const MIN_WIDE_BTN_DIP: i32 = 40;
/// Below this logical width (DIP), labels are hidden and the 16x16 icon is centered.
pub const LABEL_HIDE_THRESHOLD_DIP: i32 = 52;
/// Fixed logical height (DIP) for wide buttons in a vertical rail (`28..=30 DIP`).
pub const VERTICAL_WIDE_H_DIP: i32 = 28;
/// Minimum interval (ms) between accepted title-change repaints for the same window.
#[allow(dead_code)]
pub const TITLE_DEBOUNCE_MS: u64 = 200;

/// Computed dimensions and label visibility for wide taskbar buttons.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct WideFitResult {
    pub btn_w_dip: i32,
    pub show_label: bool,
    pub vertical_h_dip: i32,
}

/// Computes dynamic button width (`160 DIP -> 40 DIP` horizontally, never invading the systray)
/// and label visibility (`show_label = false` below `52 DIP`).
///
/// In `vertical` rail mode, uses the available rail width with a fixed `28 DIP` row height.
pub fn fit_wide_buttons(
    available_w_dip: i32,
    count: usize,
    gap_dip: i32,
    vertical: bool,
) -> WideFitResult {
    let avail = available_w_dip.max(0);
    if vertical {
        let w = avail.max(MIN_WIDE_BTN_DIP);
        return WideFitResult {
            btn_w_dip: w,
            show_label: w >= LABEL_HIDE_THRESHOLD_DIP,
            vertical_h_dip: VERTICAL_WIDE_H_DIP,
        };
    }
    if count == 0 {
        return WideFitResult {
            btn_w_dip: MAX_WIDE_BTN_DIP,
            show_label: true,
            vertical_h_dip: VERTICAL_WIDE_H_DIP,
        };
    }
    let gap = gap_dip.max(0);
    let n = count.min(i32::MAX as usize) as i32;
    let total_gaps = (n - 1).max(0).saturating_mul(gap);
    let avail_for_btns = (avail - total_gaps).max(0);
    let raw = avail_for_btns / n;
    let btn_w_dip = raw.clamp(0, MAX_WIDE_BTN_DIP);
    WideFitResult {
        btn_w_dip,
        show_label: btn_w_dip >= LABEL_HIDE_THRESHOLD_DIP,
        vertical_h_dip: VERTICAL_WIDE_H_DIP,
    }
}

#[allow(dead_code)]
fn title_hash(title: &str) -> u64 {
    let mut h = DefaultHasher::new();
    title.hash(&mut h);
    h.finish()
}

/// Per-HWND title debounce cache (200 ms window) to prevent continuous taskbar repaints
/// when an application mutates its window title every frame (e.g. timers, media tickers).
#[allow(dead_code)]
#[derive(Default)]
pub struct TitleDebounceCache {
    entries: HashMap<isize, (u64, u64)>,
}

#[allow(dead_code)]
impl TitleDebounceCache {
    pub fn new() -> Self {
        Self::default()
    }

    /// Returns `true` if `title` for `hwnd` should trigger a repaint at `now_ms`.
    /// Identical titles never repaint; changes within `TITLE_DEBOUNCE_MS` (200 ms) are suppressed.
    pub fn should_repaint(&mut self, hwnd: isize, title: &str, now_ms: u64) -> bool {
        let hash = title_hash(title);
        match self.entries.get_mut(&hwnd) {
            None => {
                self.entries.insert(hwnd, (hash, now_ms));
                true
            }
            Some((prev_hash, last_ms)) => {
                if *prev_hash == hash {
                    return false;
                }
                if now_ms.saturating_sub(*last_ms) < TITLE_DEBOUNCE_MS {
                    return false;
                }
                *prev_hash = hash;
                *last_ms = now_ms;
                true
            }
        }
    }

    /// Drops entries for closed windows so the cache stays bounded.
    pub fn retain(&mut self, active_hwnds: &[isize]) {
        self.entries.retain(|h, _| active_hwnds.contains(h));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wide_buttons_shrink_from_160_to_40_hide_labels_under_52_and_never_invade_systray() {
        let avail = 1000;
        let gap = 2;

        // 1 app -> capped at 160 DIP with label shown
        let r1 = fit_wide_buttons(avail, 1, gap, false);
        assert_eq!(r1.btn_w_dip, 160);
        assert!(r1.show_label);

        // 5 apps -> 5 * 160 + 8 = 808 <= 1000 -> stays 160 DIP with label
        let r5 = fit_wide_buttons(avail, 5, gap, false);
        assert_eq!(r5.btn_w_dip, 160);
        assert!(r5.show_label);

        // 15 apps -> (1000 - 28) / 15 = 64 DIP -> shrinks smoothly, label still visible (>= 52)
        let r15 = fit_wide_buttons(avail, 15, gap, false);
        assert_eq!(r15.btn_w_dip, 64);
        assert!(r15.show_label);
        assert!(15 * r15.btn_w_dip + 14 * gap <= avail);

        // 20 apps -> (1000 - 38) / 20 = 48 DIP -> in [40, 52), label hidden
        let r20 = fit_wide_buttons(avail, 20, gap, false);
        assert!((MIN_WIDE_BTN_DIP..LABEL_HIDE_THRESHOLD_DIP).contains(&r20.btn_w_dip));
        assert!(!r20.show_label);
        assert!(20 * r20.btn_w_dip + 19 * gap <= avail);

        // 40 apps -> still never invades systray
        let r40 = fit_wide_buttons(avail, 40, gap, false);
        assert!(!r40.show_label);
        assert!(40 * r40.btn_w_dip + 39 * gap <= avail);
    }

    #[test]
    fn vertical_rail_uses_fixed_28_to_30_dip_height() {
        let wide_rail = fit_wide_buttons(180, 10, 2, true);
        assert_eq!(wide_rail.btn_w_dip, 180);
        assert!(wide_rail.show_label);
        assert!((28..=30).contains(&wide_rail.vertical_h_dip));

        let narrow_rail = fit_wide_buttons(44, 10, 2, true);
        assert_eq!(narrow_rail.btn_w_dip, 44);
        assert!(!narrow_rail.show_label);
        assert!((28..=30).contains(&narrow_rail.vertical_h_dip));
    }

    #[test]
    fn title_debounce_cache_suppresses_changes_within_200ms_and_allows_after() {
        let mut cache = TitleDebounceCache::new();
        assert!(cache.should_repaint(100, "App - 00:01", 1_000));
        // Identical title never repaints even after 200 ms.
        assert!(!cache.should_repaint(100, "App - 00:01", 1_500));
        // Rapid mutation within 200 ms is debounced.
        assert!(!cache.should_repaint(100, "App - 00:02", 1_050));
        assert!(!cache.should_repaint(100, "App - 00:03", 1_199));
        // Different window is tracked independently.
        assert!(cache.should_repaint(200, "Other", 1_050));
        // At >= 200 ms boundary, repaint is accepted.
        assert!(cache.should_repaint(100, "App - 00:04", 1_200));
        // Retained pruning drops closed windows.
        cache.retain(&[200]);
        assert!(cache.should_repaint(100, "App - 00:04", 1_210));
    }
}
