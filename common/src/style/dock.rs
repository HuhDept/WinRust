//! The floating dock in any theme: whether the bar is one, its width, its distance from the edge and its corners.
//! Kept in shared files so the bar's own settings and WinRust Settings change it live (re-read once a second).
use super::{CachedU8, Flag};
use std::io;

static FLOATING_DOCK: Flag = Flag::new("dock.txt");

/// The bar as a floating dock in any theme: a pill in the middle of the bottom edge (the Capsule and Oxid themes are one already).
pub fn floating_dock() -> bool {
    FLOATING_DOCK.get(|| false)
}

pub fn try_set_floating_dock(on: bool) -> io::Result<()> {
    FLOATING_DOCK.set(on)
}

static DOCK_WIDTH: CachedU8 = CachedU8::new("dock-width.txt", 0);

pub(super) fn valid_dock_width(v: u8) -> Option<u8> {
    (30..=100).contains(&v).then_some(v).filter(|v| v % 5 == 0)
}

/// The dock's width in percent of the screen, 0 (the default) when it fits its icons. It never gets narrower than its
/// buttons need.
pub fn dock_width() -> u8 {
    DOCK_WIDTH.get(|s| s.and_then(|s| s.trim().parse::<u8>().ok()).and_then(valid_dock_width).unwrap_or(0))
}

pub fn try_set_dock_width(v: u8) -> io::Result<()> {
    let v = valid_dock_width(v).unwrap_or(0);
    DOCK_WIDTH.set(v, &v.to_string())
}

static DOCK_GAP: CachedU8 = CachedU8::new("dock-gap.txt", 0);

/// The dock's distance from the screen edge: 0 normal (8 px), 1 none, 2 small (4 px), 3 large (16 px).
pub fn dock_gap() -> u8 {
    DOCK_GAP.get(|s| s.and_then(|s| s.trim().parse::<u8>().ok()).filter(|v| *v <= 3).unwrap_or(0))
}

pub fn try_set_dock_gap(v: u8) -> io::Result<()> {
    let v = v.min(3);
    DOCK_GAP.set(v, &v.to_string())
}

static DOCK_CORNERS: CachedU8 = CachedU8::new("dock-corners.txt", 0);

/// The dock's corners: 0 as the theme has them, 1 rounded, 2 square.
pub fn dock_corners() -> u8 {
    DOCK_CORNERS.get(|s| s.and_then(|s| s.trim().parse::<u8>().ok()).filter(|v| *v <= 2).unwrap_or(0))
}

pub fn try_set_dock_corners(v: u8) -> io::Result<()> {
    let v = v.min(2);
    DOCK_CORNERS.set(v, &v.to_string())
}

#[cfg(test)]
mod tests {
    use super::valid_dock_width;

    #[test]
    fn a_dock_width_is_30_to_100_in_steps_of_5() {
        assert_eq!(valid_dock_width(30), Some(30));
        assert_eq!(valid_dock_width(100), Some(100));
        assert_eq!(valid_dock_width(65), Some(65));
        assert_eq!(valid_dock_width(25), None);
        assert_eq!(valid_dock_width(62), None);
        assert_eq!(valid_dock_width(105), None);
    }
}
