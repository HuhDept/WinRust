//! The strip the bar reserves on a monitor: pure geometry, kept apart from the Win32 code so it also compiles and
//! tests on the host (`rustc --test plugins/topbar/src/workarea.rs`).

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Edge {
    Bottom,
    Top,
    Left,
    Right,
}

/// The bar's rectangle on a monitor.
pub(crate) fn bar_rect([l, t, r, b]: [i32; 4], h: i32, edge: Edge) -> [i32; 4] {
    match edge {
        Edge::Bottom => [l, b - h, r, b],
        Edge::Top => [l, t, r, t + h],
        Edge::Left => [l, t, l + h, b],
        Edge::Right => [r - h, t, r, b],
    }
}

/// How much of the screen edge a bar of thickness `h` standing `gap` above it takes: nothing when windows may reach under it.
pub(crate) fn strip(h: i32, gap: i32, over_windows: bool) -> i32 {
    if over_windows { 0 } else { h + gap }
}

/// What stays for maximized windows when the bar takes `strip` pixels.
pub(crate) fn work([l, t, r, b]: [i32; 4], strip: i32, edge: Edge) -> [i32; 4] {
    match edge {
        Edge::Bottom => [l, t, r, b - strip],
        Edge::Top => [l, t + strip, r, b],
        Edge::Left => [l + strip, t, r, b],
        Edge::Right => [l, t, r - strip, b],
    }
}

/// True when a monitor's work area is not what the bar reserves: its strip was lost (a fullscreen app or a display
/// change can reset it).
pub(crate) fn work_area_lost(monitor: [i32; 4], work_area: [i32; 4], strip: i32, edge: Edge) -> bool {
    work_area != work(monitor, strip, edge)
}

/// True when the bar has to place itself again: the main bar monitor's reserved area changed, or another monitor lost
/// its strip. `primary` is (reserved, current) on the main bar's monitor, `None` when it could not be read.
/// Each entry in `others` is (monitor, current work area, reserved thickness for that monitor's DPI, its bar's edge).
pub(crate) fn drifted(primary: Option<([i32; 4], [i32; 4])>, others: &[([i32; 4], [i32; 4], i32, Edge)]) -> bool {
    primary.is_some_and(|(want, now)| want != now) || others.iter().any(|&(monitor, work_area, strip, edge)| work_area_lost(monitor, work_area, strip, edge))
}

/// A monitor with no WinRust bar and no visible Explorer taskbar: nothing reserves a strip there, so its work area must
/// be the whole monitor. A stale smaller area (left by a display change, a fullscreen app or another shell session) would
/// shrink its maximized windows. `barred` and `taskbars` hold the monitor rectangles that have a bar or a taskbar.
pub(crate) fn free_monitor(monitor: [i32; 4], barred: &[[i32; 4]], taskbars: &[[i32; 4]]) -> bool {
    !barred.contains(&monitor) && !taskbars.contains(&monitor)
}

#[cfg(test)]
mod tests {
    use super::*;

    const MAIN: [i32; 4] = [0, 0, 1920, 1200];
    const SIDE: [i32; 4] = [1920, 0, 3840, 1280];

    #[test]
    fn bar_and_work_follow_the_edge() {
        assert_eq!(bar_rect(MAIN, 40, Edge::Top), [0, 0, 1920, 40]);
        assert_eq!(work(MAIN, 40, Edge::Top), [0, 40, 1920, 1200]);
        assert_eq!(bar_rect(SIDE, 40, Edge::Bottom), [1920, 1240, 3840, 1280]);
        assert_eq!(work(SIDE, 40, Edge::Bottom), [1920, 0, 3840, 1240]);
        assert_eq!(bar_rect(MAIN, 40, Edge::Left), [0, 0, 40, 1200]);
        assert_eq!(work(MAIN, 40, Edge::Left), [40, 0, 1920, 1200]);
        assert_eq!(bar_rect(MAIN, 40, Edge::Right), [1880, 0, 1920, 1200]);
        assert_eq!(work(MAIN, 40, Edge::Right), [0, 0, 1880, 1200]);
    }

