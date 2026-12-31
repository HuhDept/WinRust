//! Bind Direct2D to physical pixels once per pass. Keep GDI clipping and fallback in client coordinates.
use super::*;
use windows_sys::Win32::{Foundation::POINT, Graphics::Gdi::*};

pub(super) unsafe fn axis(dc: HDC) -> Option<f32> {
    let layout = unsafe { GetLayout(dc) };
    if layout == GDI_ERROR as u32 || layout & LAYOUT_RTL == 0 { return None; }
    let mut origin = POINT::default();
    (unsafe { LPtoDP(dc, &mut origin, 1) } != 0).then_some(origin.x as f32 + 1.0)
}

pub(super) fn rect(r: D2D_RECT_F, axis: Option<f32>) -> D2D_RECT_F {
    match axis {
        Some(edge) => D2D_RECT_F { left: edge - r.right, right: edge - r.left, ..r },
        None => r,
    }
}

pub(super) fn bounds(r: RECT, axis: Option<f32>) -> WRECT {
    let (left, right) = match axis {
        Some(edge) => (edge as i32 - r.right, edge as i32 - r.left),
        None => (r.left, r.right),
    };
    WRECT { left, right, top: r.top, bottom: r.bottom }
}

pub(super) fn format(mut key: FormatKey, axis: Option<f32>) -> FormatKey {
    // DT_LEFT / DT_RIGHT are sides of the DC. DirectWrite aligns by the paragraph instead (leading is the right of
    // an RTL one), and it draws on the physical, unmirrored pixels: swap once for each of the two.
    if axis.is_some() != key.rtl { key.h_align = 2 - key.h_align; }
    key
}

pub(super) struct PhysicalDc(HDC, i32);
impl Drop for PhysicalDc {
    fn drop(&mut self) {
        if self.1 != 0 { unsafe { RestoreDC(self.0, self.1); } }
    }
}

pub(super) unsafe fn bind(dc: HDC, axis: Option<f32>) -> Option<PhysicalDc> {
    if axis.is_none() { return Some(PhysicalDc(dc, 0)); }
    let saved = unsafe { SaveDC(dc) };
    if saved == 0 { return None; }
    let guard = PhysicalDc(dc, saved);
    (unsafe { SetLayout(dc, 0) } != GDI_ERROR as u32).then_some(guard)
}

pub(super) unsafe fn fallback(dc: HDC, text: &str, r: RECT, clip: RECT, color: u32, flags: u32) {
    unsafe {
        let saved = SaveDC(dc);
        if saved != 0 { IntersectClipRect(dc, clip.left, clip.top, clip.right, clip.bottom); }
        gdi_fallback(dc, text, r, color, flags);
        if saved != 0 { RestoreDC(dc, saved); }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn alignment_stays_on_the_side_of_the_dc_for_both_reading_orders() {
        let spec = FontSpec { face: "Segoe UI".into(), px: 12, weight: 400, italic: false };
        let mut key = FormatKey::new(spec, parse_flags(DT_LEFT), "a");
        // (RTL paragraph, mirrored DC, DirectWrite alignment: 0 leading, 2 trailing)
        for (rtl, mirrored, want) in [(false, false, 0), (false, true, 2), (true, false, 2), (true, true, 0)] {
            key.rtl = rtl;
            assert_eq!(format(key.clone(), mirrored.then_some(100.0)).h_align, want, "rtl {rtl}, mirrored {mirrored}");
        }
    }

    #[test]
    fn narrow_frame_on_wider_bitmap_keeps_its_physical_origin() {
        let r = RECT { left: 10, top: 4, right: 35, bottom: 24 };
        let b = bounds(r, Some(100.0));
        assert_eq!((b.left, b.right), (65, 90));
        let local = rect(D2D_RECT_F { left: 2., right: 12., top: 1., bottom: 10. }, Some(25.));
        assert_eq!((local.left, local.right), (13., 23.));
    }
}
