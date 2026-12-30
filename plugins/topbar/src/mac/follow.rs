//! topbar: the general bar size and icon size settings, taken over by the Oxid dock, which has sizes of its own.

use super::*;

/// The dock's height for the bar sizes small, normal, large and very small.
const HEIGHTS: [u8; 4] = [38, 44, 47, 34];

/// Sets the dock's own sizes from a changed bar size or icon size: (bar size, icon size in percent) before and now.
fn take(cfg: &mut i18n::style::GlassCfg, was: (u8, u8), now: (u8, u8)) {
    if was.0 != now.0 {
        cfg.dock = HEIGHTS[now.0 as usize % HEIGHTS.len()];
    }
    if was.1 != now.1 {
        let icons = i18n::style::DOCK_ICONS;
        cfg.icon = icons[(now.1.saturating_sub(50) as usize / 10).min(icons.len() - 1)]; // 60 %, the normal one: 28 px
        if cfg.dock > 0 {
            cfg.dock = cfg.dock.max(cfg.icon + 7); // room for it
        }
    }
}

/// Once a second: the size chosen last counts, there or in Oxid's settings.
pub(crate) unsafe fn follow_sizes() {
    thread_local! { static LAST: Cell<Option<(u8, u8)>> = const { Cell::new(None) }; }
    let now = mac_dock().then(|| (i18n::style::bar_size(), i18n::style::icon_size()));
    let (Some(was), Some(now)) = (LAST.replace(now), now) else { return };
    if was == now { return; }
    let mut cfg = i18n::style::shared_cfg();
    take(&mut cfg, was, now);
    if i18n::style::save_glass(&cfg).is_ok() { settings::relook(true); }
}

#[test]
fn a_changed_size_reaches_the_dock_and_an_unchanged_one_leaves_it() {
    let mut cfg = i18n::style::GLASS_DEFAULT;
    (cfg.icon, cfg.dock) = (32, 42);
    take(&mut cfg, (1, 60), (3, 60));
    assert_eq!((cfg.icon, cfg.dock), (32, 34));
    take(&mut cfg, (3, 60), (3, 100));
    assert_eq!((cfg.icon, cfg.dock), (38, 45));
    take(&mut cfg, (3, 100), (3, 60));
    assert_eq!(cfg.icon, 28);
}
