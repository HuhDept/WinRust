//! rust-settings: a pane of frosted glass over the page, for an open list: it frosts what is painted under it.

use super::*;

/// The pane at `r` with corners of diameter `d` on the picture `px`, `w` px wide.
pub(crate) unsafe fn pane(mem: HDC, r: RECT, d: i32, t: &Theme, dpi: i32) {
    unsafe {
        let mut s: DIBSECTION = std::mem::zeroed();
        let n = GetObjectW(GetCurrentObject(mem, OBJ_BITMAP as u32), size_of::<DIBSECTION>() as i32, &mut s as *mut _ as _);
        if n != size_of::<DIBSECTION>() as i32 || s.dsBm.bmBits.is_null() || s.dsBm.bmBitsPixel != 32 { return; }
        GdiFlush();
        let (w, h) = (s.dsBm.bmWidth, s.dsBm.bmHeight);
        let px = std::slice::from_raw_parts_mut(s.dsBm.bmBits as *mut u32, (w * h) as usize);
        let c = room(r, (w, h), dpi);
        let key = ([r.left, r.top, r.right, r.bottom, d, dpi], t.light, t.card);
        thread_local! { static MADE: RefCell<winrust_common::drop::Memo> = RefCell::default(); }
        MADE.with_borrow_mut(|m| m.draw(px, w, [c.left, c.top, c.right, c.bottom], key, |px| lay_on(px, (w, h), r, d, t, dpi)));
    }
}

/// What the pane at `r` looks at and changes of a picture this size.
fn room(r: RECT, (w, h): (i32, i32), dpi: i32) -> RECT {
    let m = 40 * dpi / 96; // as far as its edge bends
    RECT { left: (r.left - m).max(0), top: (r.top - m).max(0), right: (r.right + m).min(w), bottom: (r.bottom + m).min(h) }
}

fn lay_on(px: &mut [u32], (w, h): (i32, i32), r: RECT, d: i32, t: &Theme, dpi: i32) {
    let c = room(r, (w, h), dpi);
    if c.right <= c.left || c.bottom <= c.top { return; }
    let (cw, ch) = ((c.right - c.left) as usize, (c.bottom - c.top) as usize);
    let clear: Vec<u32> = (c.top..c.bottom).flat_map(|y| &px[(y * w + c.left) as usize..(y * w + c.right) as usize]).copied().collect();
    let frost = frost(&clear, cw, ch, (7 * dpi / 96).max(1) as usize, t);
    let own = RECT { left: r.left - c.left, top: r.top - c.top, right: r.right - c.left, bottom: r.bottom - c.top };
    let mut soft: Vec<[u32; 3]> = clear.iter().map(|&p| split(p)).collect();
    blur(&mut soft, cw, ch, (3 * dpi / 96).max(1) as usize); // names bent at the edge would look like dirt
    let clear: Vec<u32> = soft.iter().map(|p| p[0] << 16 | p[1] << 8 | p[2]).collect();
    let film = if t.light { (0.10, 0.22) } else { (0.02, 0.06) };
    let glass = lens::glass(&lens::Under { clear: &clear, frost: &frost, w: cw, h: ch }, own, d, film, t.light, dpi);
    let room = lens::room(dpi);
    lens::lay(px, w as usize, &glass, (r.right - r.left + 2 * room) as usize, (r.left - room, r.top - room));
}

/// `px` at half its size, blurred, and drawn to the colour of the cards: names on it can be read whatever lies under it.
fn frost(px: &[u32], w: usize, h: usize, by: usize, t: &Theme) -> Vec<u32> {
    let (fw, fh) = (w.div_ceil(2), h.div_ceil(2));
    let mut a: Vec<[u32; 3]> = (0..fw * fh).map(|i| split(px[(i / fw * 2) * w + i % fw * 2])).collect();
    blur(&mut a, fw, fh, by);
    let card = [t.card & 255, t.card >> 8 & 255, t.card >> 16 & 255];
    a.iter().map(|p| (0..3).fold(0, |o, c| (o << 8) | ((p[c] * 36 + card[c] * 64) / 100))).collect()
}

fn split(p: u32) -> [u32; 3] { [p >> 16 & 255, p >> 8 & 255, p & 255] }

fn blur(a: &mut [[u32; 3]], fw: usize, fh: usize, by: usize) {
    for _ in 0..2 {
        for across in [true, false] {
            let (lines, len, step, next) = if across { (fh, fw, 1, fw) } else { (fw, fh, fw, 1) };
            let mut line = vec![[0u32; 3]; len];
            for l in 0..lines {
                for (i, v) in line.iter_mut().enumerate() { *v = a[l * next + i * step]; }
                let n = (2 * by + 1) as u32;
                let get = |i: isize| line[i.clamp(0, len as isize - 1) as usize];
                let mut sum = [0u32; 3];
                for i in -(by as isize)..=by as isize { let v = get(i); (0..3).for_each(|c| sum[c] += v[c]); }
                for i in 0..len {
                    a[l * next + i * step] = sum.map(|s| s / n);
                    let (out, come) = (get(i as isize - by as isize), get(i as isize + by as isize + 1));
                    (0..3).for_each(|c| sum[c] = sum[c] + come[c] - out[c]);
                }
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stripes_under_a_pane_are_frosted_and_the_rest_stays() {
        let (w, h) = (400, 300);
        let stripes: Vec<u32> = (0..w * h).map(|i| if i % w / 6 % 2 == 0 { 0xFF_FFFF } else { 0 }).collect();
        for dpi in [96, 144] {
            let mut px = stripes.clone();
            let t = Theme { light: false, ..theme() };
            lay_on(&mut px, (w, h), RECT { left: 100, top: 80, right: 300, bottom: 220 }, 24, &t, dpi);
            let row: Vec<u32> = (170..230).map(|x| px[(150 * w + x) as usize] & 255).collect();
            assert!(row.iter().max().unwrap() - row.iter().min().unwrap() < 14, "{row:?}");
            assert_eq!(px[..(40 * w) as usize], stripes[..(40 * w) as usize]);
            lay_on(&mut px, (w, h), RECT { left: 350, top: -40, right: 520, bottom: 60 }, 24, &t, dpi); // over the edge
        }
    }
}
