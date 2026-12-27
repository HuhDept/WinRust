//! GDI+ initialization and RAII premultiplied 32bpp BGRA layered canvas (UpdateLayeredWindow).

use crate::gfx::Gfx;
use std::ptr::null_mut;
use std::sync::OnceLock;
use windows_sys::Win32::Foundation::{HWND, POINT, SIZE};
use windows_sys::Win32::Graphics::Gdi::*;
use windows_sys::Win32::Graphics::GdiPlus::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{ULW_ALPHA, UpdateLayeredWindow};

pub const PIXEL_FORMAT_32BPP_PARGB: i32 = 0x000E_200B;

static GDIP_TOKEN: OnceLock<usize> = OnceLock::new();

pub fn ensure_gdip() {
    GDIP_TOKEN.get_or_init(|| unsafe {
        let mut token: usize = 0;
        let input = GdiplusStartupInput {
            GdiplusVersion: 1,
            DebugEventCallback: 0,
            SuppressBackgroundThread: 0,
            SuppressExternalCodecs: 0,
        };
        let _ = GdiplusStartup(&mut token, &input, null_mut());
        token
    });
}

pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

pub struct DibCanvas {
    pub dc: HDC,
    bitmap: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u8,
    pub w: i32,
    pub h: i32,
}

impl DibCanvas {
    pub fn new(w: i32, h: i32) -> Option<Self> {
        if w <= 0 || h <= 0 {
            return None;
        }
        unsafe {
            let mut bi: BITMAPINFO = std::mem::zeroed();
            bi.bmiHeader = BITMAPINFOHEADER {
                biSize: size_of::<BITMAPINFOHEADER>() as u32,
                biWidth: w,
                biHeight: -h,
                biPlanes: 1,
                biBitCount: 32,
                ..bi.bmiHeader
            };
            let mut bits = null_mut();
            let bitmap = CreateDIBSection(null_mut(), &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
            if bitmap.is_null() || bits.is_null() {
                return None;
            }
            let dc = CreateCompatibleDC(null_mut());
            let old = SelectObject(dc, bitmap);
            Some(Self { dc, bitmap, old, bits: bits.cast(), w, h })
        }
    }

    pub fn bytes_mut(&mut self) -> &mut [u8] {
        unsafe { std::slice::from_raw_parts_mut(self.bits, (self.w * self.h * 4) as usize) }
    }

    pub fn clear(&mut self) {
        self.bytes_mut().fill(0);
    }

    /// Runs anti-aliased GDI+ drawing directly on top of the premultiplied PARGB buffer.
    pub fn paint_gdip(&mut self, f: impl FnOnce(&Gfx)) {
        ensure_gdip();
        unsafe {
            let mut bmp: *mut GpBitmap = null_mut();
            let st = GdipCreateBitmapFromScan0(
                self.w,
                self.h,
                self.w * 4,
                PIXEL_FORMAT_32BPP_PARGB,
                self.bits,
                &mut bmp,
            );
            if st != 0 || bmp.is_null() {
                return;
            }
            let mut g: *mut GpGraphics = null_mut();
            if GdipGetImageGraphicsContext(bmp.cast(), &mut g) == 0 && !g.is_null() {
                GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
                GdipSetTextRenderingHint(g, TextRenderingHintAntiAliasGridFit);
                GdipSetPixelOffsetMode(g, PixelOffsetModeHighQuality);
                f(&Gfx { g });
                GdipDeleteGraphics(g);
            }
            GdipDisposeImage(bmp.cast());
        }
    }

    pub fn present(&self, hwnd: HWND, x: i32, y: i32) {
        let blend = BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8,
            BlendFlags: 0,
            SourceConstantAlpha: 255,
            AlphaFormat: AC_SRC_ALPHA as u8,
        };
        let dst = POINT { x, y };
        let sz = SIZE { cx: self.w, cy: self.h };
        let src = POINT { x: 0, y: 0 };
        unsafe {
            GdiFlush();
            UpdateLayeredWindow(hwnd, null_mut(), &dst, &sz, self.dc, &src, 0, &blend, ULW_ALPHA);
        }
    }

    pub fn save_bmp(&self, path: &std::path::Path) {
        let len = (self.w * self.h * 4) as usize;
        let pixels = unsafe { std::slice::from_raw_parts(self.bits, len) };
        let mut out = Vec::with_capacity(54 + len);
        out.extend_from_slice(b"BM");
        for v in [54 + len as u32, 0, 54, 40, self.w as u32, (-self.h) as u32] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out.extend_from_slice(&[1, 0, 32, 0]);
        for v in [0u32, len as u32, 2835, 2835, 0, 0] {
            out.extend_from_slice(&v.to_le_bytes());
        }
        out.extend_from_slice(pixels);
        let _ = std::fs::write(path, out);
    }
}

impl Drop for DibCanvas {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}
