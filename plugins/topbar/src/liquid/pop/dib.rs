//! The pixels of a pop's windows.

use super::*;

/// A picture of a part of the screen that a layered window shows.
pub(in crate::liquid) struct Dib {
    pub(super) dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u32,
    pub(in crate::liquid) room: [i32; 4], // the part of the screen it covers
}

impl Dib {
    pub(in crate::liquid) unsafe fn new(room: [i32; 4]) -> Option<Dib> {
        let (w, h) = (room[2] - room[0], room[3] - room[1]);
        let dc = CreateCompatibleDC(null_mut());
        let mut bi: BITMAPINFO = std::mem::zeroed();
        bi.bmiHeader = BITMAPINFOHEADER { biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..std::mem::zeroed() };
        let mut bits = null_mut();
        let bmp = CreateDIBSection(dc, &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
        if dc.is_null() || bmp.is_null() || bits.is_null() {
            if !bmp.is_null() { DeleteObject(bmp); }
            if !dc.is_null() { DeleteDC(dc); }
            return None;
        }
        Some(Dib { dc, bmp, old: SelectObject(dc, bmp), bits: bits as *mut u32, room })
    }

    pub(in crate::liquid) fn size(&self) -> (i32, i32) { (self.room[2] - self.room[0], self.room[3] - self.room[1]) }

    pub(in crate::liquid) unsafe fn px(&mut self) -> &mut [u32] {
        let (w, h) = self.size();
        std::slice::from_raw_parts_mut(self.bits, (w * h) as usize)
    }

    pub(in crate::liquid) unsafe fn show(&self, hwnd: HWND) {
        let (w, h) = self.size();
        let (dst, size, src) = (POINT { x: self.room[0], y: self.room[1] }, SIZE { cx: w, cy: h }, POINT { x: 0, y: 0 });
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
        UpdateLayeredWindow(hwnd, null_mut(), &dst, &size, self.dc, &src, 0, &blend, ULW_ALPHA);
    }
}

impl Dib {
    /// Shows it where the window is.
    pub(in crate::liquid) unsafe fn show_there(&self, hwnd: HWND) {
        let (w, h) = self.size();
        let (size, src) = (SIZE { cx: w, cy: h }, POINT { x: 0, y: 0 });
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
        UpdateLayeredWindow(hwnd, null_mut(), std::ptr::null(), &size, self.dc, &src, 0, &blend, ULW_ALPHA);
    }

    /// Shows the rows `from..to` anew; the others are as they were.
    pub(super) unsafe fn show_rows(&self, hwnd: HWND, [from, to]: [usize; 2]) {
        let (w, h) = self.size();
        let (dst, size, src) = (POINT { x: self.room[0], y: self.room[1] }, SIZE { cx: w, cy: h }, POINT { x: 0, y: 0 });
        let blend = BLENDFUNCTION { BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: 255, AlphaFormat: AC_SRC_ALPHA as u8 };
        let part = RECT { left: 0, top: from as i32, right: w, bottom: (to as i32).min(h) };
        let info = UPDATELAYEREDWINDOWINFO { cbSize: size_of::<UPDATELAYEREDWINDOWINFO>() as u32, hdcDst: null_mut(), pptDst: &dst, psize: &size, hdcSrc: self.dc, pptSrc: &src, crKey: 0, pblend: &blend, dwFlags: ULW_ALPHA, prcDirty: &part };
        UpdateLayeredWindowIndirect(hwnd, &info);
    }
}

impl Drop for Dib {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bmp);
            DeleteDC(self.dc);
        }
    }
}
