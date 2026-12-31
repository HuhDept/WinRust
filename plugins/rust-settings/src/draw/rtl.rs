//! Keep the Settings hit-test coordinates in Windows' logical RTL client space.
use super::*;

pub(crate) fn reflect(r: RECT, width: i32) -> RECT {
    RECT { left: width - r.right, right: width - r.left, ..r }
}

/// Paints what must keep its own left and right in a mirrored window (icons, the picture of the displays, the
/// taskbar preview): pre-mirrored and at the other side, so that reflecting the whole frame puts it upright.
/// `draw` is given the rectangle to paint `area` in.
pub(crate) unsafe fn upright(mem: HDC, ink: &mut Ink, area: RECT, draw: impl FnOnce(&mut Ink, RECT)) {
    if !winrust_common::lang().is_rtl() {
        return draw(ink, area);
    }
    unsafe {
        let mut frame: BITMAP = std::mem::zeroed();
        GetObjectW(GetCurrentObject(mem, OBJ_BITMAP as _), size_of::<BITMAP>() as i32, (&raw mut frame).cast());
        let layout = SetLayout(mem, LAYOUT_RTL);
        ink.upright = true;
        draw(ink, reflect(area, frame.bmWidth));
        ink.upright = false;
        SetLayout(mem, layout);
    }
}

/// A pointer's `x` over `area`, which the frame shows upright: back in the coordinates it was painted in.
pub(crate) fn upright_x(x: i32, area: RECT) -> i32 {
    if winrust_common::lang().is_rtl() { area.left + area.right - x } else { x }
}

/// Apply the same coordinates to child windows, hit tests and the back buffer
/// when the user changes languages without restarting Settings.
pub(crate) unsafe fn sync(hwnd: HWND) {
    unsafe {
        let old = GetWindowLongW(hwnd, GWL_EXSTYLE) as u32;
        let rtl = winrust_common::lang().is_rtl() && !crate::mini::active();
        if (old & WS_EX_LAYOUTRTL != 0) != rtl {
            SetWindowLongW(hwnd, GWL_EXSTYLE, (old ^ WS_EX_LAYOUTRTL) as i32);
            super::paint::forget_frame();
            InvalidateRect(hwnd, null(), 1);
        }
    }
}

thread_local! {
    // Reuse the text compositing surface during animation and mouse movement.
    static SCRATCH: std::cell::Cell<Option<(HBITMAP, i32, i32)>> = const { std::cell::Cell::new(None) };
}

pub(super) fn release() {
    if let Some((bmp, ..)) = SCRATCH.take() {
        unsafe { DeleteObject(bmp as _); }
    }
}

/// Mirror the logical frame into physical coordinates before drawing text.
pub(crate) unsafe fn flush(dc: HDC, rc: RECT, app: &App, ink: &mut Ink) {
    unsafe {
        let (w, h) = (rc.right, rc.bottom);
        let bmp = match SCRATCH.get() {
            Some((bmp, width, height)) if (width, height) == (w, h) => bmp,
            _ => {
                release();
                let Some((bmp, _)) = glass::dib(dc, w, h) else { return ink.flush(dc, rc, app) };
                SCRATCH.set(Some((bmp, w, h)));
                bmp
            }
        };
        let tmp = CreateCompatibleDC(dc);
        let old = if tmp.is_null() { null_mut() } else { SelectObject(tmp, bmp) };
        if !tmp.is_null() { SetLayout(tmp, 0); }
        if !old.is_null() && StretchBlt(tmp, w, 0, -w, h, dc, 0, 0, w, h, SRCCOPY) != 0 {
            ink.reflect(w);
            ink.flush(tmp, rc, app);
            BitBlt(dc, 0, 0, w, h, tmp, 0, 0, SRCCOPY);
        } else {
            ink.flush(dc, rc, app);
        }
        if !old.is_null() { SelectObject(tmp, old); }
        if !tmp.is_null() { DeleteDC(tmp); }
    }
}

/// Present the physical frame, independent of the window's input layout.
pub(super) unsafe fn present(dc: HDC, mem: HDC, w: i32, h: i32) -> bool {
    unsafe {
        let layout = GetLayout(dc);
        let mirrored = layout != GDI_ERROR as u32 && layout & LAYOUT_RTL != 0;
        if mirrored && SetLayout(dc, 0) == GDI_ERROR as u32 { return false; }
        let copied = BitBlt(dc, 0, 0, w, h, mem, 0, 0, SRCCOPY) != 0;
        if mirrored { SetLayout(dc, layout); }
        copied
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sidebar_and_hit_test_use_the_same_half_open_range() {
        let sidebar = RECT { left: 0, top: 10, right: 272, bottom: 700 };
        let right = reflect(sidebar, 1011);
        assert_eq!((right.left, right.right), (739, 1011));
        let back = reflect(right, 1011);
        assert_eq!((back.left, back.top, back.right, back.bottom), (0, 10, 272, 700));
    }

    #[test]
    fn presenting_a_physical_frame_does_not_mirror_it_again() {
        unsafe {
            let source = CreateCompatibleDC(null_mut());
            let target = CreateCompatibleDC(null_mut());
            assert!(!source.is_null() && !target.is_null());
            let (src, _) = glass::dib(source, 8, 1).unwrap();
            let (dst, _) = glass::dib(target, 8, 1).unwrap();
            let old_src = SelectObject(source, src);
            let old_dst = SelectObject(target, dst);
            let red = 0x0000_00ff;
            let blue = 0x00ff_0000;
            SetPixel(source, 1, 0, red);
            SetPixel(source, 6, 0, blue);
            for layout in [0, LAYOUT_RTL] {
                SetLayout(target, layout);
                assert!(present(target, source, 8, 1));
                assert_eq!(GetLayout(target), layout);
                SetLayout(target, 0);
                assert_eq!((GetPixel(target, 1, 0), GetPixel(target, 6, 0)), (red, blue));
            }
            SelectObject(source, old_src);
            SelectObject(target, old_dst);
            DeleteDC(source);
            DeleteDC(target);
            DeleteObject(src);
            DeleteObject(dst);
        }
    }
}
