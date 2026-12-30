//! Windows 10 Start rail: left navigation rail with hamburger toggle,
//! user/documents/pictures/settings/power items anchored at the bottom.
//! Pure geometry, host-testable.

use super::*;

/// Collapsed rail width in DIPs.
pub const RAIL_COLLAPSED_DIP: i32 = 48;
/// Expanded rail width in DIPs.
pub const RAIL_EXPANDED_DIP: i32 = 220;

/// Rail navigation items in classic Windows 10 order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RailItem {
    Hamburger,
    User,
    Documents,
    Pictures,
    Settings,
    Power,
}

/// Bottom-anchored items in order: User, Documents, Pictures, Settings, Power.
const BOTTOM_ITEMS: [RailItem; 5] = [
    RailItem::User,
    RailItem::Documents,
    RailItem::Pictures,
    RailItem::Settings,
    RailItem::Power,
];

/// Item height in DIPs.
const ITEM_H_DIP: i32 = 48;
/// Gap between bottom items in DIPs.
const ITEM_GAP_DIP: i32 = 8;
/// Bottom padding in DIPs.
const BOTTOM_PAD_DIP: i32 = 16;
/// Top padding for hamburger in DIPs.
const TOP_PAD_DIP: i32 = 16;

/// Computes the rect of each rail item in physical pixels.
/// Hamburger at top; User/Documents/Pictures/Settings/Power anchored at bottom.
pub fn rail_item_rects(
    rail_w: i32,
    panel_h: i32,
    scale: f32,
) -> [(RailItem, (i32, i32, i32, i32)); 6] {
    let w = (rail_w as f32 * scale) as i32;
    let h = (panel_h as f32 * scale) as i32;
    let item_h = (ITEM_H_DIP as f32 * scale) as i32;
    let gap = (ITEM_GAP_DIP as f32 * scale) as i32;
    let top_pad = (TOP_PAD_DIP as f32 * scale) as i32;
    let bottom_pad = (BOTTOM_PAD_DIP as f32 * scale) as i32;

    let mut rects = [(RailItem::Hamburger, (0, 0, 0, 0)); 6];

    // Hamburger at top.
    rects[0] = (RailItem::Hamburger, (0, top_pad, w, top_pad + item_h));

    // Bottom items anchored from bottom.
    let bottom_start =
        h - bottom_pad - BOTTOM_ITEMS.len() as i32 * item_h - (BOTTOM_ITEMS.len() - 1) as i32 * gap;
    for (i, item) in BOTTOM_ITEMS.iter().enumerate() {
        let top = bottom_start + i as i32 * (item_h + gap);
        rects[i + 1] = (*item, (0, top, w, top + item_h));
    }

    rects
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hamburger_at_top_and_bottom_items_ordered() {
        let rects = rail_item_rects(48, 700, 1.0);
        let labels: Vec<RailItem> = rects.iter().map(|(it, _)| *it).collect();
        assert_eq!(
            labels,
            vec![
                RailItem::Hamburger,
                RailItem::User,
                RailItem::Documents,
                RailItem::Pictures,
                RailItem::Settings,
                RailItem::Power,
            ]
        );
        // Hamburger at top pad.
        assert_eq!(rects[0].1 .1, 16);
        // All full width of the rail.
        for (_, (l, _, r, _)) in &rects {
            assert_eq!(*l, 0);
            assert_eq!(*r, 48);
        }
        // Bottom items ordered top to bottom.
        let tops: Vec<i32> = rects[1..].iter().map(|(_, (_, t, _, _))| *t).collect();
        for w in tops.windows(2) {
            assert!(w[0] < w[1]);
        }
        // Power bottom edge aligns to panel bottom minus pad.
        assert_eq!(rects[5].1 .3, 700 - 16);
    }

    #[test]
    fn scale_applies_to_rects() {
        let a = rail_item_rects(48, 700, 1.0);
        let b = rail_item_rects(48, 700, 1.5);
        assert!((b[0].1 .3 - b[0].1 .1) > (a[0].1 .3 - a[0].1 .1));
    }
}
