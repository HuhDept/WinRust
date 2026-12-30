use windows_sys::Win32::{
    Foundation::POINT,
    Graphics::{
        Gdi::{GDI_ERROR, GetLayout, HDC, LAYOUT_RTL, LPtoDP},
        GdiPlus::{GdipScaleWorldTransform, GdipTranslateWorldTransform, GpGraphics, MatrixOrderPrepend},
    },
};

/// Makes GDI+ use the mirrored horizontal coordinates of its source DC.
///
/// # Safety
/// The graphics object was created from the valid DC and has its initial transform.
pub unsafe fn mirror_gdip(dc: HDC, graphics: *mut GpGraphics) {
    let layout = unsafe { GetLayout(dc) };
    if layout == GDI_ERROR as u32 || layout & LAYOUT_RTL == 0 { return; }
    let mut origin = POINT { x: 0, y: 0 };
    if unsafe { LPtoDP(dc, &mut origin, 1) } != 0 {
        // GDI maps pixel 0 to the last pixel. GDI+ shapes are bounded by pixel edges.
        unsafe {
            GdipTranslateWorldTransform(graphics, (origin.x + 1) as f32, 0.0, MatrixOrderPrepend);
            GdipScaleWorldTransform(graphics, -1.0, 1.0, MatrixOrderPrepend);
        }
    }
}
