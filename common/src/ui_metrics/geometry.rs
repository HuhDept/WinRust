//! Pure DIP geometry specification derived from resolved theme capabilities.
//!
//! Expresses all dimensions in device-independent pixels (DIPs at 96 DPI). Never queries
//! per-window DPI or active/maximized state directly, and never matches on `Style::*`.

use crate::style::spec::{BarSurfaceKind, ChromeKind, CornerMode};

/// Semantic corner-radius category for windows, flyouts, and controls.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum CornerRadiusClass {
    WindowTop,
    WindowBottom,
    WindowMaximized,
    Flyout,
    Control,
    Tooltip,
    CaptionCluster,
}

/// Horizontal alignment of window titlebar text.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash)]
pub enum TitleAlignment {
    Left,
    Center,
}

/// Complete chrome and shell geometry specification in DIPs (at 96 DPI).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct GeometrySpec {
    pub base_grid_dip: u16,
    pub window_radius_top_dip: u16,
    pub window_radius_bottom_dip: u16,
    pub flyout_radius_dip: u16,
    pub control_radius_dip: u16,
    pub tooltip_radius_dip: u16,
    pub caption_cluster_radius_dip: u16,
    /// Visual frame thickness (typically 1–3 DIP), kept separate from resize hit-testing.
    pub border_visible_dip: u16,
    /// Invisible/outer resize hit-test band (typically 7–8 DIP) so thin borders stay easy to grab.
    pub resize_hit_border_dip: u16,
    pub titlebar_compact_dip: u16,
    pub titlebar_expanded_dip: u16,
    pub title_alignment: TitleAlignment,
    pub caption_btn_std_dip: (u16, u16),
    pub caption_btn_close_dip: (u16, u16),
    pub taskbar_normal_dip: u16,
    pub taskbar_compact_dip: u16,
    pub start_orb_dip: (u16, u16),
    pub app_icon_dip: u16,
    pub indicator_height_dip: u16,
    pub show_desktop_width_dip: u16,
    pub push_btn_min_dip: (u16, u16),
    pub checkbox_dip: u16,
    pub slider_track_dip: u16,
    pub elevation_border_dip: u16,
}

impl GeometrySpec {
    /// Derives a pure DIP `GeometrySpec` from capability tokens without matching on `Style::*`.
    pub const fn derive_from(
        corners: CornerMode,
        window_chrome: ChromeKind,
        bar_surface: BarSurfaceKind,
    ) -> Self {
        let mut spec = match (window_chrome, bar_surface) {
            (ChromeKind::Win98Bevel | ChromeKind::WinXpLuna, _)
            | (_, BarSurfaceKind::Win98Bevel | BarSurfaceKind::WinXpLuna) => Self::win98_bevel(),
            (ChromeKind::Win7Gloss, _)
            | (_, BarSurfaceKind::Win7Aero | BarSurfaceKind::Win7Dark) => Self::win7_aero(),
            (ChromeKind::Glass, _) | (_, BarSurfaceKind::LiquidGlass) => Self::liquid_glass(),
            (ChromeKind::Modern, _) => Self::modern_fluent(),
        };

        match corners {
            CornerMode::Square => {
                spec.window_radius_top_dip = 0;
                spec.window_radius_bottom_dip = 0;
                spec.flyout_radius_dip = 0;
                spec.control_radius_dip = 0;
                spec.tooltip_radius_dip = 0;
                spec.caption_cluster_radius_dip = 0;
            }
            CornerMode::Round => {
                // Honor an explicit Round override even on a bevel chrome preset.
                if spec.window_radius_top_dip == 0 {
                    spec.window_radius_top_dip = 4;
                    spec.window_radius_bottom_dip = 4;
                    spec.flyout_radius_dip = 4;
                    spec.control_radius_dip = 2;
                    spec.tooltip_radius_dip = 2;
                }
            }
        }
        spec
    }

    /// Returns the effective DIP corner radius for `class`, always collapsing window corners
    /// to `0` when `maximized == true` (or for `CornerRadiusClass::WindowMaximized`).
    pub const fn radius_dip(&self, class: CornerRadiusClass, maximized: bool) -> u16 {
        match class {
            CornerRadiusClass::WindowMaximized => 0,
            CornerRadiusClass::WindowTop => {
                if maximized { 0 } else { self.window_radius_top_dip }
            }
            CornerRadiusClass::WindowBottom => {
                if maximized { 0 } else { self.window_radius_bottom_dip }
            }
            CornerRadiusClass::Flyout => self.flyout_radius_dip,
            CornerRadiusClass::Control => self.control_radius_dip,
            CornerRadiusClass::Tooltip => self.tooltip_radius_dip,
            CornerRadiusClass::CaptionCluster => self.caption_cluster_radius_dip,
        }
    }

    const fn modern_fluent() -> Self {
        Self {
            base_grid_dip: 4,
            window_radius_top_dip: 8,
            window_radius_bottom_dip: 8,
            flyout_radius_dip: 8,
            control_radius_dip: 4,
            tooltip_radius_dip: 4,
            caption_cluster_radius_dip: 0,
            border_visible_dip: 1,
            resize_hit_border_dip: 8,
            titlebar_compact_dip: 32,
            titlebar_expanded_dip: 48,
            title_alignment: TitleAlignment::Left,
            caption_btn_std_dip: (46, 32),
            caption_btn_close_dip: (46, 32),
            taskbar_normal_dip: 48,
            taskbar_compact_dip: 36,
            start_orb_dip: (40, 40),
            app_icon_dip: 24,
            indicator_height_dip: 3,
            show_desktop_width_dip: 12,
            push_btn_min_dip: (96, 32),
            checkbox_dip: 20,
            slider_track_dip: 4,
            elevation_border_dip: 1,
        }
    }

