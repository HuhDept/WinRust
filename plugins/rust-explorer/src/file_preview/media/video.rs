//! libVLC's RV32 video output. Two small, aligned surfaces cycle between
//! decoder and painter. Never call window functions from a decoder callback.
use super::*;
use std::ffi::{c_char, c_void};
use std::sync::Mutex;

type Ptr = *mut c_void;
pub(super) type Lock = unsafe extern "C" fn(Ptr, *mut Ptr) -> Ptr;
pub(super) type Unlock = unsafe extern "C" fn(Ptr, Ptr, *const Ptr);
pub(super) type Display = unsafe extern "C" fn(Ptr, Ptr);
pub(super) type Setup = unsafe extern "C" fn(*mut Ptr, *mut c_char, *mut u32, *mut u32, *mut u32, *mut u32) -> u32;

#[repr(align(32))]
#[derive(Clone, Copy)]
struct Block([u8; 32]);
#[derive(Clone, Copy, Default)]
struct Format { w: u32, h: u32, pitch: u32, lines: u32 }
struct Frame { format: Format, data: Vec<Block> }
struct Pool { current: Option<Box<Frame>>, spare: Option<Box<Frame>> }

pub(super) struct Video { format: Mutex<Format>, pool: Mutex<Pool> }
impl Video {
    pub fn new() -> Self {
        Self { format: Mutex::new(Format::default()), pool: Mutex::new(Pool { current: None, spare: None }) }
    }

    pub unsafe fn paint(&self, dc: HDC, area: RECT) -> bool {
        let Ok(pool) = self.pool.lock() else { return false; };
        let Some(frame) = pool.current.as_deref() else { return false; };
        let f = frame.format;
        let info = BITMAPINFO { bmiHeader: BITMAPINFOHEADER {
            biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: (f.pitch / 4) as i32, biHeight: -(f.h as i32),
            biPlanes: 1, biBitCount: 32, biCompression: BI_RGB, ..Default::default()
        }, ..Default::default() };
        let scale = ((area.right - area.left) as f32 / f.w as f32).min((area.bottom - area.top) as f32 / f.h as f32);
        let (w, h) = ((f.w as f32 * scale) as i32, (f.h as f32 * scale) as i32);
        SetStretchBltMode(dc, HALFTONE);
        SetBrushOrgEx(dc, 0, 0, ptr::null_mut());
        StretchDIBits(dc, (area.left + area.right - w) / 2, (area.top + area.bottom - h) / 2, w, h,
            0, 0, f.w as i32, f.h as i32, frame.data[0].0.as_ptr().cast(), &info, DIB_RGB_COLORS, SRCCOPY);
        true
    }
}

fn dimensions(w: u32, h: u32) -> Option<Format> {
    if w == 0 || h == 0 { return None; }
    let scale = (1280.0 / w.max(h) as f32).min(1.0);
    let (w, h) = (((w as f32 * scale).round() as u32).max(1), ((h as f32 * scale).round() as u32).max(1));
    Some(Format { w, h, pitch: (w * 4).next_multiple_of(32), lines: h.next_multiple_of(32) })
}

// The player holds an Arc<Video> for the full lifetime of the callbacks.
pub(super) unsafe extern "C" fn setup(context: *mut Ptr, chroma: *mut c_char, width: *mut u32,
    height: *mut u32, pitch: *mut u32, lines: *mut u32) -> u32 {
    let Some(f) = dimensions(*width, *height) else { return 0; };
    let sink = &*(*context).cast::<Video>();
    *sink.format.lock().unwrap_or_else(|e| e.into_inner()) = f;
    ptr::copy_nonoverlapping(b"RV32".as_ptr(), chroma.cast(), 4);
    (*width, *height, *pitch, *lines) = (f.w, f.h, f.pitch, f.lines);
    1
}
pub(super) unsafe extern "C" fn lock(context: Ptr, planes: *mut Ptr) -> Ptr {
    let sink = &*context.cast::<Video>();
    let format = *sink.format.lock().unwrap_or_else(|e| e.into_inner());
    let blocks = (format.lines * format.pitch / 32) as usize;
    let spare = sink.pool.lock().unwrap_or_else(|e| e.into_inner()).spare.take();
    let mut frame = spare.unwrap_or_else(|| Box::new(Frame { format, data: vec![] }));
    frame.format = format;
    frame.data.resize(blocks, Block([0; 32]));
    *planes = frame.data.as_mut_ptr().cast();
    Box::into_raw(frame).cast()
}
pub(super) unsafe extern "C" fn unlock(context: Ptr, picture: Ptr, _: *const Ptr) {
    // Unlock runs for every decoded frame, including frames dropped before display.
    let sink = &*context.cast::<Video>();
    let frame = Box::from_raw(picture.cast::<Frame>());
    let mut pool = sink.pool.lock().unwrap_or_else(|e| e.into_inner());
    pool.spare = pool.current.replace(frame);
}
pub(super) unsafe extern "C" fn display(_: Ptr, _: Ptr) {}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_surfaces_preserve_aspect_and_alignment() {
        for (w, h, expected) in [(3840, 2160, (1280, 720)), (720, 1280, (720, 1280)), (401, 303, (401, 303))] {
            let f = dimensions(w, h).unwrap();
            assert_eq!((f.w, f.h), expected);
            assert!(f.pitch >= f.w * 4 && f.pitch.is_multiple_of(32) && f.lines >= f.h && f.lines.is_multiple_of(32));
        }
        assert!(dimensions(0, 100).is_none());
    }
}
