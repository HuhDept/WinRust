//! Action Center submodule: layout, notification grouping, and painting.
//! (split out of fly.rs; shares its items through `super::*`).

use super::*;

#[allow(dead_code)] // Action Center staged, dispatched later
mod layout;
#[allow(dead_code)]
mod notifs;
#[allow(dead_code)]
mod paint;

#[cfg_attr(not(test), allow(unused_imports))]
pub(crate) use layout::{compute_action_center_rect, quick_action_tile_rects, BarDockSide, ACTION_CENTER_WIDTH_DIP};
#[cfg_attr(not(test), allow(unused_imports))]
pub(crate) use notifs::{clear_all, dismiss_id, group_notifications, toggle_group, NotifEntry};
#[allow(unused_imports)]
pub(crate) use paint::paint_action_center;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn action_center_rect_right_side_does_not_overlap_topbar() {
        let work = (0, 0, 1920, 1080);
        let rc = compute_action_center_rect(work, BarDockSide::Right, 40, false, 0, 1.0);
        // panel sits at the interior left edge of topbar, never overlapping it
        assert_eq!(rc.x, 1920 - ACTION_CENTER_WIDTH_DIP - 40);
        assert_eq!(rc.w, ACTION_CENTER_WIDTH_DIP);
        assert_eq!(rc.x + rc.w, 1920 - 40);
        assert_eq!(rc.y, 0);
        assert_eq!(rc.h, 1080);
    }

    #[test]
    fn action_center_rect_other_sides_dock_right_edge() {
        let work = (0, 0, 1920, 1080);
        for side in [BarDockSide::Bottom, BarDockSide::Top, BarDockSide::Left] {
            let rc = compute_action_center_rect(work, side, 40, false, 0, 1.0);
            assert_eq!(rc.x, 1920 - ACTION_CENTER_WIDTH_DIP);
            assert_eq!(rc.y, 0);
            assert_eq!(rc.h, 1080);
        }
    }

    #[test]
    fn quick_tile_rects_collapsed_show_max_4() {
        let area = (0, 0, 396, 300);
        let r = quick_action_tile_rects(area, 10, false, 1.0);
        assert_eq!(r.len(), 4, "collapsed shows at most one row of 4");
        assert_eq!(r[0].3, 64, "tile height is 64 DIP");
        // gap 4 DIP between columns
        assert!(r[1].0 > r[0].0 + r[0].2);
    }

    #[test]
    fn quick_tile_rects_expanded_show_multiple_rows() {
        let area = (0, 0, 396, 900);
        let r = quick_action_tile_rects(area, 10, true, 1.0);
        assert_eq!(r.len(), 10, "expanded shows all tiles");
        let rows: Vec<i32> = r.iter().map(|t| t.1).collect();
        assert!(rows.windows(2).any(|w| w[1] > w[0]), "multiple rows appear when expanded");
    }

    #[test]
    fn group_notifications_preserves_order() {
        let entries = vec![
            NotifEntry { id: 1, app_name: "A".into(), title: "t1".into(), body: "b1".into() },
            NotifEntry { id: 2, app_name: "B".into(), title: "t2".into(), body: "b2".into() },
            NotifEntry { id: 3, app_name: "A".into(), title: "t3".into(), body: "b3".into() },
        ];
        let g = group_notifications(entries);
        assert_eq!(g.len(), 2);
        assert_eq!(g[0].app_name, "A");
        assert_eq!(g[0].items.iter().map(|e| e.id).collect::<Vec<_>>(), vec![1, 3]);
        assert_eq!(g[1].app_name, "B");
        assert_eq!(g[1].items.iter().map(|e| e.id).collect::<Vec<_>>(), vec![2]);
    }

    #[test]
    fn dismiss_id_removes_and_prunes() {
        let entries = vec![
            NotifEntry { id: 1, app_name: "A".into(), title: "t1".into(), body: "b1".into() },
            NotifEntry { id: 2, app_name: "A".into(), title: "t2".into(), body: "b2".into() },
        ];
        let mut g = group_notifications(entries);
        assert!(dismiss_id(&mut g, 1));
        assert_eq!(g[0].items.len(), 1);
        assert_eq!(g[0].items[0].id, 2);
        assert!(dismiss_id(&mut g, 2));
        assert!(g.is_empty(), "empty groups pruned");
    }

    #[test]
    fn clear_all_empties() {
        let mut g = group_notifications(vec![
            NotifEntry { id: 1, app_name: "A".into(), title: "t".into(), body: "b".into() },
        ]);
        clear_all(&mut g);
        assert!(g.is_empty());
    }

    #[test]
    fn toggle_group_flips() {
        let mut g = group_notifications(vec![NotifEntry { id: 1, app_name: "A".into(), title: "t".into(), body: "b".into() }]);
        assert!(!g[0].collapsed);
        assert!(toggle_group(&mut g, 0));
        assert!(g[0].collapsed);
        assert!(!toggle_group(&mut g, 0));
        assert!(!toggle_group(&mut g, 9));
    }
}