    const fn win7_aero() -> Self {
        Self {
            base_grid_dip: 4,
            window_radius_top_dip: 6,
            window_radius_bottom_dip: 6,
            flyout_radius_dip: 6,
            control_radius_dip: 3,
            tooltip_radius_dip: 3,
            caption_cluster_radius_dip: 4,
            border_visible_dip: 1,
            resize_hit_border_dip: 8,
            titlebar_compact_dip: 30,
            titlebar_expanded_dip: 36,
            title_alignment: TitleAlignment::Left,
            caption_btn_std_dip: (27, 20),
            caption_btn_close_dip: (45, 20),
            taskbar_normal_dip: 40,
            taskbar_compact_dip: 30,
            start_orb_dip: (54, 40),
            app_icon_dip: 32,
            indicator_height_dip: 2,
            show_desktop_width_dip: 15,
            push_btn_min_dip: (75, 23),
            checkbox_dip: 13,
            slider_track_dip: 4,
            elevation_border_dip: 1,
        }
    }

    const fn win98_bevel() -> Self {
        Self {
            base_grid_dip: 1,
            window_radius_top_dip: 0,
            window_radius_bottom_dip: 0,
            flyout_radius_dip: 0,
            control_radius_dip: 0,
            tooltip_radius_dip: 0,
            caption_cluster_radius_dip: 0,
            border_visible_dip: 2,
            resize_hit_border_dip: 8,
            titlebar_compact_dip: 20,
            titlebar_expanded_dip: 22,
            title_alignment: TitleAlignment::Left,
            caption_btn_std_dip: (16, 14),
            caption_btn_close_dip: (16, 14),
            taskbar_normal_dip: 28,
            taskbar_compact_dip: 26,
            start_orb_dip: (54, 22),
            app_icon_dip: 16,
            indicator_height_dip: 0,
            show_desktop_width_dip: 0,
            push_btn_min_dip: (75, 23),
            checkbox_dip: 13,
            slider_track_dip: 4,
            elevation_border_dip: 2,
        }
    }

    const fn liquid_glass() -> Self {
        Self {
            base_grid_dip: 4,
            window_radius_top_dip: 12,
            window_radius_bottom_dip: 12,
            flyout_radius_dip: 10,
            control_radius_dip: 6,
            tooltip_radius_dip: 6,
            caption_cluster_radius_dip: 6,
            border_visible_dip: 1,
            resize_hit_border_dip: 8,
            titlebar_compact_dip: 32,
            titlebar_expanded_dip: 44,
            title_alignment: TitleAlignment::Center,
            caption_btn_std_dip: (28, 28),
            caption_btn_close_dip: (28, 28),
            taskbar_normal_dip: 52,
            taskbar_compact_dip: 40,
            start_orb_dip: (36, 36),
            app_icon_dip: 28,
            indicator_height_dip: 3,
            show_desktop_width_dip: 0,
            push_btn_min_dip: (80, 28),
            checkbox_dip: 16,
            slider_track_dip: 4,
            elevation_border_dip: 1,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn maximized_always_zeros_window_radii_even_on_rounded_presets() {
        for (chrome, surface, expected_top) in [
            (ChromeKind::Modern, BarSurfaceKind::Frosted, 8u16),
            (ChromeKind::Win7Gloss, BarSurfaceKind::Win7Aero, 6),
            (ChromeKind::Glass, BarSurfaceKind::LiquidGlass, 12),
        ] {
            let g = GeometrySpec::derive_from(CornerMode::Round, chrome, surface);
            assert_eq!(g.radius_dip(CornerRadiusClass::WindowTop, false), expected_top);
            assert_eq!(g.radius_dip(CornerRadiusClass::WindowTop, true), 0);
            assert_eq!(g.radius_dip(CornerRadiusClass::WindowBottom, true), 0);
            assert_eq!(g.radius_dip(CornerRadiusClass::WindowMaximized, false), 0);
            assert_eq!(g.radius_dip(CornerRadiusClass::WindowMaximized, true), 0);
            // Controls/flyouts retain their corner radius when the host window is maximized.
            assert!(g.radius_dip(CornerRadiusClass::Control, true) > 0);
        }
    }

    #[test]
    fn visible_border_and_resize_hit_border_are_separated() {
        for chrome in [ChromeKind::Modern, ChromeKind::Win98Bevel, ChromeKind::Win7Gloss, ChromeKind::Glass] {
            for surface in [
                BarSurfaceKind::Frosted,
                BarSurfaceKind::Solid,
                BarSurfaceKind::Win98Bevel,
                BarSurfaceKind::Win7Aero,
                BarSurfaceKind::Win7Dark,
                BarSurfaceKind::LiquidGlass,
                BarSurfaceKind::CaelestiaBar,
            ] {
                let g = GeometrySpec::derive_from(CornerMode::Round, chrome, surface);
                assert_ne!(g.border_visible_dip, g.resize_hit_border_dip);
                assert!(g.border_visible_dip <= 3);
                assert!(g.resize_hit_border_dip >= 7);
            }
        }
    }

    #[test]
    fn square_corner_mode_zeros_all_radii() {
        let g = GeometrySpec::derive_from(CornerMode::Square, ChromeKind::Modern, BarSurfaceKind::Frosted);
        for class in [
            CornerRadiusClass::WindowTop,
            CornerRadiusClass::WindowBottom,
            CornerRadiusClass::WindowMaximized,
            CornerRadiusClass::Flyout,
            CornerRadiusClass::Control,
            CornerRadiusClass::Tooltip,
            CornerRadiusClass::CaptionCluster,
        ] {
            assert_eq!(g.radius_dip(class, false), 0, "{class:?}");
        }
    }
}
