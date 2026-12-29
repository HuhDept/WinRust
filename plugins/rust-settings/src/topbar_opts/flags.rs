//! Toggle table (`FLAGS`) and state/dispatch logic for `Op::BarFlag(id)`.

use super::*;

/// Toggle descriptors for `Op::BarFlag(id)`: `(file, inverted)`.
/// Special IDs handled explicitly: 0 (Island), 1 (IslandHud), 47 (PrtScRegion), 49/50 (ShotClip/File), 53..=57 (clock).
pub(super) const FLAGS: &[(usize, &str, bool)] = &[
    (2, "topbar-island-stats.txt", false),
    (3, "topbar-island-fullscreen.txt", false),
    (4, "topbar-side-titles.txt", false),
    (5, "topbar-fit-content.txt", false),
    (6, "topbar-no-icon-contrast.txt", true),
    (7, "topbar-no-charge-animation.txt", true),
    (8, "topbar-float-dock.txt", false),
    (9, "topbar-dock-space.txt", false),
    (10, "topbar-start-first.txt", false),
    // 11 was the never-combine toggle, now the three-way choice 35 below: topbar-never-combine.txt keeps 0/1/2.
    (12, "topbar-no-start-search.txt", false),
    (13, "topbar-no-start-pins.txt", true),
    (14, "topbar-no-search.txt", true),
    (15, "topbar-search-pill.txt", false),
    (16, "topbar-no-taskview.txt", true),
    (17, "topbar-no-store.txt", true),
    (19, "topbar-start-all-shortcuts.txt", true),
    (20, "topbar-no-discord-count.txt", true),
    (21, "topbar-keyboard.txt", false),
    (22, "topbar-no-lang.txt", true),
    (23, "topbar-no-network.txt", true),
    (24, "topbar-no-gear.txt", true),
    (25, "topbar-recycle-bin.txt", false),
    (26, "topbar-no-menu-hints.txt", true),
    (27, "topbar-widget-memory.txt", false),
    (28, "topbar-widget-gpu.txt", false),
    (107, "topbar-widget-vram.txt", false),
    (30, "topbar-compact-stats.txt", false),
    (31, "topbar-no-drag-snap.txt", true),
    (105, "topbar-win-snap.txt", false),
    (32, "topbar-own-monitor.txt", false),
    (33, "topbar-second-no-start.txt", true),
    (101, "topbar-second-no-search.txt", true),
    (34, "topbar-second-no-pins.txt", true),
    (35, "topbar-second-no-tray.txt", true),
    (36, "topbar-second-no-clock.txt", true),
    (37, "topbar-menu-click.txt", true),
    (38, "topbar-wheel-window.txt", false),
    (39, "topbar-no-kill.txt", true),
    (40, "topbar-big-alttab.txt", false),
    (41, "topbar-no-alttab-hover.txt", true),
    (43, "topbar-no-low-battery.txt", true),
    (44, "topbar-no-snip.txt", true),
    (45, "topbar-shot-lens.txt", false),
    (46, "topbar-shot-always.txt", false),
    (48, "topbar-prtsc-windows.txt", false),
    (51, "topbar-record-no-sound.txt", true),
    (58, "topbar-no-sound.txt", true),
    (59, "topbar-no-clock.txt", true),
    (78, "topbar-no-emoji.txt", true),
    (85, "topbar-no-volume-keys.txt", true),
    (100, "topbar-no-win-num.txt", true),
    (106, "topbar-no-battery-pct.txt", true),
    (79, "topbar-no-device-battery.txt", true),
    (86, "topbar-wheel-volume-icon.txt", false), (104, "topbar-wheel-brightness.txt", false),
    (87, "topbar-no-power-confirm.txt", true),
    (88, "topbar-classic-flyouts.txt", false),
    (80, "topbar-cal-clock.txt", false),
    (81, "topbar-cal-no-reminders.txt", false),
    (82, "topbar-cal-no-notifs.txt", false),
    (89, "topbar-shot-autocopy.txt", false),
    (98, "topbar-no-bar-hibernate.txt", true),
    (99, "topbar-join-copies.txt", false), // 90..=96 are the Start power buttons, 97 the tiler
    (102, "topbar-cal-jump.txt", true), (108, "topbar-no-aot-border.txt", true), // on: the months glide; accent border on always-on-top windows
    (109, "topbar-opaque-maximized.txt", false), // 1: bar turns 100% opaque while a window is maximized on its monitor (#4153)
    (110, "topbar-no-tray-line.txt", false), // 1: no hairline between the app buttons and the tray side
    (111, "topbar-record-autocopy.txt", false),
    (112, winrust_common::startmenu::IGNORE_DOUBLE_WIN_FILE, false),
];

