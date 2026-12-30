//! Beside a top bar the notch is a thin line on the screen's bottom edge, as on an iPhone: it says that the dock is there,
//! and hides nothing. It needs no glass: at this height there is nothing to see through.
use super::*;
use crate::paint::frame_buffer;

const W: i32 = 132; // logical px
const LINE: i32 = 3;
const RIM: i32 = 1; // darker, so that it is seen on a white window too

/// Draws it once for each scale. true when there is a new picture.
pub(super) unsafe fn draw(key: isize) -> bool {
    let (w, line, rim) = (sc(W), sc(LINE).max(2), sc(RIM).max(1));
    let h = line + rim;
    let sig = (w as u64) << 32 | (h as u64) << 1 | 1;
    if st(key, |s| s.sig == sig && !s.dc.is_null()) {
        return false;
    }
    let screen = GetDC(null_mut());
    if screen.is_null() {
        return false;
    }
    let (dc, bits) = st(key, |s| frame_buffer(&s.outer, screen, w, h, true));
    ReleaseDC(null_mut(), screen);
    if bits.is_null() {
        return false;
    }
    let px = std::slice::from_raw_parts_mut(bits, (w * h) as usize);
    for y in 0..h {
        for x in 0..w {
            px[(y * w + x) as usize] = pixel((x as f32 + 0.5, y as f32 + 0.5), (w as f32, line as f32), rim as f32);
        }
    }
    st(key, |s| (s.dc, s.bits, s.w, s.h, s.sig, s.fade) = (dc, bits, w, h, sig, None));
    true
}

/// The premultiplied colour at (x, y): the light line with round ends within its dark rim, which the screen's edge cuts.
fn pixel((x, y): (f32, f32), (w, line): (f32, f32), rim: f32) -> u32 {
    let mid = rim + line / 2.0;
    let r = mid; // the rim's own radius: the line lies in the middle of it
    let (dx, dy) = (x - x.clamp(r, w - r), y - mid);
    let off = (dx * dx + dy * dy).sqrt();
    let light = (line / 2.0 - off + 0.5).clamp(0.0, 1.0) * 0.72;
    let dark = (r - off + 0.5).clamp(0.0, 1.0) * 0.30;
    let a = light + dark * (1.0 - light);
    let c = (light * 255.0) as u32; // white over black
    ((a * 255.0) as u32) << 24 | c << 16 | c << 8 | c
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_thin_and_light_with_round_ends() {
        let at = |x: f32, y: f32| pixel((x, y), (132.0, 3.0), 1.0);
        let alpha = |c: u32| c >> 24;
        const { assert!(LINE + RIM <= 4) };
        assert!(alpha(at(66.0, 2.5)) > 150 && alpha(at(66.0, 2.5)) < 255); // seen through a little
        assert_eq!(at(66.0, 0.5) & 0xff, 0); // the rim is dark
        assert!(alpha(at(66.0, 0.5)) > 0);
        assert!(alpha(at(0.2, 0.2)) < alpha(at(66.0, 0.5))); // a round corner
        for x in 0..132 {
            let c = at(x as f32 + 0.5, 2.5);
            assert!((c & 0xff) <= alpha(c)); // premultiplied
        }
    }
}
