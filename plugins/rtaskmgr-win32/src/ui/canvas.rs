use std::ptr::null_mut;
use winapi::shared::windef::{HBRUSH, HDC, HGDIOBJ, POINT};
use winapi::um::{wingdi::*, winuser::*};
use super::{Font, Fonts, R, Rgb, Theme};

/// Контекст рисования: DC + масштаб + тема + шрифты.
pub struct G<'a> {
    pub dc: HDC,
    /// The window itself, as far as it has to be painted.
    pub seen: HDC,
    pub s: f64,
    pub th: Theme,
    pub gdiplus: &'a super::GdiPlus,
    pub fonts: &'a Fonts,
}

impl<'a> G<'a> {
    pub fn dp(&self, logical: i32) -> i32 { self.px(logical as f64) }
    pub fn dpi(&self) -> i32 { self.dp(96) }

    pub fn px(&self, v: f64) -> i32 {
        (v * self.s).round() as i32
    }

    /// Is any of this painted now? The rest would be drawn for nothing.
    pub fn shown(&self, r: R) -> bool {
        self.seen.is_null() || unsafe { RectVisible(self.seen, &r.rc()) != 0 }
    }

    pub fn fill(&self, r: R, c: Rgb) {
        unsafe {
            let prev = SetDCBrushColor(self.dc, c.c());
            FillRect(self.dc, &r.rc(), GetStockObject(DC_BRUSH as i32) as HBRUSH);
            SetDCBrushColor(self.dc, prev);
        }
    }

    pub fn frame(&self, r: R, c: Rgb) {
        unsafe {
            let prev = SetDCBrushColor(self.dc, c.c());
            FrameRect(self.dc, &r.rc(), GetStockObject(DC_BRUSH as i32) as HBRUSH);
            SetDCBrushColor(self.dc, prev);
        }
    }

    pub fn hline(&self, x0: i32, x1: i32, y: i32, c: Rgb) {
        self.fill(R::new(x0, y, x1, y + 1.max(self.px(1.0) / 2)), c)
    }

    pub fn vline(&self, x: i32, y0: i32, y1: i32, c: Rgb) {
        self.fill(R::new(x, y0, x + 1.max(self.px(1.0) / 2), y1), c)
    }

    pub fn round(&self, r: R, diameter: i32, color: Rgb, border: Option<Rgb>) {
        if r.w() <= 0 || r.h() <= 0 { return; }
        let corner = if self.th.square { 0 } else { diameter };
        let paint = |r: R, d, c| {
            if d <= 0 {
                self.fill(r, c);
            } else if !self.smooth(|canvas| canvas.rounded(r, d, c)) {
                unsafe {
                    let brush = CreateSolidBrush(c.c());
                    let ob = SelectObject(self.dc, brush.cast());
                    let op = SelectObject(self.dc, GetStockObject(NULL_PEN as i32));
                    RoundRect(self.dc, r.l, r.t, r.r + 1, r.b + 1, d, d);
                    SelectObject(self.dc, ob);
                    SelectObject(self.dc, op);
                    DeleteObject(brush.cast());
                }
            }
        };
        if let Some(edge) = border {
            paint(r, corner, edge);
            paint(r.inset(1), corner - 2, color);
        } else {
            paint(r, corner, color);
        }
        let rc = windows_sys::Win32::Foundation::RECT { left: r.l, top: r.t, right: r.r, bottom: r.b };
        if !self.th.contrast { unsafe { winrust_common::style::finish(self.dc.cast(), rc, color.c(), corner) }; }
    }

    /// Только контур скруглённого прямоугольника (рамка фокуса): GDI+ сглаживает углы, GDI — запасной путь.
    pub fn round_frame(&self, r: R, diameter: i32, color: Rgb, width: i32) {
        if r.w() <= 0 || r.h() <= 0 { return; }
        let corner = if self.th.square { 0 } else { diameter };
        if corner > 0 && self.smooth(|canvas| canvas.rounded_stroke(r, corner, color, width.max(1) as f32)) {
            return;
        }
        unsafe {
            let pen = CreatePen(PS_SOLID as i32, width.max(1), color.c());
            let ob = SelectObject(self.dc, GetStockObject(NULL_BRUSH as i32));
            let op = SelectObject(self.dc, pen as HGDIOBJ);
            RoundRect(self.dc, r.l, r.t, r.r + 1, r.b + 1, corner, corner);
            SelectObject(self.dc, ob);
            SelectObject(self.dc, op);
            DeleteObject(pen as HGDIOBJ);
        }
    }

