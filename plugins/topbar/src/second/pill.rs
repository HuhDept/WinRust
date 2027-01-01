//! The floating dock on the other monitors for every style but Oxid (whose docks are dock.rs): the main dock's shape,
//! place and way of hiding (geometry.rs) at this monitor's size. What stands on it is the main bar's row, lent by dock.rs (#1942).

use super::*;
use crate::{Opt, opt};

/// The bars are floating docks that dock.rs does not draw.
pub(super) fn on() -> bool {
    crate::dock() && !crate::mac_dock()
}

/// The bars are floating docks, Oxid's or not: they slide in and out.
pub(super) fn floats() -> bool {
    crate::dock()
}

/// Windows reach under the dock: it reserves nothing, unless "Windows stop above the floating dock" is on (#1604).
pub(super) fn over_windows() -> bool {
    on() && opt(Opt::DockSpace) == 0
}

/// What the pointer has to touch: the monitor's whole bottom edge, and the gap under a dock that is out keeps it, as the main one.
pub(super) fn reach(m: [i32; 4], b: [i32; 4]) -> [i32; 4] {
    [m[0], b[1], m[2], m[3]]
}

/// The window in front was dragged down under the dock `bar`: it gets out of the way, as the main one (`dock_covered`).
pub(super) unsafe fn covered(bar: HWND, b: [i32; 4]) -> bool {
    let fg = GetForegroundWindow();
    // a maximized window never hides the dock (it could stay gone until the window was restored)
    over_windows() && !fg.is_null() && fg != bar && IsZoomed(fg) == 0 && crate::fullscreen::front_covers(bar, b)
}

/// Buttons that came or went, or a wider clock: a dock as wide as its contents takes its new width.
pub(crate) unsafe fn follow_content() {
    if !on() || !crate::fit_mode() {
        return;
    }
    let stale = |(w, m): (HWND, [i32; 4])| {
        let (now, want) = (dock::stands(w), super::monitors::real_bar(m));
        now[2] - now[0] != want[2] - want[0]
    };
    if content_changed(bars(), stale) {
        sync();
    }
}

fn content_changed(list: Vec<(HWND, [i32; 4])>, stale: impl FnMut((HWND, [i32; 4])) -> bool) -> bool {
    list.into_iter().filter(|&(w, _)| !is_extra(w)).any(stale)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_whole_edge_calls_the_dock_and_the_gap_keeps_it() {
        let m = [1920, 0, 3840, 1080];
        let b = dock::centered(m, 1152, 48, 8);
        assert_eq!(b, [2304, 1024, 3456, 1072]);
        let over = |pt, shown| workarea::over_edge(m, reach(m, b), pt, shown, workarea::Edge::Bottom, 1);
        assert!(over((1925, 1079), false)); // left of the dock, on the edge
        assert!(!over((2500, 1050), false)); // hidden: only the edge
        assert!(over((2500, 1050), true));
        assert!(over((2500, 1076), true)); // between the dock and the edge
        assert!(!over((2500, 900), true));
        assert!(!over((1900, 1079), true)); // the other monitor
    }

    #[test]
    fn vertical_companion_never_drives_dock_width_or_owns_a_monitor_button() {
        let panel = std::ptr::without_provenance_mut(11);
        let dock = std::ptr::without_provenance_mut(12);
        let main = [0, 0, 1920, 1080];
        let side = [1920, 0, 3840, 1080];
        extra::track(panel, crate::panels::Panel::new(workarea::Edge::Left));
        let mut list = vec![(panel, main)];
        assert!(!content_changed(list.clone(), |_| panic!("extra queried as a dock")));
        assert_eq!(bar_on(&list, isize::MIN + 1), None);
        list.push((dock, side));
        let mut queries = Vec::new();
        assert!(!content_changed(list.clone(), |(w, _)| { queries.push(w); false }));
        assert_eq!(queries, [dock]);
        assert!(content_changed(list, |(w, _)| w == dock));
        extra::forget(panel);
    }
}
