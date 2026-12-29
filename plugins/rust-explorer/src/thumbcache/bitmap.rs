//! Bottom-up, premultiplied BGRA. The caller owns every returned HBITMAP.
use super::Preview;
use std::ptr;
use windows::Win32::{Graphics::{Gdi::HBITMAP, Imaging::*}, System::Com::*};
use windows_sys::Win32::Graphics::Gdi::*;

fn info(w: u32, h: u32) -> BITMAPINFO {
    let mut bi: BITMAPINFO = unsafe { std::mem::zeroed() };
    bi.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w as i32, biHeight: h as i32,
        biPlanes: 1, biBitCount: 32, biCompression: BI_RGB, ..unsafe { std::mem::zeroed() } };
    bi
}

impl Preview {
    /// Keep the stricter limit on thumbnails embedded in scene files.
    pub(crate) fn bytes(w: u32, h: u32) -> Option<usize> {
        if w.max(h) > 512 { return None; }
        Self::storage_bytes(w, h)
    }

    pub(super) fn storage_bytes(w: u32, h: u32) -> Option<usize> {
        if w.min(h) == 0 || w.max(h) > 1024 { return None; }
        Some((w * h * 4) as usize)
    }

    /// Borrow a real shell thumbnail before the view adds transparent padding and overlays.
    pub(super) fn capture(bmp: HBITMAP, px: u32) -> Option<Self> {
        unsafe {
            let mut bm: BITMAP = std::mem::zeroed();
            if GetObjectW(bmp.0, size_of::<BITMAP>() as i32, &mut bm as *mut _ as _) == 0 { return None; }
            let (w, h) = (u32::try_from(bm.bmWidth).ok()?, bm.bmHeight.unsigned_abs());
            if w.max(h) > px { return None; }
            let mut pixels = vec![0; Self::storage_bytes(w, h)?];
            let dc = CreateCompatibleDC(ptr::null_mut());
            if dc.is_null() { return None; }
            let lines = GetDIBits(dc, bmp.0, 0, h, pixels.as_mut_ptr().cast(), &mut info(w, h), DIB_RGB_COLORS);
            DeleteDC(dc);
            if lines != h as i32 { return None; }
            if bm.bmBitsPixel < 32 {
                for a in pixels.iter_mut().skip(3).step_by(4) { *a = 255; }
            }
            Some(Self { w, h, pixels })
        }
    }

    /// The shell may have returned a small original. A hit must preserve its native dimensions.
    pub(super) fn native(&self) -> Option<HBITMAP> {
        Self::dib(self.w, self.h, |bits| {
            if self.pixels.len() != bits.len() { return None; }
            bits.copy_from_slice(&self.pixels);
            Some(())
        })
    }

    /// Scene previews use one source-sized image for every view.
    pub(crate) fn bitmap(&self, px: i32) -> Option<HBITMAP> {
        let edge = u32::try_from(px).ok()?.clamp(1, 1024);
        let largest = self.w.max(self.h);
        if edge == largest { return self.native(); }
        let scale = |n: u32| ((n * edge + largest / 2) / largest).max(1);
        let (w, h) = (scale(self.w), scale(self.h));
        unsafe {
            let factory: IWICImagingFactory = CoCreateInstance(&CLSID_WICImagingFactory, None, CLSCTX_INPROC_SERVER).ok()?;
            let src = factory.CreateBitmapFromMemory(self.w, self.h, &GUID_WICPixelFormat32bppPBGRA, 4 * self.w, &self.pixels).ok()?;
            let scaler = factory.CreateBitmapScaler().ok()?;
            let mode = if edge < largest { WICBitmapInterpolationModeFant } else { WICBitmapInterpolationModeCubic };
            scaler.Initialize(&src, w, h, mode).ok()?;
            Self::dib(w, h, |bits| scaler.CopyPixels(ptr::null(), w * 4, bits).ok())
        }
    }

    fn dib(w: u32, h: u32, fill: impl FnOnce(&mut [u8]) -> Option<()>) -> Option<HBITMAP> {
        let len = Self::storage_bytes(w, h)?;
        unsafe {
            let mut bits = ptr::null_mut();
            let dib = CreateDIBSection(ptr::null_mut(), &info(w, h), DIB_RGB_COLORS, &mut bits, ptr::null_mut(), 0);
            if dib.is_null() { return None; }
            if bits.is_null() || fill(std::slice::from_raw_parts_mut(bits.cast(), len)).is_none() {
                DeleteObject(dib);
                return None;
            }
            Some(HBITMAP(dib))
        }
    }
}