    /// Текст в прямоугольнике. `flags` — DT_*; по умолчанию слева, по центру по вертикали, с многоточием.
    /// Рисуется DirectWrite по выбранному HFONT (Segoe UI Variable с настоящими начертаниями и ClearType, как в Windows 11);
    /// при недоступности Direct2D общий помощник сам откатывается на GDI DrawTextW.
    pub fn text_in(&self, r: R, s: &str, f: Font, c: Rgb, flags: u32) {
        if s.is_empty() || r.w() <= 0 || r.h() <= 0 {
            return;
        }
        let wr = windows_sys::Win32::Foundation::RECT { left: r.l, top: r.t, right: r.r, bottom: r.b };
        unsafe {
            let old = SelectObject(self.dc, self.fonts.get(f) as HGDIOBJ);
            // Режим фона и цвет нужны только запасному пути GDI DrawTextW.
            SetBkMode(self.dc, TRANSPARENT as i32);
            SetTextColor(self.dc, c.c());
            winrust_common::dwrite::draw_text(self.dc.cast(), s, wr, c.c(), flags | DT_NOPREFIX);
            SelectObject(self.dc, old);
        }
    }

    pub fn text(&self, r: R, s: &str, f: Font, c: Rgb) {
        self.text_in(r, s, f, c, DT_LEFT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS)
    }

    pub fn text_right(&self, r: R, s: &str, f: Font, c: Rgb) {
        self.text_in(r, s, f, c, DT_RIGHT | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS)
    }

    pub fn text_center(&self, r: R, s: &str, f: Font, c: Rgb) {
        self.text_in(r, s, f, c, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS)
    }

    /// Высота текста с переносом по словам при заданной ширине; слово длиннее строки (путь) тоже переносится.
    pub fn wrap_h(&self, s: &str, f: Font, w: i32) -> i32 {
        unsafe {
            let old = SelectObject(self.dc, self.fonts.get(f) as HGDIOBJ);
            let (_, h) = winrust_common::dwrite::measure_text(self.dc.cast(), s, w.max(10), DT_WORDBREAK | DT_EDITCONTROL | DT_NOPREFIX);
            SelectObject(self.dc, old);
            h
        }
    }

    pub fn text_wrapped(&self, r: R, s: &str, f: Font, c: Rgb) {
        self.text_in(r, s, f, c, DT_LEFT | DT_TOP | DT_WORDBREAK | DT_EDITCONTROL);
    }

    pub fn text_w(&self, s: &str, f: Font) -> i32 {
        if s.is_empty() {
            return 0;
        }
        unsafe {
            let old = SelectObject(self.dc, self.fonts.get(f) as HGDIOBJ);
            let (w, _) = winrust_common::dwrite::measure_text(self.dc.cast(), s, 0, DT_SINGLELINE | DT_NOPREFIX);
            SelectObject(self.dc, old);
            w
        }
    }

    /// Символ из шрифта значков по центру прямоугольника.
    pub fn glyph(&self, r: R, ch: char, c: Rgb, small: bool) {
        let mut b = [0u8; 4];
        self.text_center(r, ch.encode_utf8(&mut b), if small { Font::IconsSm } else { Font::Icons }, c);
    }

    pub fn polyline(&self, pts: &[POINT], c: Rgb, width: i32) {
        if pts.len() < 2 {
            return;
        }
        unsafe {
            let pen = CreatePen(PS_SOLID as i32, width, c.c());
            let old = SelectObject(self.dc, pen as HGDIOBJ);
            Polyline(self.dc, pts.as_ptr(), pts.len() as i32);
            SelectObject(self.dc, old);
            DeleteObject(pen as HGDIOBJ);
        }
    }

    pub fn polygon(&self, pts: &[POINT], c: Rgb) {
        if pts.len() < 3 {
            return;
        }
        unsafe {
            let brush = CreateSolidBrush(c.c());
            let (ob, op) = (SelectObject(self.dc, brush as HGDIOBJ), SelectObject(self.dc, GetStockObject(NULL_PEN as i32)));
            Polygon(self.dc, pts.as_ptr(), pts.len() as i32);
            SelectObject(self.dc, ob);
            SelectObject(self.dc, op);
            DeleteObject(brush as HGDIOBJ);
        }
    }

    pub fn icon(&self, hicon: isize, x: i32, y: i32, size: i32) {
        if hicon != 0 {
            unsafe { DrawIconEx(self.dc, x, y, hicon as _, size, size, 0, null_mut(), 3 /*DI_NORMAL*/) };
        }
    }

    pub fn clip(&self, r: R) {
        unsafe {
            let rgn = CreateRectRgn(r.l, r.t, r.r, r.b);
            SelectClipRgn(self.dc, rgn);
            DeleteObject(rgn as HGDIOBJ);
        }
    }

    pub fn unclip(&self) {
        unsafe { SelectClipRgn(self.dc, null_mut()) };
    }

    /// Intersects `r` with the current DC clip region and restores the previous clip on return.
    pub fn with_clip(&self, r: R, f: impl FnOnce()) {
        let saved = unsafe {
            let s = SaveDC(self.dc);
            IntersectClipRect(self.dc, r.l, r.t, r.r, r.b);
            s
        };
        f();
        if saved != 0 {
            unsafe { RestoreDC(self.dc, saved) };
        }
    }
}
