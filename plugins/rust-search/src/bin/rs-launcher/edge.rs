//! Opening at the edge of a hidden taskbar (the bar's setting "Search while the bar is hidden").
use crate::*;
use winrust_common::search::hidden_bar::HiddenBar;
use winrust_common::style::{Side, autohide, side};

const GAP: i32 = 12;
/// A hidden bar may leave a thin line on the screen: less than this of it does not count as shown.
const SLIVER: i32 = 8;

/// Where the card opens at the edge.
#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) struct Spot {
    pub(crate) x: i32,
    pub(crate) y: i32,
    pub(crate) up: bool,    // `y` is the card's bottom: it grows upwards
    pub(crate) slide: f32,  // how far from its place it starts, in unscaled pixels
    pub(crate) room: i32,
}

/// The card `w` wide at the `side` of `work`. `usual` is where it opens otherwise: beside a bar at the left or the right
/// it keeps that height.
pub(crate) fn spot(work: RECT, side: Side, w: i32, gap: i32, usual: (i32, i32)) -> Spot {
    let at = |x, y| Spot { x, y, up: false, slide: 16.0, room: work.bottom - y };
    match side {
        Side::Bottom => Spot { x: usual.0, y: work.bottom - gap, up: true, slide: 16.0, room: work.bottom - work.top - 2 * gap },
        Side::Top => Spot { slide: -16.0, ..at(usual.0, work.top + gap) },
        Side::Left => at(work.left + gap, usual.1),
        Side::Right => at(work.right - gap - w, usual.1),
    }
}

/// Whether enough of `bar` is on `mon` to be seen.
fn on_screen(bar: RECT, mon: RECT) -> bool {
    let w = bar.right.min(mon.right) - bar.left.max(mon.left);
    let h = bar.bottom.min(mon.bottom) - bar.top.max(mon.top);
    w.min(h) > SLIVER
}

/// None of the taskbars is to be seen on `mon`.
unsafe fn bar_hidden(mon: RECT) -> bool {
    for class in ["topbar", "topbar_second"] {
        let class = wide(class);
        let mut bar = null_mut();
        loop {
            bar = FindWindowExW(null_mut(), bar, class.as_ptr(), null());
            if bar.is_null() { break; }
            let mut r: RECT = zeroed();
            if IsWindowVisible(bar) != 0 && GetWindowRect(bar, &mut r) != 0 && on_screen(r, mon) { return false; }
        }
    }
    true
}

/// The card's place for this opening when it is to be at the edge, else None. A bar that is on screen now keeps its
/// edge to itself.
pub(crate) unsafe fn wanted(mi: &MONITORINFO, scale: f32, usual: (i32, i32)) -> Option<Spot> {
    if HiddenBar::saved() != HiddenBar::AtEdge || !autohide() || !bar_hidden(mi.rcMonitor) { return None; }
    let p = |v: i32| (v as f32 * scale) as i32;
    Some(spot(mi.rcWork, side(), p(W), p(GAP), usual))
}

#[cfg(test)]
mod tests {
    use super::*;

    const WORK: RECT = RECT { left: 0, top: 0, right: 1920, bottom: 1080 };

    #[test]
    fn the_card_opens_at_the_bars_edge() {
        let usual = (600, 216);
        let b = spot(WORK, Side::Bottom, 720, 12, usual);
        assert_eq!((b.x, b.y, b.up, b.room), (600, 1068, true, 1056));
        let t = spot(WORK, Side::Top, 720, 12, usual);
        assert_eq!((t.x, t.y, t.up, t.slide), (600, 12, false, -16.0));
        assert_eq!((spot(WORK, Side::Left, 720, 12, usual).x, spot(WORK, Side::Right, 720, 12, usual).x), (12, 1188));
    }

    #[test]
    fn a_card_over_the_bottom_edge_grows_upwards() {
        let mut s = St { scale: 1.0, y: 1068, height: 64.0, up: true, ..St::default() };
        assert_eq!(s.window_y(), 1004);
        s.height = 500.0;
        assert_eq!(s.window_y(), 568);
        s.up = false;
        assert_eq!(s.window_y(), 1068);
    }

    #[test]
    fn a_bar_past_the_edge_or_a_thin_line_of_it_is_hidden() {
        let bar = |top, bottom| RECT { left: 0, top, right: 1920, bottom };
        assert!(on_screen(bar(1032, 1080), WORK));
        assert!(!on_screen(bar(1080, 1128), WORK));
        assert!(!on_screen(bar(1078, 1126), WORK));
    }
}
