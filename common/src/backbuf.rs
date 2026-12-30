//! An offscreen picture a paint draws into, kept from one paint to the next: making one the size of a window for every
//! frame of a hover, a drag or a pan costs more than most of what is drawn into it.
use std::cell::Cell;
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::Graphics::Gdi::{BitBlt, CreateCompatibleBitmap, CreateCompatibleDC, DeleteDC, DeleteObject, GDI_ERROR, GetLayout, SetLayout, LAYOUT_RTL, HBITMAP, HDC, SRCCOPY, SelectObject};

/// One per paint function, in a `thread_local`. Its picture is at least as big as asked and holds the last paint:
/// the caller draws over all of its part.
pub struct BackBuffer(Cell<(HDC, HBITMAP, i32, i32)>);

impl Default for BackBuffer {
    fn default() -> Self {
        Self::new()
    }
}

impl BackBuffer {
    pub const fn new() -> Self {
        Self(Cell::new((null_mut(), null_mut(), 0, 0)))
    }

    /// A DC with a picture of at least `w` x `h` selected; null when Windows has no memory for it.
    ///
    /// # Safety
    /// `wdc` is a valid DC of the window painted.
    pub unsafe fn get(&self, wdc: HDC, w: i32, h: i32) -> HDC {
        let (mut dc, old, ow, oh) = self.0.get();
        // Both drawing and BitBlt use logical x=0, the rightmost pixel on RTL DCs.
        let layout = unsafe { GetLayout(wdc) };
        let layout = if layout == GDI_ERROR as u32 { 0 } else { layout & LAYOUT_RTL };
        if !old.is_null() && w <= ow && h <= oh {
            unsafe { SetLayout(dc, layout) };
            return dc;
        }
        let (w, h) = (w.max(ow).max(1), h.max(oh).max(1));
        unsafe {
            if dc.is_null() {
                dc = CreateCompatibleDC(wdc);
            }
            let bmp = if dc.is_null() { null_mut() } else { CreateCompatibleBitmap(wdc, w, h) };
            if bmp.is_null() {
                self.0.set((dc, old, ow, oh));
                return null_mut();
            }
            SelectObject(dc, bmp);
            SetLayout(dc, layout);
            if !old.is_null() {
                DeleteObject(old);
            }
            self.0.set((dc, bmp, w, h));
        }
        dc
    }

    /// Copies the finished picture into the window.
    ///
    /// # Safety
    /// `wdc` is a valid DC of the window painted.
    pub unsafe fn show(&self, wdc: HDC, r: &RECT) {
        unsafe { BitBlt(wdc, 0, 0, r.right, r.bottom, self.0.get().0, 0, 0, SRCCOPY) };
    }
}

impl Drop for BackBuffer {
    fn drop(&mut self) {
        let (dc, bmp, ..) = self.0.get();
        unsafe {
            if !dc.is_null() {
                DeleteDC(dc); // first: a bitmap still selected is not deleted
            }
            if !bmp.is_null() {
                DeleteObject(bmp);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::Graphics::Gdi::{GetDC, GetPixel, ReleaseDC, SetPixel};

    #[test]
    fn rtl_shrink_reuses_the_right_edge_of_the_bitmap() {
        unsafe {
            let screen = GetDC(null_mut());
            let dest = CreateCompatibleDC(screen);
            let bitmap = CreateCompatibleBitmap(screen, 40, 20);
            let old = SelectObject(dest, bitmap);
            SetLayout(dest, LAYOUT_RTL);
            let b = BackBuffer::new();
            let dc = b.get(dest, 80, 20);
            let first = b.0.get().1;
            assert_eq!(b.get(dest, 40, 20), dc);
            assert_eq!(b.0.get().1, first);
            SetPixel(dc, 0, 0, 0xff);
            SetPixel(dc, 39, 0, 0xff0000);
            b.show(dest, &RECT { right: 40, bottom: 20, ..RECT::default() });
            SetLayout(dest, 0);
            assert_eq!((GetPixel(dest, 39, 0), GetPixel(dest, 0, 0)), (0xff, 0xff0000));
            SelectObject(dest, old);
            DeleteObject(bitmap);
            DeleteDC(dest);
            ReleaseDC(null_mut(), screen);
        }
    }

    #[test]
    fn is_kept_and_only_grows() {
        unsafe {
            let screen = GetDC(null_mut());
            let b = BackBuffer::new();
            let dc = b.get(screen, 40, 20);
            assert!(!dc.is_null());
            let first = b.0.get().1;
            assert_eq!((b.get(screen, 30, 10), b.0.get().1), (dc, first), "a smaller window draws into the same one");
            assert_eq!(b.get(screen, 30, 50), dc);
            assert_eq!((b.0.get().2, b.0.get().3), (40, 50));
            SetPixel(dc, 39, 49, 0x0000_00FF);
            assert_eq!(GetPixel(dc, 39, 49), 0x0000_00FF, "the bigger picture is the one selected");
            ReleaseDC(null_mut(), screen);
        }
    }
}
