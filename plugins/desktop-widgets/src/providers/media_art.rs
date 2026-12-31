//! Decodes album art bytes (JPEG/PNG/...) into a small 32-bit ARGB bitmap on a worker thread, using GDI+ and a memory
//! stream. Decoding happens only when the media provider sees a new track/art hash.

use std::ptr::null_mut;
use windows_sys::Win32::Graphics::GdiPlus::*;
use windows_sys::Win32::UI::Shell::SHCreateMemStream;

pub struct Art {
    pub w: i32,
    pub h: i32,
    /// Straight-alpha BGRA, ready for `gfx::draw_bits`.
    pub bits: Vec<u8>,
}

unsafe fn release_stream(stream: *mut core::ffi::c_void) {
    unsafe {
        let vtable = *(stream as *const *const usize);
        let release: unsafe extern "system" fn(*mut core::ffi::c_void) -> u32 = std::mem::transmute(*vtable.add(2));
        release(stream);
    }
}

/// Decodes image bytes into a thumbnail of at most `max` pixels on either side.
pub fn decode(bytes: &[u8], max: u32) -> Option<Art> {
    if bytes.is_empty() || bytes.len() > 8 * 1024 * 1024 {
        return None;
    }
    unsafe {
        let stream = SHCreateMemStream(bytes.as_ptr(), bytes.len() as u32);
        if stream.is_null() {
            return None;
        }
        let mut bmp: *mut GpBitmap = null_mut();
        let mut result: Option<Art> = None;
        if GdipCreateBitmapFromStream(stream, &mut bmp) == 0 && !bmp.is_null() {
            let mut thumb: *mut GpImage = null_mut();
            if GdipGetImageThumbnail(bmp as *mut GpImage, max, max, &mut thumb, 0, null_mut()) != 0 || thumb.is_null() {
                thumb = null_mut();
            }
            let image: *mut GpImage = if thumb.is_null() { bmp as *mut GpImage } else { thumb };
            let (mut w, mut h) = (0u32, 0u32);
            if GdipGetImageWidth(image, &mut w) == 0 && GdipGetImageHeight(image, &mut h) == 0 && w > 0 && h > 0 && w <= 512 && h <= 512 {
                let mut data: BitmapData = std::mem::zeroed();
                let rect = Rect { X: 0, Y: 0, Width: w as i32, Height: h as i32 };
                const PX_ARGB: i32 = 0x0026_200A;
                let lr = GdipBitmapLockBits(image as *mut GpBitmap, &rect, ImageLockModeRead as u32, PX_ARGB, &mut data);
                if lr == 0 && !data.Scan0.is_null() {
                    let stride = data.Stride as isize;
                    let ptr = data.Scan0 as *const u8;
                    let row_bytes = w as usize * 4;
                    let mut bits = Vec::with_capacity(row_bytes * h as usize);
                    for y in 0..h as isize {
                        let row = ptr.offset(y * stride);
                        bits.extend_from_slice(std::slice::from_raw_parts(row, row_bytes));
                    }
                    GdipBitmapUnlockBits(image as *mut GpBitmap, &mut data);
                    result = Some(Art { w: w as i32, h: h as i32, bits });
                }
            }
            if !thumb.is_null() {
                GdipDisposeImage(thumb);
            }
            GdipDisposeImage(bmp as *mut GpImage);
        }
        release_stream(stream);
        result
    }
}
