use super::*;

pub(super) fn rect(l: i32, t: i32, r: i32, b: i32) -> Rect {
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
pub(super) fn gradient(dc: Handle, r: Rect, top: Color, bottom: Color) {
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
pub(super) fn glass(dc: Handle, r: Rect, radius: i32, top: Color, bottom: Color, border: Color) {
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
pub(super) fn text(dc: Handle, s: &str, r: Rect, font: Handle, color: Color, flags: u32) {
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
pub(crate) fn paint(hwnd: Handle) {
    unsafe {
        let d = dpi(hwnd);
        let s = |n| scale(d, n);
        let f = resources(d);
        let mut client = Rect::default();
        GetClientRect(hwnd, &mut client);
        let mut p = Paint::default();
        let dc = BeginPaint(hwnd, &mut p);
        gradient(dc, client, pal().bg, pal().bg);
        let r = |l, t, rr, b| rect(s(l), s(t), s(rr), s(b));
        glass(
            dc,
            r(24, 22, 72, 70),
            s(48),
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
            pal().accent,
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
            t!("Voice Input", "Voice Input", tw: "語音輸入", zh: "语音输入"),
            r(85, 16, 600, 52),
            f.title,
            pal().text,
            0x20 | 0x04,
        );
        text(
            dc,
            t!("Локальная диктовка", "Local dictation", tw: "本機聽寫", zh: "本地听写"),
            r(86, 53, 680, 78),
            f.small,
            pal().dim,
            0x20 | 0x04,
        );
        text(dc, t!("Язык интерфейса", "Interface language", tw: "介面語言", zh: "界面语言"),
            r(500, 10, 680, 32), f.small, pal().dim, 0x20 | 0x04);
        glass(
            dc,
            r(24, 94, 696, 244),
            s(24),
            style::card(),
            style::card(),
            pal().line,
        );
        glass(
            dc,
            r(24, 254, 696, 468),
            s(24),
            style::card(),
            style::card(),
            pal().line,
        );
        text(
            dc,
            t!("Модель распознавания", "Recognition model", tw: "辨識模型", zh: "识别模型"),
            r(44, 104, 660, 132),
            f.heading,
            pal().text,
            0x20 | 0x04,
        );
        text(
            dc,
            t!("Модель", "Model", tw: "模型", zh: "模型"),
            r(44, 134, 440, 154),
            f.small,
            pal().dim,
            0x20 | 0x04,
        );
        text(
            dc,
            t!("Язык диктовки", "Dictation language", tw: "聽寫語言", zh: "听写语言"),
            r(467, 134, 670, 154),
            f.small,
            pal().dim,
            0x20 | 0x04,
        );
        text(
            dc,
            t!("Загрузка моделей", "Model downloads", tw: "模型下載", zh: "模型下载"),
            r(44, 264, 670, 292),
            f.heading,
            pal().text,
            0x20 | 0x04,
        );
        text(
            dc,
            t!("Источник", "Source", tw: "來源", zh: "来源"),
            r(44, 295, 670, 314),
            f.small,
            pal().dim,
            0x20 | 0x04,
        );
        text(
            dc,
            t!("Alhoster · HTTPS URL", "Alhoster · HTTPS URL", tw: "Alhoster · HTTPS 網址", zh: "Alhoster · HTTPS 地址"),
            r(44, 350, 670, 369),
            f.small,
            pal().dim,
            0x20 | 0x04,
        );
        text(
            dc,
            t!("AltHoster · HTTPS URL", "AltHoster · HTTPS URL", tw: "AltHoster · HTTPS 網址", zh: "AltHoster · HTTPS 地址"),
            r(44, 405, 670, 424),
            f.small,
            pal().dim,
            0x20 | 0x04,
        );
        for y in [370, 425] {
            glass(dc, r(42, y, 678, y + 32), s(12), pal().bg, pal().bg, pal().line);
        }
        glass(
            dc,
            r(24, 480, 696, 535),
            s(20),
            style::card(),
            style::card(),
            pal().line,
        );
        text(dc, "●", r(41, 486, 58, 526), f.small, pal().accent, 0x20 | 0x04);
        EndPaint(hwnd, &p);
    }
}
