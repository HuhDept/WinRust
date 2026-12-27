//! The drop of glass (`winrust_common::drop`) on the frame of glass being painted.

use super::*;
use winrust_common::drop::{self, Look};

/// A drop at `at` (left, top, width, height in px), as much of it as `here` says. `gives`: a press on it squeezes it.
/// False when `dc` is no frame of glass.
pub(crate) unsafe fn lay_drop(dc: HDC, at: [f32; 4], look: &Look, here: f32, gives: bool) -> bool {
    let (fdc, bits, fw, fh) = tilt_fill::framed();
    if fdc != dc as isize || bits.is_null() {
        return false;
    }
    let at = if gives { press::squeeze(at, (fw, fh), crate::SCALE.get()) } else { at };
    if here >= 1.0 { live::note_lens(live::Lens::Drop(at, *look)); }
    GdiFlush();
    drop::draw(std::slice::from_raw_parts_mut(bits, (fw * fh) as usize), (fw, fh), at, look, here, None);
    true
}
