//! Colours, the painter and the small controls.
use super::*;
use windows_sys::Win32::Graphics::GdiPlus::GdipFillEllipse;

/// The installer window's accent, a calm warm coral-rust. It shadows the crate's lime one, which the update windows keep.
pub(crate) const ACCENT: u32 = rgb(224, 90, 71);
pub(crate) const SURFACE: u32 = rgb(24, 24, 26); // main matte dark window canvas
pub(crate) const PANEL_DARK: u32 = rgb(30, 30, 33); // preview container and modal backdrop
pub(crate) const CARD: u32 = rgb(35, 35, 38); // sidebar cards, tab bar, modal cells
pub(crate) const CARD_HOT: u32 = rgb(44, 44, 48);
pub(crate) const CARD_LINE: u32 = rgb(54, 54, 58);

// ---------- drawing ----------
//
// One back buffer per paint: GDI+ for the anti-aliased shapes, then GDI (ClearType) for text on top.

pub(crate) fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// COLORREF (0x00BBGGRR) + alpha -> GDI+ ARGB.
pub(crate) const fn argb(c: u32, a: u8) -> u32 {
    (a as u32) << 24 | (c & 255) << 16 | (c >> 8 & 255) << 8 | (c >> 16 & 255)
}

pub(crate) fn lerp(a: u32, b: u32, t: f32) -> u32 {
    let m = |sh: u32| (((a >> sh & 255) as f32) * (1.0 - t) + ((b >> sh & 255) as f32) * t) as u32;
    m(0) | m(8) << 8 | m(16) << 16
}

pub(crate) type Box4 = [f32; 4]; // left, top, right, bottom in logical px

