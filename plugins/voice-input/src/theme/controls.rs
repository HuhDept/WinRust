use super::*;

pub(crate) fn draw_item(item: &DrawItem) {
    let d = dpi(item.hwnd);
    let f = resources(d);
    let selected = item.state & 1 != 0;
    let disabled = item.state & 4 != 0;
    let focused = item.state & 0x10 != 0;
    let hot = item.state & 0x40 != 0;
    if item.ctl_type == 4 {
        let background = unsafe { CreateSolidBrush(rgb(31, 30, 54)) };
        unsafe {
            FillRect(item.dc, &item.rect, background);
            DeleteObject(background);
        }
        let r = item.rect;
        let (top, bottom, border) = if disabled {
            (rgb(48, 57, 72), rgb(37, 44, 59), rgb(65, 77, 93))
        } else if item.ctl_id == 103 || item.ctl_id == 104 {
            (
                if hot {
                    rgb(85, 164, 218)
                } else {
                    rgb(61, 131, 190)
                },
                rgb(43, 83, 151),
                rgb(120, 196, 241),
            )
        } else {
            (
                if hot {
                    rgb(68, 91, 117)
                } else {
                    rgb(48, 65, 88)
                },
                rgb(34, 48, 68),
                BORDER,
            )
        };
        glass(item.dc, r, scale(d, 18), top, bottom, border);
        let label = window_text(item.hwnd);
        text(
            item.dc,
            &label,
            r,
            f.normal,
            if disabled { MUTED } else { TEXT },
            0x1 | 0x4 | 0x20,
        );
        if focused {
            unsafe {
                DrawFocusRect(item.dc, &r);
            }
        }
    } else if item.ctl_type == 3 {
        let r = item.rect;
        let fill = unsafe { CreateSolidBrush(if selected { rgb(51, 88, 123) } else { FIELD }) };
        unsafe {
            FillRect(item.dc, &r, fill);
            DeleteObject(fill);
        }
        let label = if item.item_id == u32::MAX {
            window_text(item.hwnd)
        } else {
            let len = unsafe { SendMessageW(item.hwnd, 0x0149, item.item_id as usize, 0) };
            if !(0..4096).contains(&len) {
                String::new()
            } else {
                let mut buf = vec![0u16; len as usize + 1];
                unsafe {
                    SendMessageW(
                        item.hwnd,
                        0x0148,
                        item.item_id as usize,
                        buf.as_mut_ptr() as isize,
                    );
                }
                String::from_utf16_lossy(&buf[..len as usize])
            }
        };
        let r = rect(r.left + scale(d, 9), r.top, r.right, r.bottom);
        text(
            item.dc,
            &label,
            r,
            f.normal,
            if disabled { MUTED } else { TEXT },
            0x4 | 0x20 | 0x8000,
        );
    }
}
fn window_text(hwnd: Handle) -> String {
    unsafe {
        let n = GetWindowTextLengthW(hwnd).clamp(0, 4096) as usize;
        let mut buf = vec![0; n + 1];
        GetWindowTextW(hwnd, buf.as_mut_ptr(), buf.len() as i32);
        String::from_utf16_lossy(&buf[..n])
    }
}
#[link(name = "user32")]
unsafe extern "system" {
    fn DrawFocusRect(dc: Handle, rect: *const Rect) -> i32;
}

pub(crate) fn control_color(hwnd: Handle, dc: Handle, edit: bool) -> Handle {
    let f = resources(dpi(hwnd));
    unsafe {
        SetTextColor(dc, if edit { TEXT } else { MUTED });
        SetBkMode(dc, if edit { 2 } else { 1 });
        if edit {
            SetBkColor(dc, FIELD);
            f.field
        } else {
            GetStockObject(5)
        }
    }
}
#[link(name = "gdi32")]
unsafe extern "system" {
    fn SetBkColor(dc: Handle, color: Color) -> Color;
}

#[link(name = "comctl32")]
unsafe extern "system" {
    pub(super) fn SetWindowSubclass(
        hwnd: Handle,
        proc: Option<unsafe extern "system" fn(Handle, u32, usize, isize, usize, usize) -> isize>,
        id: usize,
        data: usize,
    ) -> i32;
    fn DefSubclassProc(hwnd: Handle, msg: u32, w: usize, l: isize) -> isize;
    fn RemoveWindowSubclass(
        hwnd: Handle,
        proc: Option<unsafe extern "system" fn(Handle, u32, usize, isize, usize, usize) -> isize>,
        id: usize,
    ) -> i32;
}
#[link(name = "user32")]
unsafe extern "system" {
    fn GetDC(hwnd: Handle) -> Handle;
    fn GetWindowDC(hwnd: Handle) -> Handle;
    fn ReleaseDC(hwnd: Handle, dc: Handle) -> i32;
    fn FrameRect(dc: Handle, rect: *const Rect, brush: Handle) -> i32;
}
#[link(name = "gdi32")]
unsafe extern "system" {
    fn MoveToEx(dc: Handle, x: i32, y: i32, old: *mut Point) -> i32;
    fn LineTo(dc: Handle, x: i32, y: i32) -> i32;
}

// Paint the native combo's arrow and border after Windows paints the control.
// Keyboard navigation, accessibility and the dropdown remain native.
pub(super) unsafe extern "system" fn combo_subclass(
    hwnd: Handle,
    msg: u32,
    w: usize,
    l: isize,
    id: usize,
    _: usize,
) -> isize {
    unsafe {
        if msg == 0x0082 {
            RemoveWindowSubclass(hwnd, Some(combo_subclass), id);
        }
        let result = DefSubclassProc(hwnd, msg, w, l);
        let d = dpi(hwnd);
        let s = |n| scale(d, n);
        if msg == 0x000f {
            let dc = GetDC(hwnd);
            let mut r = Rect::default();
            GetClientRect(hwnd, &mut r);
            let arrow = rect(r.right - s(30), r.top, r.right, r.bottom);
            gradient(dc, arrow, rgb(43, 65, 88), rgb(29, 45, 65));
            let pen = CreatePen(0, s(2).max(1), rgb(193, 219, 239));
            let old = SelectObject(dc, pen);
            let x = r.right - s(15);
            let y = (r.top + r.bottom) / 2;
            MoveToEx(dc, x - s(5), y - s(2), std::ptr::null_mut());
            LineTo(dc, x, y + s(3));
            LineTo(dc, x + s(5), y - s(2));
            SelectObject(dc, old);
            DeleteObject(pen);
            ReleaseDC(hwnd, dc);
        } else if msg == 0x0085 {
            let dc = GetWindowDC(hwnd);
            let mut r = Rect::default();
            GetWindowRect(hwnd, &mut r);
            let mut frame = rect(0, 0, r.right - r.left, r.bottom - r.top);
            let brush = CreateSolidBrush(BORDER);
            for _ in 0..s(2).max(1) {
                FrameRect(dc, &frame, brush);
                frame.left += 1;
                frame.top += 1;
                frame.right -= 1;
                frame.bottom -= 1;
            }
            DeleteObject(brush);
            ReleaseDC(hwnd, dc);
        }
        result
    }
}
