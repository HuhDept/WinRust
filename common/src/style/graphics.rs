//! GDI+ on a DC that may belong to a mirrored (right-to-left) window.
use windows_sys::Win32::{
    Foundation::POINT,
    Graphics::{
        Gdi::{GDI_ERROR, GetLayout, HDC, LAYOUT_RTL, LPtoDP, RestoreDC, SaveDC, SetLayout, SetViewportOrgEx, SetWindowOrgEx},
        GdiPlus::{GdipCreateFromHDC, GdipDeleteGraphics, GdipScaleWorldTransform, GdipTranslateWorldTransform, GpGraphics, MatrixOrderPrepend},
    },
};

/// A GDI+ graphics object for `dc` that puts shapes where GDI would, in a mirrored DC too. GDI+ on its own reads the clip
/// of a mirrored DC the wrong way round and misses the origin of a scrolled one, so while this lives the DC is unmirrored
/// and GDI+ mirrors instead. Draw with GDI only after it is dropped.
pub struct Gdip {
    graphics: *mut GpGraphics,
    dc: HDC,
    saved: i32, // of SaveDC; 0: the DC is not mirrored
}

impl Gdip {
    /// None when GDI+ is not available; the DC is then as it was.
    ///
    /// # Safety
    /// `dc` must be a valid device context for as long as the result lives.
    pub unsafe fn on(dc: HDC) -> Option<Self> {
        unsafe {
            let layout = GetLayout(dc);
            let mirrored = layout != GDI_ERROR as u32 && layout & LAYOUT_RTL != 0;
            let mut canvas = Self { graphics: std::ptr::null_mut(), dc, saved: 0 };
            let mut origin = POINT { x: 0, y: 0 };
            if mirrored {
                if LPtoDP(dc, &mut origin, 1) == 0 { return None; }
                canvas.saved = SaveDC(dc);
                if canvas.saved == 0 { return None; }
                SetLayout(dc, 0);
                SetViewportOrgEx(dc, 0, 0, std::ptr::null_mut());
                SetWindowOrgEx(dc, 0, 0, std::ptr::null_mut());
            }
            if GdipCreateFromHDC(dc, &mut canvas.graphics) != 0 || canvas.graphics.is_null() { return None; }
            if mirrored {
                // `origin` is the last pixel of the picture; GDI+ shapes are bounded by the edges of pixels
                GdipTranslateWorldTransform(canvas.graphics, (origin.x + 1) as f32, origin.y as f32, MatrixOrderPrepend);
                GdipScaleWorldTransform(canvas.graphics, -1.0, 1.0, MatrixOrderPrepend);
            }
            Some(canvas)
        }
    }

    /// Valid until this is dropped.
    pub fn raw(&self) -> *mut GpGraphics { self.graphics }

    /// What is drawn from now on around `cx` keeps its own left and right: a picture is not mirrored with the window.
    pub fn upright(&self, cx: f32) {
        if self.saved == 0 { return; }
        unsafe {
            GdipTranslateWorldTransform(self.graphics, 2.0 * cx, 0.0, MatrixOrderPrepend);
            GdipScaleWorldTransform(self.graphics, -1.0, 1.0, MatrixOrderPrepend);
        }
    }
}