pub(super) fn flag_state(id: u8) -> Option<bool> {
    let on = match id {
        0 => read_opt("topbar-island.txt") != 0,
        1 => island_hud_on(),
        18 => winrust_common::startmenu::load().layout == winrust_common::startmenu::StartLayout::Grid,
        47 => read_opt("topbar-prtsc-region.txt") == 1,
        49 => read_opt("topbar-shot-no-clipboard.txt") == 0,
        50 => read_opt("topbar-shot-no-file.txt") == 0,
        53 => clock_format().seconds,
        54 => clock_format().weekday,
        55 => clock_format().week,
        56 => clock_format().date_first,
        57 => clock_format().inline,
        70..=77 => return enhancements::flag(id),
        60..=69 => return editors::extra_flag_state(id),
        START_POWER_FLAG_BASE..=96 => appdata_dir().is_none_or(|d| start_power_shown_in(&d, id - START_POWER_FLAG_BASE)),
        _ => {
            let &(_, file, inv) = FLAGS.iter().find(|f| f.0 == id as usize)?;
            let v = read_opt(file);
            if inv { v == 0 } else { v != 0 }
        }
    };
    Some(on)
}

pub(crate) fn toggle_flag(id: u8) {
    match id {
        tiler::FLAG => tiler::toggle(),
        // topbar-island-quiet.txt stays as it is: 0 follows this switch, so an island switched off is silent too (#3417)
        0 => write_opt("topbar-island.txt", (read_opt("topbar-island.txt") == 0) as u32, 0),
        1 => write_opt("topbar-island-quiet.txt", if island_hud_on() { 1 } else { 2 }, 0),
        18 => { let mut p = winrust_common::startmenu::load(); p.toggle_list(); if winrust_common::startmenu::save(p) { winrust_common::startmenu::broadcast(); } }
        47 => write_opt("topbar-prtsc-region.txt", if read_opt("topbar-prtsc-region.txt") == 1 { 2 } else { 1 }, 0),
        49 => {
            let next = (read_opt("topbar-shot-no-clipboard.txt") == 0) as u32;
            write_opt("topbar-shot-no-clipboard.txt", next, 0);
            if next != 0 { write_opt("topbar-shot-no-file.txt", 0, 0); }
        }
        50 => {
            let next = (read_opt("topbar-shot-no-file.txt") == 0) as u32;
            write_opt("topbar-shot-no-file.txt", next, 0);
            if next != 0 { write_opt("topbar-shot-no-clipboard.txt", 0, 0); }
        }
        53..=57 => {
            let mut f = clock_format();
            match id {
                53 => f.seconds = !f.seconds,
                54 => f.weekday = !f.weekday,
                55 => f.week = !f.week,
                56 => f.date_first = !f.date_first,
                _ => f.inline = !f.inline,
            }
            set_clock_format(f);
        }
        70..=77 => enhancements::toggle(id),
        60..=69 => editors::extra_toggle_flag(id),
        START_POWER_FLAG_BASE..=96 => {
            if let Some(d) = appdata_dir() {
                toggle_start_power_in(&d, id - START_POWER_FLAG_BASE);
            }
            reload_topbar(0);
        }
        _ => {
            let Some(&(_, file, _)) = FLAGS.iter().find(|f| f.0 == id as usize) else { return };
            write_opt(file, (read_opt(file) == 0) as u32, 0);
        }
    }
}

pub(crate) fn flag_fn<const ID: u8>() -> Option<bool> {
    flag_state(ID)
}
