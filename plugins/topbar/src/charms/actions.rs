//! The five charms (Win8/8.1 order) and the pure geometry of their buttons inside the 86 DIP bar.

/// The five charms, top to bottom as in Windows 8/8.1: Search, Share, Start, Devices, Settings.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CharmAction {
    Search,
    Share,
    Start,
    Devices,
    Settings,
}

pub const CHARMS: [CharmAction; 5] = [CharmAction::Search, CharmAction::Share, CharmAction::Start, CharmAction::Devices, CharmAction::Settings];

/// The bar's width in DIP.
pub const BAR_W_DIP: i32 = 86;

/// The rectangle of one charm button inside the bar: horizontally centered, stacked from the top with
/// equal steps, each 48x48 DIP with 9 DIP between them (5 * 48 + 4 * 9 = 276 DIP of buttons in the bar).
pub fn charm_rects(bar_h: i32, scale: f32) -> [(CharmAction, (i32, i32, i32, i32)); 5] {
    let s = if scale > 0.01 { scale } else { 1.0 };
    let w = (BAR_W_DIP as f32 * s).round() as i32;
    let btn = (48.0 * s).round() as i32;
    let gap = (9.0 * s).round() as i32;
    let stack = btn * 5 + gap * 4;
    let top = ((bar_h - stack) / 2).max(0);
    CHARMS.map(|a| {
        let i = a as usize;
        let x = (w - btn) / 2;
        (a, (x, top + i * (btn + gap), x + btn, top + i * (btn + gap) + btn))
    })
}

/// The charm under a bar-local point (px), if any.
pub fn charm_at(bar_h: i32, scale: f32, x: i32, y: i32) -> Option<CharmAction> {
    charm_rects(bar_h, scale).into_iter().find(|(_, r)| x >= r.0 && x < r.2 && y >= r.1 && y < r.3).map(|(a, _)| a)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rects_fill_the_86_dip_bar_evenly() {
        let rects = charm_rects(600, 1.0);
        // Five 48 DIP buttons, 9 DIP apart, centered: 5*48 + 4*9 = 276 -> top margin (600-276)/2 = 162.
        assert_eq!(rects[0], (CharmAction::Search, (19, 162, 67, 210)));
        assert_eq!(rects[1], (CharmAction::Share, (19, 219, 67, 267)));
        assert_eq!(rects[2], (CharmAction::Start, (19, 276, 67, 324)));
        assert_eq!(rects[3], (CharmAction::Devices, (19, 333, 67, 381)));
        assert_eq!(rects[4], (CharmAction::Settings, (19, 390, 67, 438)));
        // The order is the classic one.
        assert_eq!(rects.map(|(a, _)| a), CHARMS);
    }

    #[test]
    fn rects_scale_with_dpi() {
        let rects = charm_rects(1200, 2.0);
        let (r0, r4) = (rects[0].1, rects[4].1);
        assert_eq!(r0.2 - r0.0, 96, "48 DIP at scale 2");
        assert_eq!(r4.3 - r4.1, 96);
        assert!(r0.0 >= 0 && r0.1 >= 0 && r4.3 <= 1200);
    }

    #[test]
    fn hit_testing_finds_each_charm() {
        let rects = charm_rects(600, 1.0);
        for (a, r) in rects {
            let cx = (r.0 + r.2) / 2;
            let cy = (r.1 + r.3) / 2;
            assert_eq!(charm_at(600, 1.0, cx, cy), Some(a));
        }
        assert_eq!(charm_at(600, 1.0, 0, 0), None);
        assert_eq!(charm_at(600, 1.0, 85, 500), None, "the far edge below the stack is not a button");
    }
}
