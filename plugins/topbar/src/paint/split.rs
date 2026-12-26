//! The floating dock in two pieces: the buttons in the middle, the tray and the clock on their own at the right end
//! (the lower end of a side bar).
//!
//! It is still one window, as long as the screen's edge. What is outside the two pieces is fully clear in the picture, so
//! clicks there go to the windows below.

use super::*;

thread_local! {
    static PIECES: Cell<[(i32, i32); 2]> = const { Cell::new([(0, 0); 2]) }; // left and right of each, from the last full frame
}

/// The pieces for a row of buttons `row` and a tray side from `tray` to `end`. A row that comes too near the tray
/// makes one piece of both.
pub(crate) fn pieces(row: (i32, i32), tray: i32, end: i32, pad: i32, apart: i32) -> [(i32, i32); 2] {
    let (a, b) = ((row.0 - pad, row.1 + pad), (tray - pad, end));
    if a.1 + apart > b.0 { [(a.0.min(b.0), b.1), (0, 0)] } else { [a, b] }
}

/// Left and right end of everything in the button row.
pub(crate) fn row(l: &Layout) -> (i32, i32) {
    let n = primary_n() as i32;
    let sl = i18n::style::start_left();
    let mut left = l.x0;
    let mut right = l.x0 + ((n + l.lead - i32::from(sl)) * (l.bw + l.gap) - l.gap).max(0);
    if let (Some(x), Some(w)) = (l.btn_x.last(), l.btn_w.last()) {
        right = x + w;
    }
    if n > 0 {
        left = left.min(l.start_x);
        right = right.max(l.start_x + l.btn_width(0));
    }
    if gear_on_bar() {
        left = left.min(l.gear_x);
    }
    (left, right)
}

/// Works out the pieces for this frame.
pub(super) fn measure(l: &Layout, w: i32) {
    PIECES.set(pieces(row(l), l.apps.0, w, sc(6), sc(8)));
}

/// The client x `x` is over one of the pieces.
pub(crate) fn over(left: i32, right: i32) -> bool {
    PIECES.get().iter().any(|p| left < p.1 && right > p.0)
}

/// How much of the pixel at `x, y` is inside a rounded piece, and how much of it is its one pixel wide edge.
fn cover(x: i32, y: i32, (l, r): (i32, i32), h: i32, rad: f32) -> (f32, f32) {
    let (hw, hh) = ((r - l) as f32 / 2.0, h as f32 / 2.0);
    let rad = rad.min(hw).min(hh);
    let qx = (x as f32 + 0.5 - l as f32 - hw).abs() - hw + rad;
    let qy = (y as f32 + 0.5 - hh).abs() - hh + rad;
    let d = qx.max(0.0).hypot(qy.max(0.0)) + qx.max(qy).min(0.0) - rad; // distance to the outline, negative inside
    ((0.5 - d).clamp(0.0, 1.0), (d + 1.5).clamp(0.0, 1.0))
}

/// Cuts the pieces out of a premultiplied frame `w` pixels wide, in columns `from..to`: smooth corners, a thin edge in
/// `line` (a COLORREF), nothing outside. The pieces of a `side` bar are one above the other.
pub(crate) fn cut(px: &mut [u32], w: i32, (from, to): (i32, i32), side: bool, pieces: [(i32, i32); 2], rad: i32, line: u32) {
    let h = px.len() as i32 / w.max(1);
    let thick = if side { w } else { h };
    let line = 0xFF00_0000 | (line & 255) << 16 | (line & 0xFF00) | (line >> 16 & 255);
    for y in 0..h {
        for x in from.max(0)..to.min(w) {
            let p = &mut px[(y * w + x) as usize];
            let (x, y) = if side { (y, x) } else { (x, y) }; // along the bar and across it
            let Some(&piece) = pieces.iter().find(|c| x >= c.0 && x < c.1) else {
                *p = 0;
                continue;
            };
            let inner = y > 0 && y < thick - 1 && x >= piece.0 + rad.max(1) && x < piece.1 - rad.max(1);
            if inner {
                continue;
            }
            let (inside, edge) = cover(x, y, piece, thick, rad as f32);
            let ch = |s: u32| {
                let (a, b) = ((*p >> s & 255) as f32, (line >> s & 255) as f32);
                (((a + (b - a) * edge) * inside).round() as u32) << s
            };
            *p = ch(24) | ch(16) | ch(8) | ch(0);
        }
    }
}

/// `cut` with the pieces of the last full frame.
pub(super) fn cut_frame(px: &mut [u32], w: i32, columns: (i32, i32)) {
    cut(px, w, columns, vert(), PIECES.get(), rr(8), pal().line);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_tray_stands_apart_until_the_row_reaches_it() {
        assert_eq!(pieces((400, 600), 900, 1000, 6, 8), [(394, 606), (894, 1000)]);
        assert_eq!(pieces((400, 882), 900, 1000, 6, 8), [(394, 1000), (0, 0)]);
    }

    #[test]
    fn outside_is_clear_and_the_middle_untouched() {
        let (w, h) = (100, 20);
        let mut px = vec![0xFF10_2030u32; (w * h) as usize];
        cut(&mut px, w, (0, w), false, [(10, 50), (60, 100)], 8, 0x0033_2211);
        let at = |x: i32, y: i32| px[(y * w + x) as usize];
        assert!((0..h).all(|y| at(5, y) == 0 && at(55, y) == 0), "clicks between the pieces go through");
        assert_eq!(at(30, 10), 0xFF10_2030);
        assert_eq!(at(30, 0), 0xFF11_2233, "the edge, as a DIB pixel");
        assert_eq!((at(10, 0), at(99, 0), at(60, 19)), (0, 0, 0), "corners are round");
        assert!(px.iter().all(|p| [16, 8, 0].iter().all(|s| (p >> s & 255) <= p >> 24)), "premultiplied");
    }

    #[test]
    fn a_side_bar_is_cut_the_same_way_turned_around() {
        let (w, h) = (100, 20);
        let (mut flat, mut side) = (vec![0xFF10_2030u32; 2000], vec![0xFF10_2030u32; 2000]);
        cut(&mut flat, w, (0, w), false, [(10, 50), (60, 100)], 8, 0x0033_2211);
        cut(&mut side, h, (0, h), true, [(10, 50), (60, 100)], 8, 0x0033_2211);
        assert!((0..h).all(|y| (0..w).all(|x| flat[(y * w + x) as usize] == side[(x * h + y) as usize])));
    }

    #[test]
    fn only_the_given_columns_change() {
        let mut px = vec![0xFF10_2030u32; 100 * 20];
        cut(&mut px, 100, (40, 60), false, [(0, 0); 2], 8, 0);
        assert_eq!((px[39], px[40], px[59], px[60]), (0xFF10_2030, 0, 0, 0xFF10_2030));
    }
}