pub(crate) struct Ui {
    pub(crate) dc: HDC,
    pub(crate) g: *mut GpGraphics,
    pub(crate) s: f32,
}
impl Ui {
    pub(crate) fn px(&self, v: f32) -> i32 {
        (v * self.s).round() as i32
    }
    pub(crate) unsafe fn shape(&self, b: Box4, rad: f32, color: u32) {
        let (s, mut path) = (self.s, null_mut::<GpPath>());
        let (x, y, w, h) = (b[0] * s, b[1] * s, (b[2] - b[0]) * s, (b[3] - b[1]) * s);
        let d = (rad * 2.0 * s).min(h).min(w).max(0.01);
        GdipCreatePath(FillModeAlternate, &mut path);
        GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
        GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
        GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
        GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
        GdipClosePathFigure(path);
        let mut br = null_mut::<GpSolidFill>();
        GdipCreateSolidFill(color, &mut br);
        GdipFillPath(self.g, br as *mut GpBrush, path);
        GdipDeleteBrush(br as *mut GpBrush);
        GdipDeletePath(path);
    }
    pub(crate) unsafe fn circle(&self, cx: f32, cy: f32, r: f32, color: u32) {
        let mut br = null_mut::<GpSolidFill>();
        GdipCreateSolidFill(color, &mut br);
        let d = r * 2.0 * self.s;
        GdipFillEllipse(self.g, br as *mut GpBrush, (cx - r) * self.s, (cy - r) * self.s, d, d);
        GdipDeleteBrush(br as *mut GpBrush);
    }
    /// Rounded box with a 1 px outline (`line` == `fill` for none).
    pub(crate) unsafe fn round(&self, b: Box4, rad: f32, fill: u32, line: u32) {
        if line != fill {
            self.shape(b, rad, argb(line, 255));
            let i = 1.0 / self.s;
            self.shape([b[0] + i, b[1] + i, b[2] - i, b[3] - i], (rad - i).max(0.0), argb(fill, 255));
        } else {
            self.shape(b, rad, argb(fill, 255));
        }
    }
    /// A box filled from its top left to its bottom right corner.
    pub(crate) unsafe fn gradient(&self, b: Box4, from: u32, to: u32) {
        let r = RectF { X: b[0] * self.s, Y: b[1] * self.s, Width: (b[2] - b[0]) * self.s, Height: (b[3] - b[1]) * self.s };
        let mut br = null_mut::<GpLineGradient>();
        GdipCreateLineBrushFromRect(&r, argb(from, 255), argb(to, 255), LinearGradientModeForwardDiagonal, WrapModeTileFlipXY, &mut br);
        GdipFillRectangle(self.g, br as *mut GpBrush, r.X, r.Y, r.Width, r.Height);
        GdipDeleteBrush(br as *mut GpBrush);
    }
    pub(crate) unsafe fn polygon(&self, pts: &[(f32, f32)], color: u32) {
        let p = self.points(pts);
        let mut br = null_mut::<GpSolidFill>();
        GdipCreateSolidFill(color, &mut br);
        GdipFillPolygon(self.g, br as *mut GpBrush, p.as_ptr(), p.len() as i32, FillModeAlternate);
        GdipDeleteBrush(br as *mut GpBrush);
    }
    pub(crate) unsafe fn polyline(&self, pts: &[(f32, f32)], width: f32, color: u32) {
        let p = self.points(pts);
        let mut pen = null_mut::<GpPen>();
        GdipCreatePen1(color, width * self.s, UnitPixel, &mut pen);
        GdipDrawLines(self.g, pen, p.as_ptr(), p.len() as i32);
        GdipDeletePen(pen);
    }
    pub(crate) fn points(&self, pts: &[(f32, f32)]) -> Vec<PointF> {
        pts.iter().map(|&(x, y)| PointF { X: x * self.s, Y: y * self.s }).collect()
    }
    pub(crate) unsafe fn font(&self, size: f32, weight: i32, face: &str) -> HFONT {
        CreateFontW(-self.px(size), 0, 0, 0, weight, 0, 0, 0, 1, 0, 0, 5, 0, wide(face).as_ptr())
    }
    pub(crate) unsafe fn text_in(&self, s: &str, b: Box4, size: f32, weight: i32, color: u32, flags: u32, face: &str) {
        let f = self.font(size, weight, face);
        let of = SelectObject(self.dc, f);
        SetTextColor(self.dc, color);
        SetBkMode(self.dc, TRANSPARENT as i32);
        let mut r = RECT { left: self.px(b[0]), top: self.px(b[1]), right: self.px(b[2]), bottom: self.px(b[3]) };
        DrawTextW(self.dc, wide(s).as_ptr(), -1, &mut r, flags | DT_NOPREFIX);
        SelectObject(self.dc, of);
        DeleteObject(f);
    }
    pub(crate) unsafe fn text(&self, s: &str, b: Box4, size: f32, weight: i32, color: u32, flags: u32) {
        self.text_in(s, b, size, weight, color, flags, winrust_common::style::sans_face());
    }
}

/// A button: `kind` 0 = primary (accent), 1 = secondary (outlined), 2 = danger (red), 3 = disabled.
pub(crate) unsafe fn button(ui: &Ui, b: Box4, label: &str, kind: u8, hot: bool) {
    let (fill, line, fg, wt) = match kind {
        0 => (ACCENT, ACCENT, ON_ACCENT, 600),
        1 => (CARD, CARD_LINE, TEXT, 500),
        2 => (BAD, BAD, rgb(255, 255, 255), 600),
        _ => (rgb(44, 44, 46), rgb(52, 52, 56), lerp(DIM, SURFACE, 0.25), 500),
    };
    let (fill, line) = if hot && kind != 3 { (lerp(fill, rgb(255, 255, 255), 0.1), lerp(line, rgb(255, 255, 255), 0.18)) } else { (fill, line) };
    ui.round(b, 6.0, fill, line);
    ui.text(label, b, 13.5, wt, fg, DT_CENTER | DT_VCENTER | DT_SINGLELINE | DT_END_ELLIPSIS);
}

/// Fluent-style on/off toggle switch (static convenience wrapper).
pub(crate) unsafe fn switch(ui: &Ui, b: Box4, on: bool, dim: bool) {
    switch_anim(ui, b, if on { 1.0 } else { 0.0 }, dim);
}

