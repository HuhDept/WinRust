//! topbar: an app icon at the whole-pixel size it is drawn at, made in one step from its largest picture and kept: a
//! picture scaled twice, or drawn between two pixels, is blurred.
use super::*;
use windows_sys::Win32::Graphics::GdiPlus::{GdipGetImageGraphicsContext, GdipGetImageHeight, GdipGetImageWidth};

const LARGE: i32 = 256; // the largest picture icons carry
const SMALL: i32 = 48; // the one nearly every program has
const KEPT: usize = 600; // about 6 MB at 50 px

type Made = HashMap<(isize, i32), (usize, Vec<u8>)>; // the icon and the size -> GDI+ bitmap and its pixels
thread_local! { static MADE: RefCell<Made> = RefCell::new(HashMap::new()); }

/// The icon of `path` for the dock: its largest picture, unless that is only a small one in the middle of an empty square.
pub(crate) unsafe fn dock_icon(path: &str) -> HICON {
    let large = item_icon(path, LARGE);
    if large.is_null() {
        return large;
    }
    let small = item_icon(path, SMALL);
    let fills = |ic| load_bitmap(ic).map_or(0.0, |(b, px)| {
        let mut w = 0;
        GdipGetImageWidth(b as *mut GpImage, &mut w);
        GdipDisposeImage(b as *mut GpImage);
        extent(&px, w as usize)
    });
    let (keep, drop) = if small.is_null() || large_is_real(fills(large), fills(small)) { (large, small) } else { (small, large) };
    if !drop.is_null() && drop != keep {
        DestroyIcon(drop);
    }
    keep
}

/// Whether the large picture fills its square about as well as the small one does.
fn large_is_real(large: f32, small: f32) -> bool {
    large >= small * 0.8
}

/// How much of its square a picture `w` px wide fills (BGRA): the longer side of what is visible, 0..1.
fn extent(px: &[u8], w: usize) -> f32 {
    let (mut l, mut t, mut r, mut b) = (usize::MAX, usize::MAX, 0, 0);
    for (i, _) in px.chunks_exact(4).enumerate().filter(|(_, p)| p[3] > 16) {
        let (x, y) = (i % w, i / w);
        (l, t, r, b) = (l.min(x), t.min(y), r.max(x + 1), b.max(y + 1));
    }
    if r == 0 { 0.0 } else { (r - l).max(b - t) as f32 / w.max(px.len() / 4 / w) as f32 }
}

/// Drops the pictures made of one icon.
pub(super) unsafe fn forget_one(ic: HICON) {
    MADE.with_borrow_mut(|m| m.retain(|k, b| {
        if k.0 == ic as isize { GdipDisposeImage(b.0 as *mut GpImage); }
        k.0 != ic as isize
    }));
}

/// `src` at `s` px, None when it is not larger than that (or `s` is not a whole size): it is drawn as it is then.
pub(super) unsafe fn at(ic: HICON, src: *mut GpBitmap, s: f32) -> Option<*mut GpBitmap> {
    let n = s.round() as i32;
    let (mut w, mut h) = (0u32, 0u32);
    GdipGetImageWidth(src as *mut GpImage, &mut w);
    GdipGetImageHeight(src as *mut GpImage, &mut h);
    if (s - n as f32).abs() > 0.01 || n < 1 || w as i32 <= n || w != h {
        return None;
    }
    if let Some(b) = MADE.with_borrow(|m| m.get(&(ic as isize, n)).map(|b| b.0)) {
        return Some(b as *mut GpBitmap);
    }
    let mut px = vec![0u8; (n * n * 4) as usize];
    let (mut b, mut g): (*mut GpBitmap, *mut GpGraphics) = (null_mut(), null_mut());
    if GdipCreateBitmapFromScan0(n, n, n * 4, zoom::PARGB, px.as_mut_ptr(), &mut b) != 0 || b.is_null() {
        return None;
    }
    if GdipGetImageGraphicsContext(b as *mut GpImage, &mut g) != 0 || g.is_null() {
        GdipDisposeImage(b as *mut GpImage);
        return None;
    }
    smooth(g);
    GdipDrawImageRectRect(g, src as *mut GpImage, 0.0, 0.0, s, s, 0.0, 0.0, w as f32, h as f32, UnitPixel, null_mut(), 0, null_mut());
    GdipDeleteGraphics(g);
    MADE.with_borrow_mut(|m| {
        if m.len() >= KEPT {
            clear(m);
        }
        m.insert((ic as isize, n), (b as usize, px));
    });
    Some(b)
}

unsafe fn clear(m: &mut Made) {
    for (b, _) in m.values() {
        GdipDisposeImage(*b as *mut GpImage);
    }
    m.clear();
}

pub(super) unsafe fn forget() {
    MADE.with_borrow_mut(|m| clear(m));
}

#[cfg(test)]
mod tests {
    use super::*;

    fn square(w: usize, from: usize, to: usize) -> Vec<u8> {
        (0..w * w).flat_map(|i| [0, 0, 0, if (from..to).contains(&(i % w)) && (from..to).contains(&(i / w)) { 255 } else { 0 }]).collect()
    }

    #[test]
    fn a_small_picture_in_an_empty_square_is_not_a_large_one() {
        assert_eq!(extent(&square(32, 0, 32), 32), 1.0);
        assert_eq!(extent(&square(256, 104, 152), 256), 48.0 / 256.0);
        assert_eq!(extent(&square(16, 0, 0), 16), 0.0);
        assert!(!large_is_real(48.0 / 256.0, 1.0)); // the small one, padded
        assert!(large_is_real(0.86, 0.9)); // the same air around both
    }
}
