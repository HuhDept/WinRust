use crate::native::*;
use std::cell::RefCell;

type Color = u32;
const fn rgb(r: u32, g: u32, b: u32) -> Color {
    r | (g << 8) | (b << 16)
}
const TEXT: Color = rgb(232, 241, 252);
const MUTED: Color = rgb(157, 179, 202);
const FIELD: Color = rgb(23, 36, 54);
const BORDER: Color = rgb(75, 101, 129);
const ACCENT: Color = rgb(119, 213, 255);

#[repr(C)]
struct Margin {
    left: i32,
    right: i32,
    top: i32,
    bottom: i32,
}
#[repr(C)]
struct Vertex {
    x: i32,
    y: i32,
    r: u16,
    g: u16,
    b: u16,
    a: u16,
}
#[repr(C)]
struct GradientRect {
    upper: u32,
    lower: u32,
}
#[repr(C)]
pub struct DrawItem {
    pub ctl_type: u32,
    pub ctl_id: u32,
    pub item_id: u32,
    pub action: u32,
    pub state: u32,
    pub hwnd: Handle,
    pub dc: Handle,
    pub rect: Rect,
    pub data: usize,
}

#[link(name = "dwmapi")]
unsafe extern "system" {
    fn DwmSetWindowAttribute(hwnd: Handle, attr: u32, value: *const u32, size: u32) -> i32;
    fn DwmExtendFrameIntoClientArea(hwnd: Handle, margins: *const Margin) -> i32;
}
#[link(name = "msimg32")]
unsafe extern "system" {
    fn GradientFill(
        dc: Handle,
        vertices: *const Vertex,
        count: u32,
        mesh: *const GradientRect,
        meshes: u32,
        mode: u32,
    ) -> i32;
}
#[link(name = "gdi32")]
unsafe extern "system" {
    fn CreateRoundRectRgn(l: i32, t: i32, r: i32, b: i32, w: i32, h: i32) -> Handle;
    fn SelectClipRgn(dc: Handle, rgn: Handle) -> i32;
    fn CreatePen(style: i32, width: i32, color: Color) -> Handle;
    fn SelectObject(dc: Handle, object: Handle) -> Handle;
    fn RoundRect(dc: Handle, l: i32, t: i32, r: i32, b: i32, w: i32, h: i32) -> i32;
    fn CreateFontW(
        height: i32,
        width: i32,
        escapement: i32,
        orientation: i32,
        weight: i32,
        italic: u32,
        underline: u32,
        strike: u32,
        charset: u32,
        out: u32,
        clip: u32,
        quality: u32,
        pitch: u32,
        face: *const u16,
    ) -> Handle;
}
#[link(name = "user32")]
unsafe extern "system" {
    pub fn GetDpiForWindow(hwnd: Handle) -> u32;
    pub fn GetDpiForSystem() -> u32;
    pub fn SetProcessDpiAwarenessContext(context: Handle) -> i32;
    fn GetClientRect(hwnd: Handle, rect: *mut Rect) -> i32;
    pub fn AdjustWindowRectExForDpi(
        rect: *mut Rect,
        style: u32,
        menu: i32,
        ex: u32,
        dpi: u32,
    ) -> i32;
    fn FillRect(dc: Handle, rect: *const Rect, brush: Handle) -> i32;
}
#[link(name = "uxtheme")]
unsafe extern "system" {
    fn SetWindowTheme(hwnd: Handle, app: *const u16, id: *const u16) -> i32;
}

#[derive(Clone, Copy)]
pub struct Resources {
    pub normal: Handle,
    pub small: Handle,
    pub title: Handle,
    pub heading: Handle,
    pub field: Handle,
}
thread_local! { static CACHE: RefCell<Vec<(u32, Resources)>> = const { RefCell::new(Vec::new()) }; }

