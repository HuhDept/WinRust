//! `ConsciousScrollbar`: expanding/collapsing scrollbar governed by `MotionPolicy`,
//! layered cleanly on top of `crate::scrollbar::Bar` without modifying its API.

use super::{ControlState, ControlVisual};
use crate::{
    materials::PaintBackend,
    motion::{MotionPolicy, MotionRole},
    scrollbar::Bar,
    style::{ChromeKind, color::ExtendedPalette},
    ui_metrics::{DpiSnap, PhysRect, ScaledMetrics},
};

/// Adaptive overlay/classic scrollbar width policy compatible with `common::scrollbar::Bar`.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ConsciousScrollbar {
    pub collapsed_dip: u16,
    pub expanded_dip: u16,
}

impl Default for ConsciousScrollbar {
    fn default() -> Self {
        Self { collapsed_dip: 4, expanded_dip: 12 }
    }
}

impl ConsciousScrollbar {
    /// Creates a scrollbar with explicit collapsed and expanded DIP widths.
    pub const fn new(collapsed_dip: u16, expanded_dip: u16) -> Self {
        let lo = if collapsed_dip == 0 { 1 } else { collapsed_dip };
        let hi = if expanded_dip < lo { lo } else { expanded_dip };
        Self { collapsed_dip: lo, expanded_dip: hi }
    }

    /// Selects default scrollbar geometry for `chrome` (classic Win98 stays always expanded).
    pub const fn for_chrome(chrome: ChromeKind) -> Self {
        match chrome {
            ChromeKind::Win98Bevel | ChromeKind::WinXpLuna => Self::new(16, 16),
            ChromeKind::Win7Gloss => Self::new(12, 16),
            ChromeKind::Modern | ChromeKind::Glass => Self::new(4, 12),
        }
    }

    /// Computes the current physical scrollbar width in pixels, interpolating between
    /// `collapsed_dip` and `expanded_dip` using `MotionPolicy` (`ControlState` role).
    ///
    /// When `reduced_motion == true`, jumps immediately to the target width.
    pub fn width_px(
        &self,
        dpi: u32,
        expanded: bool,
        elapsed_ms: u32,
        motion: &MotionPolicy,
        reduced_motion: bool,
    ) -> i32 {
        let min_px = DpiSnap::dip_to_px(self.collapsed_dip as f32, dpi).max(1);
        let max_px = DpiSnap::dip_to_px(self.expanded_dip as f32, dpi).max(min_px);
        let progress = motion.track(MotionRole::ControlState).progress(elapsed_ms, reduced_motion);
        let t = if expanded { progress } else { 1.0 - progress };
        let w = min_px as f32 + (max_px - min_px) as f32 * t;
        (w.round() as i32).clamp(min_px, max_px)
    }

    /// Positions the vertical scrollbar track inside `viewport` (right edge for LTR, left edge for RTL).
    pub fn track_rect(&self, viewport: PhysRect, width_px: i32, rtl: bool) -> PhysRect {
        let w = width_px.clamp(1, viewport.width().max(1));
        if rtl {
            PhysRect {
                left: viewport.left,
                top: viewport.top,
                right: viewport.left + w,
                bottom: viewport.bottom,
            }
        } else {
            PhysRect {
                left: viewport.right - w,
                top: viewport.top,
                right: viewport.right,
                bottom: viewport.bottom,
            }
        }
    }

    /// Converts `common::scrollbar::Bar::thumb(scroll)` into a physical `PhysRect` inside `track`.
    pub fn thumb_rect(&self, bar: Bar, scroll: i32, track: PhysRect) -> Option<PhysRect> {
        let (top, bottom) = bar.thumb(scroll)?;
        Some(PhysRect { left: track.left, top, right: track.right, bottom })
    }

    /// Resolves thumb/track visual tokens from `ExtendedPalette` and `MotionPolicy`.
    #[allow(clippy::too_many_arguments)]
    pub fn visual(
        &self,
        state: ControlState,
        palette: &ExtendedPalette,
        metrics: &ScaledMetrics,
        motion: &MotionPolicy,
        chrome: ChromeKind,
        backend: PaintBackend,
        reduced_motion: bool,
    ) -> ControlVisual {
        ControlVisual::resolve(
            state, palette, metrics, motion, chrome, backend, reduced_motion, false,
        )
    }
}

/// Scrollbar visual style: fixed classic width or conscious dynamic width.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ScrollbarStyle {
    #[default]
    ClassicFixed17,
    ConsciousDynamic,
}

/// Policy governing scrollbar width per the `DynamicScrollbars` accessibility setting.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ScrollbarPolicy {
    pub style: ScrollbarStyle,
    pub os_dynamic_scrollbars: bool,
    pub user_override_conscious: Option<bool>,
    pub hovered_or_dragging: bool,
}