/// Animated Fluent-style on/off toggle switch (`t`: 0.0 = off, 1.0 = on) with crisp circular knob.
pub(crate) unsafe fn switch_anim(ui: &Ui, b: Box4, t: f32, dim: bool) {
    let t = t.clamp(0.0, 1.0);
    let e = t * t * (3.0 - 2.0 * t);
    let h = b[3] - b[1];
    let fill_off = rgb(38, 38, 42);
    let fill_on = if dim { lerp(ACCENT, PANEL_DARK, 0.5) } else { ACCENT };
    let line_off = if dim { rgb(66, 66, 72) } else { rgb(112, 112, 120) };
    let thumb_off = if dim { rgb(118, 118, 124) } else { rgb(196, 196, 204) };
    let fill = lerp(fill_off, fill_on, e);
    let line = lerp(line_off, fill_on, e);
    let thumb = lerp(thumb_off, rgb(255, 255, 255), e);
    ui.round(b, h / 2.0, fill, line);
    let cy = (b[1] + b[3]) / 2.0;
    let r = (h * 0.5 - 3.6) + 0.6 * e;
    let left_cx = b[0] + h * 0.5;
    let right_cx = b[2] - h * 0.5;
    let cx = left_cx + (right_cx - left_cx) * e;
    ui.circle(cx, cy, r, argb(thumb, 255));
}

/// Unified Fluent rounded-square checkbox badge with mathematically centered draw-on checkmark.
pub(crate) unsafe fn check_badge(ui: &Ui, b: Box4, t: f32) {
    let t = t.clamp(0.0, 1.0);
    let fill = lerp(rgb(36, 36, 40), ACCENT, t);
    let border = lerp(rgb(112, 112, 120), ACCENT, t);
    ui.round(b, 4.0, fill, border);
    if t > 0.2 {
        let p = ((t - 0.2) / 0.8).clamp(0.0, 1.0);
        let (cx, cy) = ((b[0] + b[2]) / 2.0, (b[1] + b[3]) / 2.0);
        let sz = (b[2] - b[0]).min(b[3] - b[1]);
        let p0 = (cx - 0.25 * sz, cy + 0.02 * sz);
        let p1 = (cx - 0.05 * sz, cy + 0.22 * sz);
        let p2 = (cx + 0.27 * sz, cy - 0.18 * sz);
        let col = argb(rgb(255, 255, 255), (p * 255.0).round() as u8);
        if p <= 0.42 {
            let f = p / 0.42;
            let mid = (p0.0 + (p1.0 - p0.0) * f, p0.1 + (p1.1 - p0.1) * f);
            ui.polyline(&[p0, mid], 1.8, col);
        } else {
            let f = (p - 0.42) / 0.58;
            let end = (p1.0 + (p2.0 - p1.0) * f, p1.1 + (p2.1 - p1.1) * f);
            ui.polyline(&[p0, p1, end], 1.8, col);
        }
    }
}

/// The colour of a component's picture.
pub(crate) fn tile_color(name: &str) -> u32 {
    match name {
        "rust-search" => rgb(10, 132, 255),
        "rtaskmgr-win32" => rgb(48, 209, 88),
        "topbar" => rgb(94, 92, 230),
        "rust-explorer" | "rust-explorer-app" => rgb(255, 159, 10),
        "wiztree" => rgb(191, 90, 242),
        "photoview" => rgb(255, 55, 95),
        "rust-shortcuts" => rgb(50, 173, 230),
        "wintools" => rgb(48, 176, 199),
        "debloat" => rgb(100, 210, 255),
        "purge" => rgb(255, 69, 58),
        _ => rgb(142, 142, 147),
    }
}

pub(crate) fn names(v: &[usize]) -> String {
    v.iter().map(|&i| PLUGINS[i].title.get()).collect::<Vec<_>>().join(", ")
}
