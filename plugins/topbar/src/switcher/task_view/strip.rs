//! Where the desktop tiles of Task View go, and what is under the pointer. Pure, tested.

use windows_sys::Win32::Foundation::RECT;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Hit { Desk(usize), Close(usize), New }

/// Tiles of `count` desktops and, while `more`, the New desktop tile, in one row no wider than `room`.
/// Returns the rects from (0,0) and the row's width and height.
pub(crate) fn row(count: usize, more: bool, room: i32, tw: i32, th: i32, gap: i32) -> (Vec<RECT>, i32, i32) {
    let n = (count + usize::from(more)).max(1) as i32;
    let w = tw.min(((room + gap) / n - gap).max(1));
    let h = if w < tw { (th * w / tw).max(th / 2) } else { th };
    let rects = (0..n).map(|i| { let x = i * (w + gap); RECT { left: x, top: 0, right: x + w, bottom: h } }).collect();
    (rects, n * (w + gap) - gap, h)
}

pub(crate) fn inside(r: &RECT, x: i32, y: i32) -> bool { x >= r.left && x < r.right && y >= r.top && y < r.bottom }

pub(crate) fn hit(tiles: &[RECT], count: usize, x: i32, y: i32, close: impl Fn(&RECT) -> RECT) -> Option<Hit> {
    let i = tiles.iter().position(|r| inside(r, x, y))?;
    if i >= count { return Some(Hit::New); }
    Some(if count > 1 && inside(&close(&tiles[i]), x, y) { Hit::Close(i) } else { Hit::Desk(i) })
}

/// `w` on the monitor `mon`, shrunk into `into`.
pub(crate) fn miniature(w: RECT, mon: RECT, into: RECT) -> Option<RECT> {
    let (mw, mh) = (mon.right - mon.left, mon.bottom - mon.top);
    let (iw, ih) = (into.right - into.left, into.bottom - into.top);
    if mw <= 0 || mh <= 0 || iw <= 0 || ih <= 0 { return None; }
    let fx = |v: i32| into.left + ((v - mon.left).clamp(0, mw) as i64 * iw as i64 / mw as i64) as i32;
    let fy = |v: i32| into.top + ((v - mon.top).clamp(0, mh) as i64 * ih as i64 / mh as i64) as i32;
    let r = RECT { left: fx(w.left), top: fy(w.top), right: fx(w.right), bottom: fy(w.bottom) };
    (r.right - r.left > 1 && r.bottom - r.top > 1).then_some(r)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(left: i32, top: i32, right: i32, bottom: i32) -> RECT { RECT { left, top, right, bottom } }

    #[test]
    fn tiles_shrink_to_fit_the_row() {
        let (t, w, h) = row(2, true, 1000, 160, 100, 10);
        assert_eq!((t.len(), w, h), (3, 500, 100));
        let (t, w, h) = row(9, false, 900, 160, 100, 10);
        assert_eq!(t.len(), 9);
        assert!(w <= 900 && h < 100);
    }

    #[test]
    fn hits_tell_desktops_close_boxes_and_new_apart() {
        let close = |t: &RECT| r(t.right - 20, t.top, t.right, t.top + 20);
        let (t, ..) = row(2, true, 1000, 100, 80, 10);
        assert_eq!(hit(&t, 2, 10, 50, close), Some(Hit::Desk(0)));
        assert_eq!(hit(&t, 2, 200, 5, close), Some(Hit::Close(1)));
        assert_eq!(hit(&t, 2, 230, 5, close), Some(Hit::New));
        assert_eq!(hit(&t, 2, 105, 5, close), None);
        let (one, ..) = row(1, true, 1000, 100, 80, 10);
        assert_eq!(hit(&one, 1, 95, 5, close), Some(Hit::Desk(0))); // the last desktop stays
    }

    #[test]
    fn miniatures_stay_inside_the_tile() {
        let mon = r(0, 0, 1000, 500);
        let into = r(10, 10, 110, 60);
        let m = miniature(r(0, 0, 500, 250), mon, into).unwrap();
        assert_eq!((m.left, m.top, m.right, m.bottom), (10, 10, 60, 35));
        let m = miniature(r(-100, 0, 2000, 500), mon, into).unwrap();
        assert_eq!((m.left, m.right), (10, 110));
        assert!(miniature(r(2000, 0, 3000, 500), mon, into).is_none());
    }
}
