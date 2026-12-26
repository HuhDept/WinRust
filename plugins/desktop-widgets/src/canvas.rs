//! Per-window 32-bit premultiplied DIBs: GDI+ draws the glass and icons into the card surface, DirectWrite draws
//! all texts into a transparent layer that is composited on top, then `UpdateLayeredWindow` presents the whole card.

use std::ffi::c_void;
use std::mem::size_of;
use std::ptr::null_mut;
use windows_sys::Win32::Foundation::{HWND, POINT, RECT, SIZE};
use windows_sys::Win32::Graphics::Gdi::{
    AC_SRC_ALPHA, AC_SRC_OVER, BITMAPINFO, BITMAPINFOHEADER, BLENDFUNCTION, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject,
    GdiFlush, GetDC, HBITMAP, HDC, HGDIOBJ, ReleaseDC, SelectObject,
};
use windows_sys::Win32::Graphics::GdiPlus::{
    GdipCreateBitmapFromScan0, GdipDeleteGraphics, GdipDisposeImage, GdipGetImageGraphicsContext, GdipSetPixelOffsetMode, GdipSetSmoothingMode, GpBitmap,
    GpGraphics, GpImage, PixelOffsetModeHalf, SmoothingModeAntiAlias,
};
use windows_sys::Win32::UI::WindowsAndMessaging::{GetWindowRect, ULW_ALPHA, UpdateLayeredWindow};

/// `PixelFormat32bppPARGB`: GDI+ blends and stores premultiplied BGRA straight into the DIB.
const PX_PARGB: i32 = 0x000E_200B;

struct Surface {
    dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u32,
}

impl Surface {
    unsafe fn new(w: i32, h: i32) -> Option<Surface> {
        unsafe {
            let screen = GetDC(null_mut());
            if screen.is_null() {
                return None;
            }
            let dc = CreateCompatibleDC(screen);
            let mut bi: BITMAPINFO = std::mem::zeroed();
            bi.bmiHeader = BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h, // top row first
                biPlanes: 1,
                biBitCount: 32,
                ..std::mem::zeroed()
            };
            let mut bits: *mut c_void = null_mut();
            let bmp = CreateDIBSection(screen, &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            ReleaseDC(null_mut(), screen);
            if dc.is_null() || bmp.is_null() || bits.is_null() {
                if !bmp.is_null() {
                    DeleteObject(bmp as HGDIOBJ);
                }
                if !dc.is_null() {
                    DeleteDC(dc);
                }
                return None;
            }
            let old = SelectObject(dc, bmp as HGDIOBJ);
            Some(Surface { dc, bmp, old, bits: bits as *mut u32 })
        }
    }

    unsafe fn clear(&self, n: usize) {
        unsafe { std::ptr::write_bytes(self.bits, 0, n) }
    }
}

impl Drop for Surface {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bmp as HGDIOBJ);
            DeleteDC(self.dc);
        }
    }
}

pub struct Canvas {
    pub w: i32,
    pub h: i32,
    main: Surface,
    text: Surface,
}

/// Premultiplied source-over: `s` over `d`.
fn over(s: u32, d: u32) -> u32 {
    let sa = s >> 24;
    if sa == 255 {
        return s;
    }
    let inv = 255 - sa;
    let a = sa + (((d >> 24) * inv + 127) / 255);
    let ch = |sh: u32| {
        let sc = (s >> sh) & 255;
        let dc = (d >> sh) & 255;
        (sc + (dc * inv + 127) / 255).min(255)
    };
    (a << 24) | (ch(16) << 16) | (ch(8) << 8) | ch(0)
}

impl Canvas {
    pub unsafe fn new(w: i32, h: i32) -> Option<Canvas> {
        if w <= 0 || h <= 0 {
            return None;
        }
        unsafe {
            let main = Surface::new(w, h)?;
            let text = Surface::new(w, h)?;
            Some(Canvas { w, h, main, text })
        }
    }

    /// Clears the pixels and draws shapes with anti-aliased GDI+ (premultiplied BGRA).
    pub unsafe fn shapes(&mut self, f: impl FnOnce(*mut GpGraphics)) {
        unsafe {
            let n = (self.w as usize) * (self.h as usize);
            self.main.clear(n);
            let mut bmp: *mut GpBitmap = null_mut();
            if GdipCreateBitmapFromScan0(self.w, self.h, self.w * 4, PX_PARGB, self.main.bits as *const u8, &mut bmp) != 0 || bmp.is_null() {
                return;
            }
            let mut g: *mut GpGraphics = null_mut();
            if GdipGetImageGraphicsContext(bmp as *mut GpImage, &mut g) == 0 && !g.is_null() {
                GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
                GdipSetPixelOffsetMode(g, PixelOffsetModeHalf);
                f(g);
                GdipDeleteGraphics(g);
            }
            GdipDisposeImage(bmp as *mut GpImage);
            GdiFlush();
        }
    }

    /// Draws texts into the transparent layer, then composites them onto the card.
    pub unsafe fn text(&mut self, f: impl FnOnce(HDC)) {
        unsafe {
            let n = (self.w as usize) * (self.h as usize);
            self.text.clear(n);
            f(self.text.dc);
            GdiFlush();
            for i in 0..n {
                let s = *self.text.bits.add(i);
                if s >> 24 != 0 {
                    let d = *self.main.bits.add(i);
                    *self.main.bits.add(i) = over(s, d);
                }
            }
            GdiFlush();
        }
    }

    /// Presents the whole surface at the window's current screen position.
    pub unsafe fn present(&self, hwnd: HWND) {
        unsafe {
            let mut wr: RECT = std::mem::zeroed();
            if GetWindowRect(hwnd, &mut wr) == 0 {
                return;
            }
            GdiFlush();
            let screen = GetDC(null_mut());
            if screen.is_null() {
                return;
            }
            let dst = POINT { x: wr.left, y: wr.top };
            let size = SIZE { cx: self.w, cy: self.h };
            let src = POINT { x: 0, y: 0 };
            let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
            UpdateLayeredWindow(hwnd, screen, &dst, &size, self.main.dc, &src, 0, &blend, ULW_ALPHA);
            ReleaseDC(null_mut(), screen);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_layer_blends_premultiplied_over_card() {
        // opaque card pixel (a=255)
        let card = 0xFF00_0000 | (100 << 16) | (80 << 8) | 60;
        // 50% white text pixel, premultiplied (127,127,127,127)
        let text = (127 << 24) | (127 << 16) | (127 << 8) | 127;
        let out = over(text, card);
        assert_eq!(out >> 24, 255);
        assert_eq!((out >> 16) & 255, 127 + (100 * 128 + 127) / 255);
        assert_eq!((out >> 8) & 255, 127 + (80 * 128 + 127) / 255);
        assert_eq!(out & 255, 127 + (60 * 128 + 127) / 255);
        // fully opaque source replaces
        assert_eq!(over(0xFFFF_FFFF, card), 0xFFFF_FFFF);
        // semi-transparent card stays translucent under text
        let half_card = (200 << 24) | (200 << 16) | (100 << 8) | 20;
        let out = over(text, half_card);
        assert!(out >> 24 > 200 && out >> 24 < 255);
    }
}