    #[test]
    fn a_dock_that_keeps_its_space_leaves_windows_above_its_gap() {
        assert_eq!(work(MAIN, strip(40, 8, false), Edge::Bottom), [0, 0, 1920, 1152]);
        assert_eq!(work(MAIN, strip(40, 8, true), Edge::Bottom), MAIN); // floating over the windows
        assert_eq!(strip(40, 0, false), 40); // a plain bar
    }

    #[test]
    fn nothing_drifts_when_every_monitor_keeps_its_strip() {
        let primary = Some(([0, 40, 1920, 1200], [0, 40, 1920, 1200]));
        let others = [(SIDE, [1920, 40, 3840, 1280], 40, Edge::Top)];
        assert!(!drifted(primary, &others));
    }

    #[test]
    fn a_lost_strip_on_another_monitor_still_counts() {
        // the primary is exactly as reserved; the second monitor maximizes under the bar again (#601)
        let primary = Some(([0, 40, 1920, 1200], [0, 40, 1920, 1200]));
        let others = [(SIDE, [1920, 0, 3840, 1280], 40, Edge::Top)];
        assert!(drifted(primary, &others));
    }

    #[test]
    fn a_bottom_bar_reserves_the_bottom_of_each_monitor() {
        // the second monitor's strip is gone: its work area is the whole monitor again
        let others = [(SIDE, [1920, 0, 3840, 1280], 40, Edge::Bottom)];
        assert!(drifted(None, &others));
        assert!(!drifted(None, &[(SIDE, [1920, 0, 3840, 1240], 40, Edge::Bottom)]));
    }

    #[test]
    fn a_side_bar_reserves_its_own_monitor_side() {
        let others = [(SIDE, [1920, 0, 3840, 1280], 40, Edge::Left)];
        assert!(drifted(None, &others));
        assert!(!drifted(None, &[(SIDE, [1960, 0, 3840, 1280], 40, Edge::Left)]));
        assert!(!drifted(None, &[(SIDE, [1920, 0, 3800, 1280], 40, Edge::Right)]));
    }

    #[test]
    fn auto_hide_reserves_nothing() {
        let others = [(SIDE, [1920, 0, 3840, 1280], 0, Edge::Top)];
        assert!(!drifted(None, &others));
    }

    #[test]
    fn mixed_dpi_monitors_check_their_own_strip_height() {
        let primary = Some(([0, 0, 1920, 1140], [0, 0, 1920, 1140]));
        let others = [(SIDE, [1920, 0, 3840, 1210], 70, Edge::Bottom)];
        assert!(!drifted(primary, &others));
        assert!(drifted(primary, &[(SIDE, [1920, 0, 3840, 1240], 70, Edge::Bottom)]));
    }

    #[test]
    fn monitors_without_a_bar_or_taskbar_are_free() {
        let primary = [0, 0, 3440, 1440];
        let second = [718, -1080, 2638, 0];
        // bar on the second monitor, primary only: the primary has no bar and no taskbar
        assert!(free_monitor(primary, &[second], &[]));
        // Explorer's own taskbar on the primary reserves its area: leave that monitor to Explorer
        assert!(!free_monitor(primary, &[second], &[primary]));
        // the bar's own monitor is never free
        assert!(!free_monitor(second, &[second], &[]));
    }

    #[test]
    fn a_stale_area_on_a_monitor_without_a_bar_counts_as_drift() {
        // main bar on the second monitor; the primary has no bar and no taskbar, so it must keep its whole area
        let main = Some(([718, -1080, 2638, -48], [718, -1080, 2638, -48]));
        assert!(!drifted(main, &[([0, 0, 3440, 1440], [0, 0, 3440, 1440], 0, Edge::Bottom)]));
        assert!(drifted(main, &[([0, 0, 3440, 1440], [0, 0, 1920, 1080], 0, Edge::Bottom)]));
    }
}
