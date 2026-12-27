use super::*;

#[link(name = "user32")]
unsafe extern "system" {
    fn SetWindowRgn(hwnd: Handle, region: Handle, redraw: i32) -> i32;
}

pub(crate) fn overlay_shape(hwnd: Handle) {
    unsafe {
        let d = dpi(hwnd);
        let region =
            CreateRoundRectRgn(0, 0, scale(d, 40), scale(d, 40), scale(d, 40), scale(d, 40));
        if SetWindowRgn(hwnd, region, 1) == 0 {
            DeleteObject(region);
        }
    }
}

pub(crate) fn paint_overlay(hwnd: Handle, active: bool, busy: bool) {
    unsafe {
        let d = dpi(hwnd);
        let s = |n| scale(d, n);
        let mut p = Paint::default();
        let dc = BeginPaint(hwnd, &mut p);
        let (top, bottom, border) = if active {
            (rgb(210, 81, 91), rgb(143, 43, 69), rgb(255, 157, 160))
        } else if busy {
            (rgb(80, 98, 123), rgb(43, 54, 76), BORDER)
        } else {
            (rgb(69, 139, 186), rgb(46, 75, 129), rgb(115, 192, 232))
        };
        glass(dc, rect(0, 0, s(40), s(40)), s(40), top, bottom, border);
        if busy {
            text(
                dc,
                "•••",
                rect(0, 0, s(40), s(40)),
                resources(d).normal,
                TEXT,
                0x1 | 0x4 | 0x20,
            );
        } else {
            glass(
                dc,
                rect(s(16), s(9), s(24), s(22)),
                s(7),
                rgb(235, 249, 255),
                rgb(155, 215, 244),
                ACCENT,
            );
            #[link(name = "gdi32")]
            unsafe extern "system" {
                fn MoveToEx(dc: Handle, x: i32, y: i32, old: *mut Point) -> i32;
                fn LineTo(dc: Handle, x: i32, y: i32) -> i32;
                fn Arc(
                    dc: Handle,
                    l: i32,
                    t: i32,
                    r: i32,
                    b: i32,
                    sx: i32,
                    sy: i32,
                    ex: i32,
                    ey: i32,
                ) -> i32;
            }
            let pen = CreatePen(0, s(2).max(1), rgb(226, 246, 255));
            let old = SelectObject(dc, pen);
            Arc(dc, s(12), s(14), s(28), s(27), s(12), s(20), s(28), s(20));
            MoveToEx(dc, s(20), s(26), std::ptr::null_mut());
            LineTo(dc, s(20), s(30));
            MoveToEx(dc, s(16), s(30), std::ptr::null_mut());
            LineTo(dc, s(24), s(30));
            SelectObject(dc, old);
            DeleteObject(pen);
        }
        EndPaint(hwnd, &p);
    }
}
