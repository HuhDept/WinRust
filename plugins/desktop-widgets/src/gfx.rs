//! Anti-aliased GDI+ helpers in card-local DIP coordinates once the card transform is set.

use std::ptr::null_mut;
use windows_sys::Win32::Graphics::GdiPlus::*;

/// Starts GDI+ for the process (once, at startup).
pub fn start() {
    let mut token: usize = 0;
    let mut input: GdiplusStartupInput = unsafe { std::mem::zeroed() };
    input.GdiplusVersion = 1;
    unsafe { GdiplusStartup(&mut token, &input, null_mut()) };
}

/// A GDI+ ARGB colour from 0xRRGGBB and opacity.
pub fn argb(rgb: u32, a: f32) -> u32 {
    ((a.clamp(0.0, 1.0) * 255.0).round() as u32) << 24 | (rgb & 0x00FF_FFFF)
}

/// Runs `f` with the graphics transformed so `(0, 0)` is the card's top-left and units are DIP.
pub unsafe fn with_card(g: *mut GpGraphics, tx: f32, ty: f32, scale: f32, f: impl FnOnce(*mut GpGraphics)) {
    unsafe {
        let mut m: *mut Matrix = null_mut();
        if GdipCreateMatrix2(scale, 0.0, 0.0, scale, tx, ty, &mut m) != 0 || m.is_null() {
            f(g);
            return;
        }
        GdipSetWorldTransform(g, m);
        f(g);
        GdipResetWorldTransform(g);
        GdipDeleteMatrix(m);
    }
}

pub(crate) unsafe fn rr_path(x: f32, y: f32, w: f32, h: f32, r: f32) -> *mut GpPath {
    unsafe {
        let mut path: *mut GpPath = null_mut();
        if GdipCreatePath(FillModeWinding, &mut path) != 0 || path.is_null() {
            return null_mut();
        }
        let d = (r * 2.0).min(w).min(h).max(0.0);
        if d <= 0.2 {
            GdipAddPathRectangle(path, x, y, w, h);
        } else {
            GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
            GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
            GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
            GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
            GdipClosePathFigure(path);
        }
        path
    }
}

unsafe fn make_brush(color: u32) -> *mut GpSolidFill {
    unsafe {
        let mut br: *mut GpSolidFill = null_mut();
        if GdipCreateSolidFill(color, &mut br) == 0 && !br.is_null() { br } else { null_mut() }
    }
}

unsafe fn fill_path(g: *mut GpGraphics, path: *mut GpPath, color: u32) {
    unsafe {
        if path.is_null() || (color >> 24) == 0 {
            return;
        }
        let br = make_brush(color);
        if !br.is_null() {
            GdipFillPath(g, br as *mut GpBrush, path);
            GdipDeleteBrush(br as *mut GpBrush);
        }
    }
}

unsafe fn make_pen(color: u32, width: f32, round: bool) -> *mut GpPen {
    unsafe {
        let mut pen: *mut GpPen = null_mut();
        if GdipCreatePen1(color, width.max(0.4), UnitPixel, &mut pen) != 0 || pen.is_null() {
            return null_mut();
        }
        if round {
            GdipSetPenStartCap(pen, LineCapRound);
            GdipSetPenEndCap(pen, LineCapRound);
            GdipSetPenLineJoin(pen, LineJoinRound);
        }
        pen
    }
}

unsafe fn stroke_path(g: *mut GpGraphics, path: *mut GpPath, color: u32, width: f32) {
    unsafe {
        if path.is_null() || (color >> 24) == 0 {
            return;
        }
        let pen = make_pen(color, width, true);
        if !pen.is_null() {
            GdipDrawPath(g, pen, path);
            GdipDeletePen(pen);
        }
    }
}

