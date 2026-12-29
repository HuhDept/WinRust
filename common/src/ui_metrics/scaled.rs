//! Per-window theme state (`WindowThemeState`), pre-scaled physical metrics (`ScaledMetrics`),
//! and lock-free per-window metrics caching (`WindowMetricsCache`).
//!
//! Per-window state (`active`, `maximized`, `dpi`) belongs strictly to each HWND's own struct
//! (fed by `WM_NCACTIVATE`, `IsZoomed`, and `WM_DPICHANGED`), never to global `SystemThemeContext`.

use super::{
    geometry::{CornerRadiusClass, GeometrySpec},
    snap::DpiSnap,
};

/// Per-window dynamic chrome state (never stored in global `SystemThemeContext`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub struct WindowThemeState {
    pub active: bool,
    pub maximized: bool,
    pub dpi: u32,
}

impl Default for WindowThemeState {
    fn default() -> Self {
        Self { active: true, maximized: false, dpi: 96 }
    }
}

impl WindowThemeState {
    /// Constructs a per-window state with DPI clamped to at least 96.
    pub const fn new(active: bool, maximized: bool, dpi: u32) -> Self {
        Self { active, maximized, dpi: if dpi < 96 { 96 } else { dpi } }
    }
}

/// Physical-pixel metrics precomputed from `(GeometrySpec, WindowThemeState)`.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ScaledMetrics {
    pub dpi: u32,
    pub scale: f32,
    pub border_visible_px: i32,
    pub resize_hit_border_px: i32,
    pub titlebar_compact_px: i32,
    pub titlebar_expanded_px: i32,
    pub caption_btn_std_px: (i32, i32),
    pub caption_btn_close_px: (i32, i32),
    pub window_radius_top_px: i32,
    pub window_radius_bottom_px: i32,
    pub flyout_radius_px: i32,
    pub control_radius_px: i32,
    pub tooltip_radius_px: i32,
    pub stroke_1dip_px: f32,
}

impl ScaledMetrics {
    /// Computes physical-pixel metrics for one window's DPI and maximized state.
    pub fn compute(spec: &GeometrySpec, state: WindowThemeState) -> Self {
        let dpi = state.dpi.max(96);
        let scale = DpiSnap::scale_from_dpi(dpi);
        let px = |dip: u16| DpiSnap::dip_to_px(dip as f32, dpi);
        let border_visible_px = if spec.border_visible_dip == 0 {
            0
        } else {
            px(spec.border_visible_dip).max(1)
        };
        Self {
            dpi,
            scale,
            border_visible_px,
            resize_hit_border_px: px(spec.resize_hit_border_dip),
            titlebar_compact_px: px(spec.titlebar_compact_dip),
            titlebar_expanded_px: px(spec.titlebar_expanded_dip),
            caption_btn_std_px: (px(spec.caption_btn_std_dip.0), px(spec.caption_btn_std_dip.1)),
            caption_btn_close_px: (px(spec.caption_btn_close_dip.0), px(spec.caption_btn_close_dip.1)),
            window_radius_top_px: px(spec.radius_dip(CornerRadiusClass::WindowTop, state.maximized)),
            window_radius_bottom_px: px(spec.radius_dip(CornerRadiusClass::WindowBottom, state.maximized)),
            flyout_radius_px: px(spec.radius_dip(CornerRadiusClass::Flyout, state.maximized)),
            control_radius_px: px(spec.radius_dip(CornerRadiusClass::Control, state.maximized)),
            tooltip_radius_px: px(spec.radius_dip(CornerRadiusClass::Tooltip, state.maximized)),
            stroke_1dip_px: DpiSnap::snap_stroke_px(1.0, dpi),
        }
    }
}

/// Lightweight per-window cache (no global locks) that recomputes `ScaledMetrics`
/// only when `(dpi, maximized, theme_gen)` changes.
#[derive(Clone, Debug, Default)]
pub struct WindowMetricsCache {
    key: Option<(u32, bool, u64)>,
    metrics: Option<ScaledMetrics>,
    recompute_count: u64,
}

