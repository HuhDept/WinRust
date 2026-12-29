//! Which window goes where: the open tiles of each monitor laid out by `layout`.
use super::*;
use super::layout::{Cut, tile};
use std::collections::HashMap;

/// Like Hyprland, more room at the screen's edges than between the windows: half a gap goes off before tiling.
pub(super) fn margin(work: Rect, gap: i32) -> Rect {
    [work[0] + gap / 2, work[1] + gap / 2, work[2] - gap / 2, work[3] - gap / 2]
}

/// A window to lay out.
pub(super) struct Tile {
    pub w: HWND,
    pub min: [i32; 2],
    /// The width of its column in the scrolling layout, in thousandths.
    pub share: i32,
    pub column: u32,
    /// Its part of the column's height.
    pub part: i32,
    pub focused: u64,
}

/// A monitor and its windows, in the order of the tiles.
pub(super) struct Area {
    pub screen: Rect,
    /// The work area without `margin`.
    pub work: Rect,
    pub gap: i32,
    pub wins: Vec<Tile>,
}

/// The tiled windows of `open`, monitor by monitor. Maximized ones are left out.
pub(super) unsafe fn areas(state: &State, open: &[HWND]) -> Vec<Area> {
    let mut monitors: HashMap<Rect, Area> = HashMap::new();
    for win in &state.order {
        if !open.contains(&win.w) || !tileable(win.w) || IsZoomed(win.w) != 0 {
            continue;
        }
        // the position of a column out of view does not tell which monitor it belongs to
        let on = match win.home {
            Some(home) if strip::scrolling(state) || off_screen(win.w) => monitor_at(home),
            _ => monitor(win.w),
        };
        let Some((screen, work, dpi)) = on else { continue };
        let gap = state.gap * dpi / 96;
        monitors.entry(screen).or_insert_with(|| Area { screen, work: margin(work, gap), gap, wins: Vec::new() })
            .wins.push(Tile { w: win.w, min: win.min, share: win.share, column: win.column, part: win.part, focused: win.focused });
    }
    monitors.into_values().collect()
}

/// The windows laid out on the same monitor as `w`, in the order of the tiles; empty when `w` is not one of them.
pub(super) unsafe fn row(state: &State, open: &[HWND], w: HWND) -> Vec<HWND> {
    areas(state, open).into_iter().map(|a| a.wins.iter().map(|t| t.w).collect::<Vec<_>>()).find(|r| r.contains(&w)).unwrap_or_default()
}

/// Where every tiled window of `open` belongs now, monitor by monitor. Maximized ones are left out.
pub(super) unsafe fn targets(state: &State, open: &[HWND]) -> Vec<(HWND, Rect)> {
    places_and_cuts(state, open, &mut Vec::new())
}

/// As `targets`, also telling where each split ran.
pub(super) unsafe fn places_and_cuts(state: &State, open: &[HWND], cuts: &mut Vec<Cut>) -> Vec<(HWND, Rect)> {
    areas(state, open).into_iter().flat_map(|area| {
        let places = if strip::scrolling(state) {
            strip::lay(state, &area)
        } else {
            let min: Vec<[i32; 2]> = area.wins.iter().map(|t| t.min).collect();
            tile(state.mode, area.work, &min, area.gap, state.ratio, &state.shares, cuts)
        };
        area.wins.into_iter().map(|t| t.w).zip(places)
    }).collect()
}
