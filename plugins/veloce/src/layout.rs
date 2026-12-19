//! Where the three pills go, by taffy Flexbox, and which points hit them. Pure (no Windows call), tested.
//!
//! All numbers here are physical pixels of the bar window: the caller scales the DIP tokens by the monitor DPI.

use crate::palette::LayoutTokens;
use taffy::prelude::*;

/// An axis-aligned rectangle in window pixels.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Bounds {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

impl Bounds {
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }

    /// Inside the rectangle with corners rounded by `radius`.
    pub fn contains_rounded(&self, radius: f32, x: f32, y: f32) -> bool {
        if !(x >= self.x && y >= self.y && x < self.right() && y < self.bottom()) {
            return false;
        }
        let r = radius.min(self.w / 2.0).min(self.h / 2.0).max(0.0);
        let cx = x.clamp(self.x + r, self.right() - r);
        let cy = y.clamp(self.y + r, self.bottom() - r);
        let (dx, dy) = (x - cx, y - cy);
        dx * dx + dy * dy <= r * r
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub struct BarLayout {
    /// Every pill: the left group's, then the center group's, then the right group's, each in its order.
    pub pills: Vec<Bounds>,
    /// Corner radius of every pill, in pixels.
    pub radius: f32,
    /// Horizontal padding between a pill's edge and its content, in pixels.
    pub pad_x: f32,
    /// Height the bar window needs (top margin plus bar).
    pub window_height: f32,
}

impl BarLayout {
    /// Which pill is under the point, as an index into `pills`.
    pub fn pill_at(&self, x: f32, y: f32) -> Option<usize> {
        self.pills.iter().position(|p| p.contains_rounded(self.radius, x, y))
    }

    /// False in the gaps between and around the pills: there the click goes through to the windows below.
    pub fn is_inside_any_pill(&self, x: f32, y: f32) -> bool {
        self.pill_at(x, y).is_some()
    }
}

/// Lays out the bar across `bar_width` pixels. `groups` holds, for the left, center and right group, the measured
/// content width of each pill in pixels; a pill adds horizontal padding around its content. The left group starts
/// at the left edge, the right group ends at the right edge, and the center group is centered on the bar whatever
/// the side groups measure. Pills in a group are `module_gap` apart. An empty group takes no pills.
pub fn compute(tokens: &LayoutTokens, scale: f32, bar_width: f32, groups: [&[f32]; 3]) -> Result<BarLayout, taffy::TaffyError> {
    let scale = if scale.is_finite() && scale > 0.0 { scale } else { 1.0 };
    let gap = tokens.module_gap * scale;
    let top = tokens.top_margin * scale;
    let bar_h = tokens.bar_height * scale;
    let pad_x = tokens.pill_radius.max(8.0) * scale;

    let mut tree: TaffyTree<()> = TaffyTree::new();
    let justify = [JustifyContent::FLEX_START, JustifyContent::CENTER, JustifyContent::FLEX_END];
    let mut slots = Vec::with_capacity(3);
    let mut pills = Vec::new();
    for (widths, justify) in groups.iter().zip(justify) {
        let mut children = Vec::with_capacity(widths.len());
        for w in widths.iter() {
            let pill = tree.new_leaf(Style {
                size: Size { width: length(w.max(0.0) + 2.0 * pad_x), height: auto() },
                flex_shrink: 0.0,
                ..Default::default()
            })?;
            children.push(pill);
        }
        // Three equal slots: the middle one centres its group on the bar, not between the side groups.
        let slot = tree.new_with_children(
            Style {
                display: Display::Flex,
                flex_direction: FlexDirection::Row,
                flex_grow: 1.0,
                flex_basis: length(0.0),
                min_size: Size { width: length(0.0), height: auto() },
                justify_content: justify,
                align_items: AlignItems::STRETCH,
                gap: Size { width: length(gap), height: length(0.0) },
                ..Default::default()
            },
            &children,
        )?;
        slots.push(slot);
        pills.push((slot, children));
    }
    let root = tree.new_with_children(
        Style {
            display: Display::Flex,
            flex_direction: FlexDirection::Row,
            size: Size { width: length(bar_width), height: length(top + bar_h) },
            padding: taffy::Rect { left: length(gap), right: length(gap), top: length(top), bottom: length(0.0) },
            gap: Size { width: length(gap), height: length(0.0) },
            align_items: AlignItems::STRETCH,
            ..Default::default()
        },
        &slots,
    )?;
    tree.compute_layout(root, Size { width: AvailableSpace::Definite(bar_width), height: AvailableSpace::Definite(top + bar_h) })?;

    let mut out = BarLayout { radius: tokens.pill_radius * scale, pad_x, window_height: top + bar_h, ..Default::default() };
    for (slot, children) in pills {
        let s = tree.layout(slot)?.location;
        for child in children {
            let p = tree.layout(child)?;
            out.pills.push(Bounds { x: s.x + p.location.x, y: s.y + p.location.y, w: p.size.width, h: p.size.height });
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn tokens() -> LayoutTokens {
        LayoutTokens { bar_height: 40.0, pill_radius: 12.0, module_gap: 10.0, top_margin: 8.0, border_width: 1.0 }
    }

    fn one_each(l: f32, c: f32, r: f32, scale: f32, width: f32) -> BarLayout {
        compute(&tokens(), scale, width, [&[l], &[c], &[r]]).unwrap()
    }

    #[test]
    fn pills_sit_left_center_right() {
        let l = one_each(100.0, 60.0, 140.0, 1.0, 1920.0);
        let [a, b, c] = [l.pills[0], l.pills[1], l.pills[2]];
        assert_eq!(l.window_height, 48.0);
        // padding 12 on both sides of the content
        assert_eq!((a.w, b.w, c.w), (124.0, 84.0, 164.0));
        for p in &l.pills {
            assert_eq!((p.y, p.h), (8.0, 40.0));
        }
        assert_eq!(a.x, 10.0);
        assert_eq!(c.right(), 1910.0);
        assert!((b.x + b.w / 2.0 - 960.0).abs() <= 1.0, "center pill at {b:?}");
    }

    #[test]
    fn dpi_scales_everything() {
        let l = one_each(150.0, 90.0, 210.0, 1.5, 2880.0);
        assert_eq!(l.window_height, 72.0);
        assert_eq!(l.radius, 18.0);
        assert_eq!(l.pills[0].x, 15.0);
        assert_eq!(l.pills[0].y, 12.0);
        assert_eq!(l.pills[0].w, 150.0 + 2.0 * 18.0);
        assert_eq!(l.pills[2].right(), 2880.0 - 15.0);
    }

    #[test]
    fn center_stays_centered_with_uneven_sides() {
        let l = compute(&tokens(), 1.0, 1000.0, [&[300.0, 40.0], &[50.0], &[]]).unwrap();
        let b = l.pills[2];
        assert!((b.x + b.w / 2.0 - 500.0).abs() <= 1.0, "{b:?}");
    }

    #[test]
    fn several_pills_in_a_group() {
        let l = compute(&tokens(), 1.0, 1920.0, [&[50.0, 30.0], &[60.0, 60.0], &[20.0, 20.0, 20.0]]).unwrap();
        assert_eq!(l.pills.len(), 7);
        // left group from the left edge, module_gap apart
        assert_eq!(l.pills[0].x, 10.0);
        assert_eq!(l.pills[1].x, l.pills[0].right() + 10.0);
        // center group centered as a whole
        let (c0, c1) = (l.pills[2], l.pills[3]);
        assert_eq!(c1.x, c0.right() + 10.0);
        assert!(((c0.x + c1.right()) / 2.0 - 960.0).abs() <= 1.0, "{c0:?} {c1:?}");
        // right group ends at the right edge, in order
        assert_eq!(l.pills[6].right(), 1910.0);
        assert!(l.pills[4].x < l.pills[5].x && l.pills[5].x < l.pills[6].x);
    }

    #[test]
    fn empty_groups() {
        let l = compute(&tokens(), 1.0, 1920.0, [&[], &[60.0], &[]]).unwrap();
        assert_eq!(l.pills.len(), 1);
        assert!((l.pills[0].x + l.pills[0].w / 2.0 - 960.0).abs() <= 1.0);
        let none = compute(&tokens(), 1.0, 1920.0, [&[], &[], &[]]).unwrap();
        assert!(none.pills.is_empty());
        assert!(!none.is_inside_any_pill(960.0, 28.0));
    }

    #[test]
    fn hits_inside_pills_and_misses_gaps() {
        let l = one_each(100.0, 60.0, 140.0, 1.0, 1920.0);
        let [a, b, c] = [l.pills[0], l.pills[1], l.pills[2]];
        assert_eq!(l.pill_at(a.x + a.w / 2.0, 28.0), Some(0));
        assert_eq!(l.pill_at(b.x + b.w / 2.0, 28.0), Some(1));
        assert_eq!(l.pill_at(c.x + c.w / 2.0, 28.0), Some(2));
        // gap between left and center pill, the top margin, the left edge of the screen
        assert!(!l.is_inside_any_pill((a.right() + b.x) / 2.0, 28.0));
        assert!(!l.is_inside_any_pill(a.x + a.w / 2.0, 4.0));
        assert!(!l.is_inside_any_pill(3.0, 28.0));
        // the right edge is outside (half-open), the left edge inside
        assert!(!l.is_inside_any_pill(a.right(), 28.0));
        assert!(l.is_inside_any_pill(a.x, 28.0));
    }

    #[test]
    fn rounded_corners_let_clicks_through() {
        let r = Bounds { x: 0.0, y: 0.0, w: 100.0, h: 40.0 };
        assert!(!r.contains_rounded(12.0, 0.5, 0.5));
        assert!(r.contains_rounded(12.0, 12.0, 0.5));
        assert!(r.contains_rounded(0.0, 0.5, 0.5));
        assert!(!r.contains_rounded(12.0, 99.5, 39.5));
        // a radius larger than half the height is clamped to a stadium
        assert!(r.contains_rounded(100.0, 50.0, 1.0));
    }

    #[test]
    fn bad_scale_is_treated_as_one() {
        assert_eq!(one_each(10.0, 10.0, 10.0, 0.0, 800.0), one_each(10.0, 10.0, 10.0, 1.0, 800.0));
    }
}