impl WindowMetricsCache {
    pub const fn new() -> Self {
        Self { key: None, metrics: None, recompute_count: 0 }
    }

    /// Returns cached `ScaledMetrics`, recomputing only if `(dpi, maximized, theme_gen)` changed.
    ///
    /// Notice that `state.active` does not invalidate geometry metrics, preventing redundant
    /// layout recalculations on focus switches.
    pub fn get_or_compute(
        &mut self,
        spec: &GeometrySpec,
        state: WindowThemeState,
        theme_gen: u64,
    ) -> &ScaledMetrics {
        let dpi = state.dpi.max(96);
        let next_key = (dpi, state.maximized, theme_gen);
        if self.key != Some(next_key) || self.metrics.is_none() {
            let computed = ScaledMetrics::compute(spec, WindowThemeState { dpi, ..state });
            self.key = Some(next_key);
            self.metrics = Some(computed);
            self.recompute_count += 1;
        }
        self.metrics.as_ref().expect("metrics populated above")
    }

    /// Forces recomputation on the next call.
    pub fn invalidate(&mut self) {
        self.key = None;
        self.metrics = None;
    }

    /// Number of times `ScaledMetrics::compute` has been executed for this cache instance.
    pub const fn recompute_count(&self) -> u64 {
        self.recompute_count
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::style::spec::{BarSurfaceKind, ChromeKind, CornerMode};

    #[test]
    fn cache_recomputes_only_on_dpi_maximized_or_theme_gen_change() {
        let fluent = GeometrySpec::derive_from(CornerMode::Round, ChromeKind::Modern, BarSurfaceKind::Frosted);
        let mut cache = WindowMetricsCache::new();

        let s1 = WindowThemeState::new(true, false, 96);
        let m1 = *cache.get_or_compute(&fluent, s1, 1);
        assert_eq!(cache.recompute_count(), 1);
        assert_eq!(m1.window_radius_top_px, 8);
        assert_eq!(m1.stroke_1dip_px, 1.0);

        // Changing `active` alone must NOT recompute geometry metrics.
        let s_inactive = WindowThemeState::new(false, false, 96);
        let m2 = *cache.get_or_compute(&fluent, s_inactive, 1);
        assert_eq!(cache.recompute_count(), 1);
        assert_eq!(m2, m1);

        // Maximizing recomputes and zeroes window corner radii.
        let s_max = WindowThemeState::new(false, true, 96);
        let m3 = *cache.get_or_compute(&fluent, s_max, 1);
        assert_eq!(cache.recompute_count(), 2);
        assert_eq!(m3.window_radius_top_px, 0);
        assert_eq!(m3.window_radius_bottom_px, 0);

        // Changing DPI recomputes with scaled dimensions.
        let s_150 = WindowThemeState::new(true, false, 144);
        let m4 = *cache.get_or_compute(&fluent, s_150, 1);
        assert_eq!(cache.recompute_count(), 3);
        assert_eq!(m4.dpi, 144);
        assert_eq!(m4.window_radius_top_px, 12);
        assert_eq!(m4.stroke_1dip_px, 2.0);
        assert_eq!(m4.resize_hit_border_px, 12);

        // Bumping theme generation recomputes even with identical window state.
        let _ = cache.get_or_compute(&fluent, s_150, 2);
        assert_eq!(cache.recompute_count(), 4);
    }

    #[test]
    fn two_window_caches_stay_independent() {
        let fluent = GeometrySpec::derive_from(CornerMode::Round, ChromeKind::Modern, BarSurfaceKind::Frosted);
        let mut win_a = WindowMetricsCache::new();
        let mut win_b = WindowMetricsCache::new();

        let ma = *win_a.get_or_compute(&fluent, WindowThemeState::new(true, false, 96), 1);
        let mb = *win_b.get_or_compute(&fluent, WindowThemeState::new(false, true, 192), 1);
        assert_eq!(ma.dpi, 96);
        assert_eq!(ma.window_radius_top_px, 8);
        assert_eq!(mb.dpi, 192);
        assert_eq!(mb.window_radius_top_px, 0);
        assert_eq!(mb.titlebar_compact_px, 64);
    }
}