impl Drop for Gdip {
    fn drop(&mut self) {
        unsafe {
            if !self.graphics.is_null() { GdipDeleteGraphics(self.graphics); }
            if self.saved != 0 { RestoreDC(self.dc, self.saved); }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use windows_sys::Win32::{
        Foundation::RECT,
        Graphics::{
            Gdi::{BI_RGB, BITMAPINFO, BLACK_BRUSH, CreateCompatibleBitmap, CreateCompatibleDC, CreateDIBSection, DIB_RGB_COLORS, DeleteDC, DeleteObject, FillRect, GetDC, GetPixel, GetStockObject, HBITMAP, IntersectClipRect, ReleaseDC, SelectClipRgn, SelectObject, WHITE_BRUSH},
            GdiPlus::{GdipCreateSolidFill, GdipDeleteBrush, GdipFillRectangleI, GdipSetPixelOffsetMode, GdiplusStartup, GdiplusStartupInput, PixelOffsetModeHalf},
        },
    };

    const W: i32 = 24;

    unsafe fn on_bitmaps(test: impl Fn(HDC)) {
        unsafe {
            let (mut token, mut input): (usize, GdiplusStartupInput) = (0, std::mem::zeroed());
            input.GdiplusVersion = 1;
            GdiplusStartup(&mut token, &input, std::ptr::null_mut());
            let screen = GetDC(std::ptr::null_mut());
            let mut info: BITMAPINFO = std::mem::zeroed();
            info.bmiHeader.biSize = std::mem::size_of_val(&info.bmiHeader) as u32;
            (info.bmiHeader.biWidth, info.bmiHeader.biHeight, info.bmiHeader.biPlanes, info.bmiHeader.biBitCount, info.bmiHeader.biCompression) = (W, -4, 1, 32, BI_RGB);
            let section: HBITMAP = CreateDIBSection(screen, &info, DIB_RGB_COLORS, &mut std::ptr::null_mut(), std::ptr::null_mut(), 0);
            for bitmap in [CreateCompatibleBitmap(screen, W, 4), section] {
                let dc = CreateCompatibleDC(screen);
                let old = SelectObject(dc, bitmap);
                test(dc);
                SelectObject(dc, old);
                DeleteDC(dc);
                DeleteObject(bitmap);
            }
            ReleaseDC(std::ptr::null_mut(), screen);
        }
    }

    unsafe fn white_pixels(dc: HDC) -> Vec<i32> {
        unsafe {
            SetLayout(dc, 0);
            SetViewportOrgEx(dc, 0, 0, std::ptr::null_mut());
            SelectClipRgn(dc, std::ptr::null_mut());
            let lit = (0..W).filter(|&x| GetPixel(dc, x, 1) == 0x00FF_FFFF).collect();
            FillRect(dc, &RECT { left: 0, top: 0, right: W, bottom: 4 }, GetStockObject(BLACK_BRUSH));
            lit
        }
    }

    unsafe fn fill(canvas: &Gdip, x: i32, w: i32) {
        unsafe {
            GdipSetPixelOffsetMode(canvas.raw(), PixelOffsetModeHalf);
            let mut brush = std::ptr::null_mut();
            GdipCreateSolidFill(0xFFFF_FFFF, &mut brush);
            GdipFillRectangleI(canvas.raw(), brush.cast(), x, 0, w, 4);
            GdipDeleteBrush(brush.cast());
        }
    }

    #[test]
    fn a_shape_covers_the_pixels_gdi_would_fill() {
        unsafe {
            on_bitmaps(|dc| {
                for (layout, scrolled, clipped) in [0, LAYOUT_RTL].into_iter().flat_map(|l| [0, -3, 3].into_iter().flat_map(move |s| [false, true].map(|c| (l, s, c)))) {
                    let [gdi, plus] = [false, true].map(|plus| {
                        SetLayout(dc, layout);
                        SetViewportOrgEx(dc, scrolled, 0, std::ptr::null_mut());
                        if clipped { IntersectClipRect(dc, 8, 0, 60, 4); }
                        if plus { fill(&Gdip::on(dc).unwrap(), 6, 6); } else { FillRect(dc, &RECT { left: 6, top: 0, right: 12, bottom: 4 }, GetStockObject(WHITE_BRUSH)); }
                        assert_eq!(GetLayout(dc), layout, "the DC is as it was");
                        white_pixels(dc)
                    });
                    assert_eq!(plus, gdi, "layout {layout}, scrolled {scrolled}, clipped {clipped}");
                    assert_eq!(gdi.len(), if clipped { 4 } else { 6 });
                }
            });
        }
    }

    #[test]
    fn an_upright_picture_keeps_its_sides() {
        unsafe {
            on_bitmaps(|dc| {
                SetLayout(dc, LAYOUT_RTL);
                {
                    let canvas = Gdip::on(dc).unwrap();
                    canvas.upright(6.0); // a picture from 2 to 10, lit in its left quarter
                    fill(&canvas, 2, 2);
                }
                assert_eq!(white_pixels(dc), [W - 10, W - 9]);
            });
        }
    }
}
