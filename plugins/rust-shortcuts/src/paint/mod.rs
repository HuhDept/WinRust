//! Paint an opaque Settings window in one pass, then flush text once.
use crate::{*, state::*};
use windows_sys::Win32::{Foundation::{HWND,RECT}, Graphics::{Dwm::*, Gdi::*, GdiPlus::*}};
use ui::{Ink, Theme, chrome, mix, settings_theme as theme};
mod sections;
mod list;

pub(super) unsafe fn shape(dc: HDC, r: RECT, color: u32, d: i32) {
    if r.right <= r.left || r.bottom <= r.top {
        return;
    }
    if d <= 0 {
        let b = CreateSolidBrush(color);
        FillRect(dc, &r, b);
        DeleteObject(b);
        return;
    }
    let mut g = null_mut::<GpGraphics>();
    if GdipCreateFromHDC(dc, &mut g) != 0 {
        return;
    }
    GdipSetSmoothingMode(g, SmoothingModeAntiAlias);
    let mut path = null_mut::<GpPath>();
    GdipCreatePath(FillModeAlternate, &mut path);
    let (x, y, w, h) = (r.left as f32, r.top as f32, (r.right - r.left) as f32, (r.bottom - r.top) as f32);
    let dd = (d as f32).min(w).min(h).max(1.0);
    GdipAddPathArc(path, x, y, dd, dd, 180.0, 90.0);
    GdipAddPathArc(path, x + w - dd, y, dd, dd, 270.0, 90.0);
    GdipAddPathArc(path, x + w - dd, y + h - dd, dd, dd, 0.0, 90.0);
    GdipAddPathArc(path, x, y + h - dd, dd, dd, 90.0, 90.0);
    GdipClosePathFigure(path);
    let argb = 0xFF00_0000 | (color & 0xFF) << 16 | (color & 0xFF00) | (color >> 16 & 0xFF);
    let mut br = null_mut::<GpSolidFill>();
    GdipCreateSolidFill(argb, &mut br);
    GdipFillPath(g, br as *mut GpBrush, path);
    GdipDeleteBrush(br as *mut GpBrush);
    GdipDeletePath(path);
    GdipDeleteGraphics(g);
}

pub(crate) unsafe fn frame(hwnd: HWND) {
    let t = theme();
    let set = |attr: i32, v: u32| DwmSetWindowAttribute(hwnd, attr as u32, &v as *const u32 as _, 4);
    set(DWMWA_USE_IMMERSIVE_DARK_MODE, !t.light as u32);
    set(DWMWA_BORDER_COLOR, ui::frame_color(&t));
    set(DWMWA_WINDOW_CORNER_PREFERENCE, if t.square { DWMWCP_DONOTROUND } else { DWMWCP_ROUND } as u32);
}

pub(crate) fn refresh_fonts() {
    let face = winrust_common::style::ui_face();
    APP.with_borrow_mut(|a| {
        if a.fonts[0] != 0 && a.fonts_dpi == a.dpi && a.face == face { return; }
        let new = ui::fonts(a.dpi, face);
        for f in a.fonts.into_iter().filter(|&f| f != 0) {
            unsafe { DeleteObject(f as _) };
        }
        (a.fonts, a.fonts_dpi, a.face) = (new, a.dpi, face);
    });
}

pub(crate) fn destroy_fonts() {
    APP.with_borrow_mut(|a| {
        for f in a.fonts.iter_mut() {
            if *f != 0 {
                unsafe { DeleteObject(*f as _) };
                *f = 0;
            }
        }
        a.fonts_dpi = 0;
    });
}


struct Canvas<'a> {
    a: &'a App,
    dc: HDC,
    ink: Ink,
    resets: Vec<(sc::Action, Box4)>,
    t: Theme,
    w: i32,
    h: i32,
}

