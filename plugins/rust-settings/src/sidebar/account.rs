//! The signed-in account at the bottom of the sidebar: photo, name and e-mail, flat like Windows Settings.
//! Clicking it still opens About (`Nav::User`).

use super::*;
use windows_sys::Win32::Graphics::GdiPlus::{GpGraphics, GpImage};

/// The account tile inside the footer. Wide as the nav rows, 66 px tall with room for a 50 px photo and two lines.
pub(super) fn tile(ch: i32, dpi: i32) -> RECT {
    let p = |v: i32| v * dpi / 96;
    RECT { left: p(16), top: ch - p(FOOT - 10), right: p(SIDE - 16), bottom: ch - p(12) }
}

/// The round photo, inset 4 px at the left and centred vertically.
pub(super) fn avatar(r: RECT, dpi: i32) -> RECT {
    let p = |v: i32| v * dpi / 96;
    RECT { left: r.left + p(4), top: r.top + p(8), right: r.left + p(54), bottom: r.top + p(58) }
}

/// The name and e-mail lines to the right of the photo.
pub(super) fn labels(r: RECT, face: RECT, dpi: i32) -> (RECT, RECT) {
    let p = |v: i32| v * dpi / 96;
    let (left, right) = (face.right + p(11), r.right - p(4));
    let name = RECT { left, top: r.top + p(12), right, bottom: r.top + p(34) };
    let email = RECT { left, top: r.top + p(33), right, bottom: r.top + p(51) };
    (name, email)
}

/// Draws the Windows account picture into `face`, or the purple initial disc when there is none.
/// true when the picture was drawn, so no initial is needed.
pub(super) unsafe fn draw_avatar(g: *mut GpGraphics, face: RECT, round_d: i32, t: &Theme) -> bool {
    let img = unsafe { avatar_image() };
    if !img.is_null() && unsafe { draw_picture(g, face, round_d, img) } {
        return true;
    }
    let color = if t.square || t.themed { t.accent } else { rgb(132, 120, 226) };
    unsafe { glass::fill_rounded_on(g, face, color, 1.0, round_d) };
    false
}

/// The account picture, loaded once per thread. Null = the account has none or it could not be read.
unsafe fn avatar_image() -> *mut GpImage {
    use windows_sys::Win32::Graphics::GdiPlus::GdipLoadImageFromFile;
    thread_local! { static PICTURE: std::cell::Cell<Option<isize>> = const { std::cell::Cell::new(None) }; }
    if let Some(p) = PICTURE.get() {
        return p as *mut GpImage;
    }
    let mut img: *mut GpImage = null_mut();
    if let Some(path) = winrust_common::account::picture_path() {
        let w = wide(&path.to_string_lossy());
        if unsafe { GdipLoadImageFromFile(w.as_ptr(), &mut img) } != 0 {
            img = null_mut();
        }
    }
    PICTURE.set(Some(img as isize));
    img
}

/// Fills `r` with `img`, scaled and centred to cover it. `round_d > 0` clips the picture to a circle.
unsafe fn draw_picture(g: *mut GpGraphics, r: RECT, round_d: i32, img: *mut GpImage) -> bool {
    use windows_sys::Win32::Graphics::GdiPlus::*;
    let (mut iw, mut ih) = (0u32, 0u32);
    if unsafe { GdipGetImageWidth(img, &mut iw) } != 0 || unsafe { GdipGetImageHeight(img, &mut ih) } != 0 || iw == 0 || ih == 0 {
        return false;
    }
    let mut brush: *mut GpTexture = null_mut();
    if unsafe { GdipCreateTexture(img, WrapModeClamp, &mut brush) } != 0 || brush.is_null() {
        return false;
    }
    let (x, y) = (r.left as f32, r.top as f32);
    let (w, h) = ((r.right - r.left) as f32, (r.bottom - r.top) as f32);
    let k = (w / iw as f32).max(h / ih as f32);
    let ok = unsafe {
        GdipScaleTextureTransform(brush, k, k, MatrixOrderAppend);
        GdipTranslateTextureTransform(brush, x - (iw as f32 * k - w) / 2.0, y - (ih as f32 * k - h) / 2.0, MatrixOrderAppend);
        if round_d > 0 {
            GdipFillEllipse(g, brush as *mut GpBrush, x, y, w, h)
        } else {
            GdipFillRectangle(g, brush as *mut GpBrush, x, y, w, h)
        }
    } == 0;
    unsafe { GdipDeleteBrush(brush as *mut GpBrush) };
    ok
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn account_tile_and_lines_stay_inside_the_sidebar_at_every_scale() {
        for dpi in [96, 120, 144, 192, 240] {
            let p = |v: i32| v * dpi / 96;
            let ch = p(900);
            let r = tile(ch, dpi);
            assert_eq!((r.left, r.right, r.bottom), (p(16), p(SIDE - 16), ch - p(12)));
            assert_eq!(r.right - r.left, p(SIDE - 32));
            assert_eq!(r.bottom - r.top, p(66));
            let face = avatar(r, dpi);
            assert_eq!(face.right - face.left, face.bottom - face.top);
            assert!(face.left > r.left && face.right < r.right && face.top > r.top && face.bottom < r.bottom);
            let (name, email) = labels(r, face, dpi);
            assert!(name.left > face.right && name.right < r.right);
            assert!(email.left == name.left && email.right == name.right);
            assert!(email.top < email.bottom && name.bottom > name.top);
            assert!(email.bottom < r.bottom);
        }
    }
}