pub unsafe fn fill_round(g: *mut GpGraphics, x: f32, y: f32, w: f32, h: f32, r: f32, color: u32) {
    unsafe {
        if w <= 0.0 || h <= 0.0 || (color >> 24) == 0 {
            return;
        }
        let path = rr_path(x, y, w, h, r);
        fill_path(g, path, color);
        if !path.is_null() {
            GdipDeletePath(path);
        }
    }
}

/// Rounded rectangle filled with a top-to-bottom two-colour gradient.
pub unsafe fn fill_round_grad(g: *mut GpGraphics, x: f32, y: f32, w: f32, h: f32, r: f32, top: u32, bottom: u32) {
    unsafe {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        let path = rr_path(x, y, w, h, r);
        if path.is_null() {
            return;
        }
        let p1 = PointF { X: x, Y: y };
        let p2 = PointF { X: x, Y: y + h };
        let mut br: *mut GpLineGradient = null_mut();
        if GdipCreateLineBrush(&p1, &p2, top, bottom, WrapModeTile, &mut br) == 0 && !br.is_null() {
            GdipFillPath(g, br as *mut GpBrush, path);
            GdipDeleteBrush(br as *mut GpBrush);
        }
        GdipDeletePath(path);
    }
}

pub unsafe fn stroke_round(g: *mut GpGraphics, x: f32, y: f32, w: f32, h: f32, r: f32, color: u32, width: f32) {
    unsafe {
        if w <= 0.0 || h <= 0.0 {
            return;
        }
        let path = rr_path(x, y, w, h, r);
        stroke_path(g, path, color, width);
        if !path.is_null() {
            GdipDeletePath(path);
        }
    }
}

pub unsafe fn fill_circle(g: *mut GpGraphics, cx: f32, cy: f32, r: f32, color: u32) {
    unsafe {
        if r <= 0.0 || (color >> 24) == 0 {
            return;
        }
        let br = make_brush(color);
        if !br.is_null() {
            GdipFillEllipse(g, br as *mut GpBrush, cx - r, cy - r, r * 2.0, r * 2.0);
            GdipDeleteBrush(br as *mut GpBrush);
        }
    }
}

pub unsafe fn stroke_circle(g: *mut GpGraphics, cx: f32, cy: f32, r: f32, width: f32, color: u32) {
    unsafe {
        if r <= 0.0 || (color >> 24) == 0 {
            return;
        }
        let pen = make_pen(color, width, false);
        if !pen.is_null() {
            GdipDrawEllipse(g, pen, cx - r, cy - r, r * 2.0, r * 2.0);
            GdipDeletePen(pen);
        }
    }
}

/// An arc of a circle, degrees clockwise from 3 o'clock, with round ends.
pub unsafe fn arc(g: *mut GpGraphics, cx: f32, cy: f32, r: f32, width: f32, color: u32, start: f32, sweep: f32) {
    unsafe {
        if r <= 0.0 || sweep.abs() < 0.05 || (color >> 24) == 0 {
            return;
        }
        let mut path: *mut GpPath = null_mut();
        if GdipCreatePath(FillModeAlternate, &mut path) != 0 || path.is_null() {
            return;
        }
        GdipAddPathArc(path, cx - r, cy - r, r * 2.0, r * 2.0, start, sweep);
        let pen = make_pen(color, width, true);
        if !pen.is_null() {
            GdipDrawPath(g, pen, path);
            GdipDeletePen(pen);
        }
        GdipDeletePath(path);
    }
}

pub unsafe fn line(g: *mut GpGraphics, x1: f32, y1: f32, x2: f32, y2: f32, color: u32, width: f32) {
    unsafe {
        if (color >> 24) == 0 {
            return;
        }
        let pen = make_pen(color, width, true);
        if !pen.is_null() {
            GdipDrawLine(g, pen, x1, y1, x2, y2);
            GdipDeletePen(pen);
        }
    }
}