impl Canvas<'_> {
    fn px(&self, x: i32) -> i32 { x * self.a.dpi / 96 }
    fn rect(&self, [l, y, r, b]: Box4) -> RECT {
        RECT { left: self.px(l), top: self.px(y), right: self.px(r), bottom: self.px(b) }
    }
    fn fill(&self, r: Box4, color: u32, d: i32) {
        unsafe { shape(self.dc, self.rect(r), color, if self.t.square { 0 } else { self.px(d) }); }
    }
    fn rule(&self, l: i32, r: i32, y: i32, bg: u32) {
        let mut line = self.rect([l, y, r, y]);
        line.bottom += 1;
        let col = if self.t.contrast { self.t.fg } else { mix(bg, self.t.fg, surface::RULE) };
        unsafe { shape(self.dc, line, col, 0); }
    }
    fn width(&self, s: &str, index: usize) -> i32 {
        unsafe {
            let old = SelectObject(self.dc, self.a.fonts[index] as _);
            let w = winrust_common::dwrite::measure_text(self.dc, s, 0, DT_SINGLELINE | DT_NOPREFIX).0;
            SelectObject(self.dc, old);
            (w * 96 + self.a.dpi - 1) / self.a.dpi
        }
    }
    fn hot(&self, h: Hit) -> bool { self.a.hover == Some(h) || self.a.focus == Some(h) }
    fn button(&mut self, h: Hit, label: &str, r: Box4, on: bool) {
        let t = self.t;
        let bg = if on || (self.hot(h) && t.contrast) { t.accent }
            else if self.hot(h) { mix(t.field(), t.fg, surface::OPTION_HOVER) } else { t.field() };
        self.fill(r, bg, diameter::CONTROL);
        let ink = if on || (self.hot(h) && t.contrast) { t.on_accent } else { t.fg };
        self.ink.body(type_scale::COMPACT, label, self.rect(r), ui::legible(ink, bg, surface::TEXT_TARGET), DT_CENTER);
        if self.a.focus == Some(h) { self.focus(r); }
    }
    fn focus(&self, [l, _, r, b]: Box4) {
        self.fill([l+space::SMALL, b-2, r-space::SMALL, b], self.t.accent, space::TIGHT);
    }
    unsafe fn caption(&mut self, hwnd: HWND, width: i32, zoomed: bool) {
        let (hot, held) = chrome::button_state(hwnd);
        for (h, r) in chrome::buttons(width, self.a.dpi) {
            let close = h == HTCLOSE && hot == h;
            if hot == h {
                let bg = if close { surface::CLOSE_HOVER } else { mix(self.t.bg, self.t.fg, surface::CAPTION_HOVER) };
                shape(self.dc, r, if held == h { mix(self.t.bg, bg, surface::CAPTION_PRESSED) } else { bg }, 0);
            }
            let glyph = chrome::glyph(h, zoomed);
            self.ink.icon(glyph_size::CAPTION, glyph, r, if close { surface::ON_CLOSE } else { self.t.fg }, DT_CENTER);
        }
    }
}

pub(crate) unsafe fn paint(hwnd: HWND) {
    refresh_fonts();
    let mut rc = RECT::default();
    GetClientRect(hwnd, &mut rc);
    let mut ps: PAINTSTRUCT = zeroed();
    let hdc = BeginPaint(hwnd, &mut ps);
    let (cw, ch) = (rc.right, rc.bottom);
    if cw > 0 && ch > 0 {
        let mem = CreateCompatibleDC(hdc);
        let bmp = CreateCompatibleBitmap(hdc, cw, ch);
        let ob = SelectObject(mem, bmp);
        let t = theme();
        shape(mem, rc, t.bg, 0);
        let zoomed = IsZoomed(hwnd) != 0;
        APP.with_borrow_mut(|a| {
            let (w, h) = (cw * 96 / a.dpi, ch * 96 / a.dpi);
            let items = visible_items(a);
            let max = scroll_bounds(&items, h).1;
            a.scroll = a.scroll.clamp(0, max);
            let mut c = Canvas { a, dc: mem, t, w, h, ink: Ink::new(rc, 1.0), resets: vec![] };
            c.sidebar();
            c.header(&items);
            c.list(&items);
            if let Some(r) = chrome::thumb(a.scroll, max, cw, ch, a.dpi) {
                shape(mem, r, t.track(), if t.square { 0 } else { r.right-r.left });
            }
            c.caption(hwnd, cw, zoomed);
            c.ink.flush(mem, rc, a.dpi, &a.fonts);
            a.reset_hits = c.resets;
        });
        BitBlt(hdc, 0, 0, cw, ch, mem, 0, 0, SRCCOPY);
        SelectObject(mem, ob);
        DeleteObject(bmp);
        DeleteDC(mem);
    }
    EndPaint(hwnd, &ps);
}
