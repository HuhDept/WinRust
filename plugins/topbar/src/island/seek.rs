//! The Dynamic Island's media timeline drag: press on the track, follow the pointer, commit on release.

use super::*;

/// The part of the track (0..1) at `x` for a track spanning `l..r`.
pub(super) fn part_at(x: i32, l: i32, r: i32) -> f32 {
    ((x - l).max(0) as f32 / (r - l).max(1) as f32).clamp(0.0, 1.0)
}

/// The part of the track (0..1) under window x while the timeline is dragged.
unsafe fn seek_part(x: i32) -> f32 {
    let (l, r) = ST.with_borrow(|s| (s.seek_rect.left, s.seek_rect.right));
    part_at(x, l, r)
}

/// Updates the drawn position while the timeline is dragged; `commit` sends the final position to the player.
unsafe fn seek_pointer(h: HWND, x: i32, commit: bool) {
    let part = seek_part(x);
    if commit { crate::quick::seek(part); } else { crate::quick::seek_preview(part); }
    ST.with_borrow_mut(|s| { s.dirty = true; s.moved = now(); });
    InvalidateRect(h, null(), 0);
}

/// Starts a drag on the timeline `r` at client x: the position follows the pointer and the capture keeps the mouse
/// messages coming even when the pointer leaves the island.
pub(super) unsafe fn begin(h: HWND, x: i32, r: RECT) {
    crate::quick::seek_preview(((x - r.left) as f32 / (r.right - r.left).max(1) as f32).clamp(0.0, 1.0));
    ST.with_borrow_mut(|s| { s.seek_drag = true; s.seek_rect = r; s.dirty = true; });
    if GetCapture() != h { SetCapture(h); }
}

/// Mouse move / release / capture loss while the timeline is dragged; true when the message was consumed.
pub(super) unsafe fn message(h: HWND, msg: u32, lp: LPARAM) -> bool {
    if !ST.with_borrow(|s| s.seek_drag) { return false; }
    match msg {
        WM_MOUSEMOVE => seek_pointer(h, (lp & 0xFFFF) as i16 as i32, false),
        WM_LBUTTONUP => {
            seek_pointer(h, (lp & 0xFFFF) as i16 as i32, true);
            ST.with_borrow_mut(|s| s.seek_drag = false);
            if GetCapture() == h { ReleaseCapture(); }
        }
        WM_CAPTURECHANGED => {
            crate::quick::set_seeking(false);
            ST.with_borrow_mut(|s| s.seek_drag = false);
        }
        _ => return false,
    }
    true
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn seek_part_clamps_to_the_track() {
        assert_eq!(part_at(-50, 100, 300), 0.0);
        assert_eq!(part_at(100, 100, 300), 0.0);
        assert_eq!(part_at(200, 100, 300), 0.5);
        assert_eq!(part_at(250, 100, 300), 0.75);
        assert_eq!(part_at(300, 100, 300), 1.0);
        assert_eq!(part_at(999, 100, 300), 1.0);
        assert_eq!(part_at(5, 10, 10), 0.0); // empty track: left edge, no NaN
    }
}