pub unsafe fn polyline(g: *mut GpGraphics, pts: &[(f32, f32)], color: u32, width: f32) {
    unsafe {
        if pts.len() < 2 || (color >> 24) == 0 {
            return;
        }
        let pf: Vec<PointF> = pts.iter().map(|&(x, y)| PointF { X: x, Y: y }).collect();
        let pen = make_pen(color, width, true);
        if !pen.is_null() {
            GdipDrawLines(g, pen, pf.as_ptr(), pf.len() as i32);
            GdipDeletePen(pen);
        }
    }
}

pub unsafe fn poly(g: *mut GpGraphics, pts: &[(f32, f32)], color: u32) {
    unsafe {
        if pts.len() < 3 || (color >> 24) == 0 {
            return;
        }
        let pf: Vec<PointF> = pts.iter().map(|&(x, y)| PointF { X: x, Y: y }).collect();
        let br = make_brush(color);
        if !br.is_null() {
            GdipFillPolygon(g, br as *mut GpBrush, pf.as_ptr(), pf.len() as i32, FillModeWinding);
            GdipDeleteBrush(br as *mut GpBrush);
        }
    }
}

/// Polygon filled with a top-to-bottom two-colour gradient between `y_top` and `y_bottom`.
pub unsafe fn poly_grad(g: *mut GpGraphics, pts: &[(f32, f32)], y_top: f32, y_bottom: f32, top: u32, bottom: u32) {
    unsafe {
        if pts.len() < 3 || ((top >> 24) == 0 && (bottom >> 24) == 0) {
            return;
        }
        let mut path: *mut GpPath = null_mut();
        if GdipCreatePath(FillModeWinding, &mut path) != 0 || path.is_null() {
            return;
        }
        let pf: Vec<PointF> = pts.iter().map(|&(x, y)| PointF { X: x, Y: y }).collect();
        GdipAddPathPolygon(path, pf.as_ptr(), pf.len() as i32);
        let p1 = PointF { X: 0.0, Y: y_top };
        let p2 = PointF { X: 0.0, Y: y_bottom.max(y_top + 0.01) };
        let mut br: *mut GpLineGradient = null_mut();
        if GdipCreateLineBrush(&p1, &p2, top, bottom, WrapModeTile, &mut br) == 0 && !br.is_null() {
            GdipFillPath(g, br as *mut GpBrush, path);
            GdipDeleteBrush(br as *mut GpBrush);
        }
        GdipDeletePath(path);
    }
}

/// The thin light catch along the inside of a card's top edge and top corners.
pub unsafe fn top_rim(g: *mut GpGraphics, w: f32, r: f32, color: u32, width: f32) {
    unsafe {
        let off = 0.4 + width * 0.5;
        let rr = (r - off).max(0.0);
        line(g, r, off, w - r, off, color, width);
        if rr > 0.5 {
            arc(g, r, r, rr, width, color, 180.0, 90.0);
            arc(g, w - r, r, rr, width, color, 270.0, 90.0);
        }
    }
}

/// Draws a 32-bit ARGB image (width * height BGRA pixels) scaled into the card.
pub unsafe fn draw_bits(g: *mut GpGraphics, w: i32, h: i32, bits: &[u8], x: f32, y: f32, dw: f32, dh: f32) {
    unsafe {
        if w <= 0 || h <= 0 || bits.len() < (w * h * 4) as usize {
            return;
        }
        let mut bmp: *mut GpBitmap = null_mut();
        const PX_ARGB: i32 = 0x0026_200A;
        if GdipCreateBitmapFromScan0(w, h, w * 4, PX_ARGB, bits.as_ptr(), &mut bmp) != 0 || bmp.is_null() {
            return;
        }
        GdipSetInterpolationMode(g, InterpolationModeHighQualityBicubic);
        GdipDrawImageRectI(g, bmp as *mut GpImage, x.round() as i32, y.round() as i32, dw.round() as i32, dh.round() as i32);
        GdipDisposeImage(bmp as *mut GpImage);
    }
}
