//! Where the quick settings tiles are when they look like Windows 11's (`Opt::QuickWin11`): a button with its name under it.
//! Three of them and the two gaps are as wide as the cards below, like the usual tiles.
use super::*;

const W: i32 = 100;
const BUTTON_H: i32 = 48;
const SPLIT: i32 = 64; // where the arrow part of a button with a list begins
const H: i32 = BUTTON_H + 38; // two lines of the name

pub(in crate::fly) fn on() -> bool {
    crate::opt(crate::Opt::QuickWin11) != 0 && !crate::mac()
}

/// A tile's width and height, and the steps from one to the next, in the look that is on.
pub(in crate::fly) fn grid() -> (i32, i32, i32, i32) {
    if on() { (W, H, W + 14, H + 10) } else { (TILE_W, TILE_H, TILE_DX, TILE_DY) }
}

pub(in crate::fly) fn button(l: i32, t: i32) -> RECT { r(l, t, l + W, t + BUTTON_H) }
/// The icon's part of the button: all of it without an arrow.
pub(in crate::fly) fn icon(l: i32, t: i32, arrow: bool) -> RECT { r(l, t, l + if arrow { SPLIT } else { W }, t + BUTTON_H) }
pub(in crate::fly) fn more(l: i32, t: i32) -> RECT { r(l + SPLIT, t, l + W, t + BUTTON_H) }
pub(in crate::fly) fn vpn_quit(l: i32, t: i32) -> RECT { r(l + SPLIT - 21, t + 1, l + SPLIT - 1, t + 21) }
/// The name, a little wider than the button.
pub(in crate::fly) fn name(l: i32, t: i32) -> RECT { r(l - 5, t + BUTTON_H + 4, l + W + 5, t + H) }

#[cfg(test)]
#[test]
fn the_tiles_fit_their_grid_and_their_parts_do_not_overlap() {
    let (usual, win11) = (3 * TILE_DX - 8, 3 * (W + 14) - 14);
    assert_eq!(usual, win11, "as wide as the cards below");
    let (b, i, m, q, n) = (button(16, 16), icon(16, 16, true), more(16, 16), vpn_quit(16, 16), name(16, 16));
    assert!(i.right == m.left && m.right == b.right && q.right <= m.left && q.bottom <= b.bottom && n.top >= b.bottom);
    assert!(name(16 + W + 14, 16).left >= n.right, "the names of two neighbours");
}
