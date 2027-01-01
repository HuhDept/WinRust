//! Live Tiles engine: pure deterministic 2D packing, animation policy/scheduler, offline content.
//! Exposed from `fly/mod.rs`; wired into `fly/draw/metro` for the Metro Start layout.

pub mod anim;
pub mod grid;
pub mod providers;

#[allow(unused_imports)] // staged for the tile content providers
pub use anim::{TileAnimPhase, TileAnimPolicy, animations_allowed, TileScheduler};
pub use grid::{FlowAxis, PlacedTile, TileItem, TileSize, pack_tiles};
#[allow(unused_imports)] // staged for the tile content providers
pub use providers::{LiveTileContent, secondary_summary};

/// Context menu actions available on a Live Tile.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TileContextAction {
    Resize(TileSize),
    Unpin,
    OpenFileLocation,
    RunAsAdmin,
}

/// Context menu actions for a tile of the given current size (offers the next size in the cycle).
pub fn context_menu_actions(current: TileSize) -> Vec<TileContextAction> {
    vec![
        TileContextAction::Resize(current.next_size()),
        TileContextAction::Unpin,
        TileContextAction::OpenFileLocation,
        TileContextAction::RunAsAdmin,
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn items() -> Vec<TileItem> {
        (0..6)
            .map(|i| TileItem {
                id: i.to_string(),
                label: format!("t{i}"),
                size: match i % 4 {
                    0 => TileSize::Small,
                    1 => TileSize::Medium,
                    2 => TileSize::Wide,
                    _ => TileSize::Large,
                },
                group: 0,
                accent_rgb: 0,
            })
            .collect()
    }

    fn no_overlap(placed: &[PlacedTile]) -> bool {
        for (a, b) in placed.iter().zip(placed.iter().skip(1)) {
            let overlap = a.x < b.x + b.w && a.x + a.w > b.x && a.y < b.y + b.h && a.y + a.h > b.y;
            if overlap {
                return false;
            }
        }
        true
    }

    #[test]
    fn pack_all_sizes_no_overlap_both_axes() {
        let it = items();
        let (ph, cw, ch) = pack_tiles(&it, FlowAxis::HorizontalGroups, 6);
        assert_eq!(ph.len(), 6);
        assert!(cw > 0 && ch > 0);
        assert!(no_overlap(&ph));
        let (pv, cw2, ch2) = pack_tiles(&it, FlowAxis::VerticalColumns, 6);
        assert_eq!(pv.len(), 6);
        assert!(cw2 > 0 && ch2 > 0);
        assert!(no_overlap(&pv));
    }

    #[test]
    fn animations_blocked_by_each_brake() {
        let on = TileAnimPolicy { enabled: true, reduced_motion: false, battery_saver: false, remote_session: false, high_contrast: false, fullscreen_busy: false, visible: true };
        assert!(animations_allowed(&on));
        let mut off = on;
        off.reduced_motion = true;
        assert!(!animations_allowed(&off));
        let mut off = on;
        off.battery_saver = true;
        assert!(!animations_allowed(&off));
        let mut off = on;
        off.remote_session = true;
        assert!(!animations_allowed(&off));
        let mut off = on;
        off.high_contrast = true;
        assert!(!animations_allowed(&off));
        let mut off = on;
        off.fullscreen_busy = true;
        assert!(!animations_allowed(&off));
        let mut off = on;
        off.visible = false;
        assert!(!animations_allowed(&off));
    }

    #[test]
    fn scheduler_staggers_and_resets() {
        let mut s = TileScheduler::new();
        let p = TileAnimPolicy { enabled: true, reduced_motion: false, battery_saver: false, remote_session: false, high_contrast: false, fullscreen_busy: false, visible: true };
        let (r0, i0) = s.step(0, &p, 3);
        assert!(r0);
        assert_eq!(i0, Some(0));
        assert!(!s.step(4999, &p, 3).0);
        let (r2, i2) = s.step(5000, &p, 3);
        assert!(r2);
        assert_eq!(i2, Some(1));
        s.reset();
        assert!(!s.step(100, &p, 3).0);
    }

    #[test]
    fn context_menu_actions_offers_resize_unpin_open_runas() {
        let acts = context_menu_actions(TileSize::Small);
        assert!(acts.iter().any(|a| matches!(a, TileContextAction::Resize(TileSize::Medium))));
        assert!(acts.iter().any(|a| matches!(a, TileContextAction::Unpin)));
        assert!(acts.iter().any(|a| matches!(a, TileContextAction::OpenFileLocation)));
        assert!(acts.iter().any(|a| matches!(a, TileContextAction::RunAsAdmin)));
    }
}