pub fn scale(dpi: u32, n: i32) -> i32 {
    (n * dpi as i32 + 48) / 96
}
pub fn dpi(hwnd: Handle) -> u32 {
    unsafe { GetDpiForWindow(hwnd) }.max(96)
}
pub fn enable_dpi() {
    unsafe {
        SetProcessDpiAwarenessContext(-4);
    }
}
fn font(dpi: u32, size: i32, weight: i32) -> Handle {
    unsafe {
        CreateFontW(
            -scale(dpi, size),
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            1,
            0,
            0,
            5,
            0,
            wide("Segoe UI").as_ptr(),
        )
    }
}
pub fn resources(dpi: u32) -> Resources {
    CACHE.with(|c| {
        let mut c = c.borrow_mut();
        if let Some((_, r)) = c.iter().find(|(d, _)| *d == dpi) {
            return *r;
        }
        let r = Resources {
            normal: font(dpi, 15, 400),
            small: font(dpi, 13, 400),
            title: font(dpi, 29, 600),
            heading: font(dpi, 19, 600),
            field: unsafe { CreateSolidBrush(FIELD) },
        };
        c.push((dpi, r));
        r
    })
}
pub fn apply(hwnd: Handle) {
    unsafe {
        let dark = 1u32;
        let mica = 2u32;
        let rounded = 2u32;
        let border = rgb(54, 77, 102);
        DwmSetWindowAttribute(hwnd, 20, &dark, 4);
        DwmSetWindowAttribute(hwnd, 38, &mica, 4);
        DwmSetWindowAttribute(hwnd, 33, &rounded, 4);
        DwmSetWindowAttribute(hwnd, 34, &border, 4);
        let m = Margin {
            left: -1,
            right: -1,
            top: -1,
            bottom: -1,
        };
        DwmExtendFrameIntoClientArea(hwnd, &m);
    }
}
pub fn dark_control(hwnd: Handle) {
    unsafe {
        SetWindowTheme(hwnd, wide("DarkMode_CFD").as_ptr(), std::ptr::null());
        SetWindowSubclass(hwnd, Some(combo_subclass), 1, 0);
    }
}
fn rect(l: i32, t: i32, r: i32, b: i32) -> Rect {
    Rect {
        left: l,
        top: t,
        right: r,
        bottom: b,
    }
}
fn vertex(x: i32, y: i32, c: Color) -> Vertex {
    Vertex {
        x,
        y,
        r: ((c & 255) << 8) as u16,
        g: (((c >> 8) & 255) << 8) as u16,
        b: (((c >> 16) & 255) << 8) as u16,
        a: 0,
    }
}
fn gradient(dc: Handle, r: Rect, top: Color, bottom: Color) {
    if r.right <= r.left || r.bottom <= r.top {
        return;
    }
    unsafe {
        let v = [
            vertex(r.left, r.top, top),
            vertex(r.right, r.bottom, bottom),
        ];
        GradientFill(
            dc,
            v.as_ptr(),
            2,
            &GradientRect { upper: 0, lower: 1 },
            1,
            1,
        );
    }
}
fn glass(dc: Handle, r: Rect, radius: i32, top: Color, bottom: Color, border: Color) {
    unsafe {
        let region = CreateRoundRectRgn(r.left, r.top, r.right + 1, r.bottom + 1, radius, radius);
        SelectClipRgn(dc, region);
        gradient(dc, r, top, bottom);
        SelectClipRgn(dc, 0);
        DeleteObject(region);
        let pen = CreatePen(0, 1, border);
        let old_pen = SelectObject(dc, pen);
        let old_brush = SelectObject(dc, GetStockObject(5));
        RoundRect(dc, r.left, r.top, r.right, r.bottom, radius, radius);
        SelectObject(dc, old_brush);
        SelectObject(dc, old_pen);
        DeleteObject(pen);
    }
}
fn text(dc: Handle, s: &str, r: Rect, font: Handle, color: Color, flags: u32) {
    unsafe {
        let old = SelectObject(dc, font);
        SetBkMode(dc, 1);
        SetTextColor(dc, color);
        let w = wide(s);
        let mut r = r;
        DrawTextW(dc, w.as_ptr(), -1, &mut r, flags);
        SelectObject(dc, old);
    }
}
pub fn paint(hwnd: Handle) {
    unsafe {
        let d = dpi(hwnd);
        let s = |n| scale(d, n);
        let f = resources(d);
        let mut client = Rect::default();
        GetClientRect(hwnd, &mut client);
        let mut p = Paint::default();
        let dc = BeginPaint(hwnd, &mut p);
        gradient(dc, client, rgb(20, 35, 54), rgb(32, 29, 55));
        let r = |l, t, rr, b| rect(s(l), s(t), s(rr), s(b));
        glass(
            dc,
            r(24, 22, 72, 70),
            s(19),
            rgb(69, 139, 186),
            rgb(46, 75, 129),
            rgb(115, 192, 232),
        );
        // Microphone glyph
        glass(
            dc,
            r(44, 30, 53, 48),
            s(9),
            rgb(223, 247, 255),
            rgb(133, 216, 255),
            ACCENT,
        );
        let pen = CreatePen(0, s(2).max(1), rgb(214, 243, 255));
        let old = SelectObject(dc, pen);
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
        Arc(dc, s(39), s(35), s(58), s(54), s(39), s(44), s(58), s(44));
        MoveToEx(dc, s(48), s(53), std::ptr::null_mut());
        LineTo(dc, s(48), s(59));
        MoveToEx(dc, s(43), s(59), std::ptr::null_mut());
        LineTo(dc, s(54), s(59));
        SelectObject(dc, old);
        DeleteObject(pen);
        text(
            dc,
            "Voice Input",
            r(85, 16, 600, 52),
            f.title,
            TEXT,
            0x20 | 0x04,
        );
        text(
            dc,
            "Локальная диктовка · Telegram TinyASR",
            r(86, 53, 680, 78),
            f.small,
            MUTED,
            0x20 | 0x04,
        );
        glass(
            dc,
            r(24, 94, 696, 244),
            s(24),
            rgb(47, 66, 87),
            rgb(32, 47, 67),
            BORDER,
        );
        glass(
            dc,
            r(24, 254, 696, 468),
            s(24),
            rgb(47, 66, 87),
            rgb(32, 47, 67),
            BORDER,
        );
        text(
            dc,
            "Модель распознавания",
            r(44, 104, 660, 132),
            f.heading,
            TEXT,
            0x20 | 0x04,
        );
        text(
            dc,
            "Модель",
            r(44, 134, 440, 154),
            f.small,
            MUTED,
            0x20 | 0x04,
        );
        text(
            dc,
            "Язык",
            r(467, 134, 670, 154),
            f.small,
            MUTED,
            0x20 | 0x04,
        );
        text(
            dc,
            "Загрузка моделей",
            r(44, 264, 670, 292),
            f.heading,
            TEXT,
            0x20 | 0x04,
        );
        text(
            dc,
            "Источник",
            r(44, 295, 670, 314),
            f.small,
            MUTED,
            0x20 | 0x04,
        );
        text(
            dc,
            "Alhoster · HTTPS URL",
            r(44, 350, 670, 369),
            f.small,
            MUTED,
            0x20 | 0x04,
        );
        text(
            dc,
            "AltHoster · HTTPS URL",
            r(44, 405, 670, 424),
            f.small,
            MUTED,
            0x20 | 0x04,
        );
        for y in [370, 425] {
            glass(dc, r(42, y, 678, y + 32), s(12), FIELD, FIELD, BORDER);
        }
        glass(
            dc,
            r(24, 480, 696, 535),
            s(20),
            rgb(36, 60, 78),
            rgb(31, 45, 68),
            BORDER,
        );
        text(dc, "●", r(41, 486, 58, 526), f.small, ACCENT, 0x20 | 0x04);
        EndPaint(hwnd, &p);
    }
}
pub fn draw_item(item: &DrawItem) {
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

pub fn control_color(hwnd: Handle, dc: Handle, edit: bool) -> Handle {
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
    fn SetWindowSubclass(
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
unsafe extern "system" fn combo_subclass(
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

#[link(name = "user32")]
unsafe extern "system" {
    fn SetWindowRgn(hwnd: Handle, region: Handle, redraw: i32) -> i32;
}

pub fn overlay_shape(hwnd: Handle) {
    unsafe {
        let d = dpi(hwnd);
        let region =
            CreateRoundRectRgn(0, 0, scale(d, 40), scale(d, 36), scale(d, 18), scale(d, 18));
        if SetWindowRgn(hwnd, region, 1) == 0 {
            DeleteObject(region);
        }
    }
}

pub fn paint_overlay(hwnd: Handle, active: bool, busy: bool) {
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
        glass(dc, rect(0, 0, s(40), s(36)), s(18), top, bottom, border);
        if busy {
            text(
                dc,
                "•••",
                rect(0, 0, s(40), s(36)),
                resources(d).normal,
                TEXT,
                0x1 | 0x4 | 0x20,
            );
        } else {
            glass(
                dc,
                rect(s(16), s(7), s(24), s(20)),
                s(7),
                rgb(235, 249, 255),
                rgb(155, 215, 244),
                ACCENT,
            );
            #[link(name = "gdi32")]
            unsafe extern "system" {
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
            Arc(dc, s(12), s(12), s(28), s(25), s(12), s(18), s(28), s(18));
            MoveToEx(dc, s(20), s(24), std::ptr::null_mut());
            LineTo(dc, s(20), s(28));
            MoveToEx(dc, s(16), s(28), std::ptr::null_mut());
            LineTo(dc, s(24), s(28));
            SelectObject(dc, old);
            DeleteObject(pen);
        }
        EndPaint(hwnd, &p);
    }
}
