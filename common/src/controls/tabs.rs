//! Pure `Tabs` bar layout, hit-testing, and visual resolution supporting Fluent
//! bottom-indicator pills and classic raised tabs.

use super::{ControlState, ControlVisual};
use crate::{
    materials::PaintBackend,
    motion::MotionPolicy,
    style::{
        ChromeKind,
        color::{ExtendedPalette, Rgba8},
    },
    ui_metrics::{DpiSnap, GeometrySpec, PhysPoint, PhysRect, ScaledMetrics},
};

/// Visual tab style derived from `ChromeKind`.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum TabStyle {
    FluentIndicator,
    ClassicTab,
}

impl TabStyle {
    pub const fn from_chrome(chrome: ChromeKind) -> Self {
        match chrome {
            ChromeKind::Win98Bevel | ChromeKind::WinXpLuna | ChromeKind::Win7Gloss => Self::ClassicTab,
            ChromeKind::Modern | ChromeKind::Glass => Self::FluentIndicator,
        }
    }
}

/// Physical-pixel layout of a single tab item.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TabItemLayout {
    pub index: usize,
    pub rect: PhysRect,
    pub indicator_rect: Option<PhysRect>,
    pub active: bool,
}

/// Complete horizontal tab bar layout.
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct TabBarLayout {
    pub bounds: PhysRect,
    pub items: Vec<TabItemLayout>,
}

/// Resolved visual tokens for one tab item.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct TabItemVisual {
    pub visual: ControlVisual,
    pub style: TabStyle,
    pub indicator_color: Option<Rgba8>,
    pub active: bool,
}

/// Lays out horizontal tabs inside `bounds` using explicit physical `widths_px`.
pub fn layout_tab_bar(
    bounds: PhysRect,
    widths_px: &[i32],
    active_index: usize,
    geometry: &GeometrySpec,
    metrics: &ScaledMetrics,
    chrome: ChromeKind,
    rtl: bool,
) -> TabBarLayout {
    let style = TabStyle::from_chrome(chrome);
    let gap = DpiSnap::dip_to_px(2.0, metrics.dpi).max(0);
    let ind_h = DpiSnap::dip_to_px(geometry.indicator_height_dip.max(2) as f32, metrics.dpi).max(2);
    let ind_inset = DpiSnap::dip_to_px(8.0, metrics.dpi).max(2);

    let mut items = Vec::with_capacity(widths_px.len());
    let mut cursor = if rtl { bounds.right } else { bounds.left };

    for (index, &raw_w) in widths_px.iter().enumerate() {
        let w = raw_w.max(1);
        let rect = if rtl {
            let right = cursor;
            let left = (cursor - w).max(bounds.left);
            cursor = (left - gap).max(bounds.left);
            PhysRect { left, top: bounds.top, right, bottom: bounds.bottom }
        } else {
            let left = cursor;
            let right = (cursor + w).min(bounds.right);
            cursor = (right + gap).min(bounds.right);
            PhysRect { left, top: bounds.top, right, bottom: bounds.bottom }
        };
        let active = index == active_index;
        let indicator_rect = if active && style == TabStyle::FluentIndicator && rect.width() > 2 {
            let inset = ind_inset.min(rect.width() / 4);
            Some(PhysRect {
                left: rect.left + inset,
                top: (rect.bottom - ind_h).max(rect.top),
                right: (rect.right - inset).max(rect.left + inset + 1),
                bottom: rect.bottom,
            })
        } else {
            None
        };
        items.push(TabItemLayout { index, rect, indicator_rect, active });
    }
    TabBarLayout { bounds, items }
}

/// Returns the index of the tab containing `pt`, if any.
pub fn hit_test_tab_bar(pt: PhysPoint, layout: &TabBarLayout) -> Option<usize> {
    layout.items.iter().find(|it| it.rect.contains(pt)).map(|it| it.index)
}

/// Resolves visual tokens for an active or inactive tab item.
#[allow(clippy::too_many_arguments)]
pub fn resolve_tab_item(
    active: bool,
    state: ControlState,
    palette: &ExtendedPalette,
    metrics: &ScaledMetrics,
    motion: &MotionPolicy,
    chrome: ChromeKind,
    backend: PaintBackend,
    reduced_motion: bool,
) -> TabItemVisual {
    let style = TabStyle::from_chrome(chrome);
    let mut visual = ControlVisual::resolve(
        state, palette, metrics, motion, chrome, backend, reduced_motion, false,
    );
    if active {
        visual.bg = palette.elevated_pane;
        visual.fg = palette.text_primary;
    } else if state == ControlState::Rest {
        visual.bg = palette.window_client;
        visual.fg = palette.text_secondary;
    }
    let indicator_color = (active && style == TabStyle::FluentIndicator).then_some(palette.accent_ramp.base);
    TabItemVisual { visual, style, indicator_color, active }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{
        style::{BarSurfaceKind, CardAnchor, CornerMode, OnAccentMode, PALS},
        ui_metrics::WindowThemeState,
    };

    #[test]
    fn tabs_layout_hit_test_and_fluent_vs_classic_indicator() {
        let geom = GeometrySpec::derive_from(CornerMode::Round, ChromeKind::Modern, BarSurfaceKind::Frosted);
        let metrics = ScaledMetrics::compute(&geom, WindowThemeState::new(true, false, 96));
        let pal = ExtendedPalette::derive_from(
            PALS[0], false, OnAccentMode::Auto, CardAnchor::MixBgText, BarSurfaceKind::Frosted, ChromeKind::Modern,
        );
        let motion = MotionPolicy::derive_from(ChromeKind::Modern, BarSurfaceKind::Frosted);
        let bounds = PhysRect { left: 0, top: 0, right: 320, bottom: 32 };

        let fluent = layout_tab_bar(bounds, &[100, 100, 100], 1, &geom, &metrics, ChromeKind::Modern, false);
        assert_eq!(fluent.items.len(), 3);
        assert!(fluent.items[0].indicator_rect.is_none());
        assert!(fluent.items[1].indicator_rect.is_some());
        assert_eq!(hit_test_tab_bar(PhysPoint { x: 10, y: 16 }, &fluent), Some(0));
        assert_eq!(hit_test_tab_bar(PhysPoint { x: 120, y: 16 }, &fluent), Some(1));
        assert_eq!(hit_test_tab_bar(PhysPoint { x: 319, y: 16 }, &fluent), None);

        let vis_active = resolve_tab_item(
            true, ControlState::Rest, &pal, &metrics, &motion, ChromeKind::Modern, PaintBackend::Tier1GdiOpaque, false,
        );
        assert_eq!(vis_active.style, TabStyle::FluentIndicator);
        assert_eq!(vis_active.indicator_color, Some(pal.accent_ramp.base));

        let classic = layout_tab_bar(bounds, &[100, 100], 0, &geom, &metrics, ChromeKind::Win98Bevel, false);
        assert!(classic.items[0].indicator_rect.is_none());
        let vis_classic = resolve_tab_item(
            true, ControlState::Rest, &pal, &metrics, &motion, ChromeKind::Win98Bevel, PaintBackend::Tier1GdiOpaque, false,
        );
        assert_eq!(vis_classic.style, TabStyle::ClassicTab);
        assert_eq!(vis_classic.indicator_color, None);
    }
}