/// Scrollbar width in DIP.
///
/// - `ClassicFixed17` → fixed `17 DIP` (XP/7).
/// - `os_dynamic_scrollbars == false` ("Always show scrollbars", HKCU DynamicScrollbars == 0)
///   without a conscious override → stays expanded at `12 DIP`, respecting accessibility.
/// - Conscious mode: `4 DIP` at rest → `12 DIP` when hovered or dragging.
pub fn scrollbar_width_dip(p: &ScrollbarPolicy) -> i32 {
    match p.style {
        ScrollbarStyle::ClassicFixed17 => 17,
        ScrollbarStyle::ConsciousDynamic => {
            if !p.os_dynamic_scrollbars && p.user_override_conscious != Some(true) {
                12
            } else if p.hovered_or_dragging {
                12
            } else {
                4
            }
        }
    }
}

/// Reads `HKCU\Control Panel\Accessibility\DynamicScrollbars`. Defaults to `true` when absent.
pub fn query_os_dynamic_scrollbars() -> bool {
    use crate::reg::get_dword;
    match get_dword(r"HKCU\Control Panel\Accessibility", "DynamicScrollbars") {
        Some(0) => false,
        _ => true,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::style::BarSurfaceKind;

    #[test]
    fn conscious_scrollbar_expands_respects_reduced_motion_and_wraps_bar() {
        let sb = ConsciousScrollbar::for_chrome(ChromeKind::Modern);
        let motion = MotionPolicy::derive_from(ChromeKind::Modern, BarSurfaceKind::Frosted);

        let collapsed = sb.width_px(96, false, 1000, &motion, false);
        let expanded = sb.width_px(96, true, 1000, &motion, false);
        assert_eq!(collapsed, 4);
        assert_eq!(expanded, 12);

        // Mid-transition sits strictly between collapsed and expanded.
        let mid = sb.width_px(96, true, 40, &motion, false);
        assert!(mid > collapsed && mid < expanded, "mid={mid}");

        // Reduced motion jumps instantaneously at elapsed_ms = 0.
        assert_eq!(sb.width_px(96, true, 0, &motion, true), 12);
        assert_eq!(sb.width_px(96, false, 0, &motion, true), 4);

        // Classic Win98 never collapses.
        let classic = ConsciousScrollbar::for_chrome(ChromeKind::Win98Bevel);
        assert_eq!(classic.width_px(96, false, 0, &motion, false), 16);
        assert_eq!(classic.width_px(96, true, 0, &motion, false), 16);

        // Interoperates with existing common::scrollbar::Bar.
        let viewport = PhysRect { left: 0, top: 0, right: 400, bottom: 500 };
        let track = sb.track_rect(viewport, expanded, false);
        assert_eq!(track, PhysRect { left: 388, top: 0, right: 400, bottom: 500 });
        let bar = Bar { top: 0, len: 500, page: 500, max: 1500, min_thumb: 30 };
        let thumb = sb.thumb_rect(bar, 0, track).expect("thumb");
        assert_eq!(thumb.left, 388);
        assert_eq!(thumb.right, 400);
        assert_eq!(thumb.top, 0);
        assert_eq!(thumb.bottom, 125);
    }

    #[test]
    fn classic_fixed17_is_seventeen_dip() {
        let p = ScrollbarPolicy { style: ScrollbarStyle::ClassicFixed17, ..Default::default() };
        assert_eq!(scrollbar_width_dip(&p), 17);
        let p = ScrollbarPolicy { style: ScrollbarStyle::ClassicFixed17, os_dynamic_scrollbars: false, ..Default::default() };
        assert_eq!(scrollbar_width_dip(&p), 17);
    }

    #[test]
    fn dynamic_scrollbars_off_stays_expanded_without_override() {
        let p = ScrollbarPolicy {
            style: ScrollbarStyle::ConsciousDynamic,
            os_dynamic_scrollbars: false,
            user_override_conscious: None,
            hovered_or_dragging: false,
        };
        assert_eq!(scrollbar_width_dip(&p), 12);

        // Explicit conscious override forces expansion.
        let p = ScrollbarPolicy { user_override_conscious: Some(true), ..p };
        assert_eq!(scrollbar_width_dip(&p), 12);
    }

    #[test]
    fn conscious_expands_on_hover_4_to_12() {
        let base = ScrollbarPolicy {
            style: ScrollbarStyle::ConsciousDynamic,
            os_dynamic_scrollbars: true,
            user_override_conscious: None,
            hovered_or_dragging: false,
        };
        assert_eq!(scrollbar_width_dip(&base), 4);
        let p = ScrollbarPolicy { hovered_or_dragging: true, ..base };
        assert_eq!(scrollbar_width_dip(&p), 12);
    }

    #[test]
    fn dynamic_scrollbars_off_with_override_false_stays_expanded() {
        let p = ScrollbarPolicy {
            style: ScrollbarStyle::ConsciousDynamic,
            os_dynamic_scrollbars: false,
            user_override_conscious: Some(false),
            hovered_or_dragging: false,
        };
        assert_eq!(scrollbar_width_dip(&p), 12);
    }
}
