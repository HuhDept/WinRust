//! Anti-aliased GDI+ vector & typography drawing helpers for premultiplied PARGB canvases.

use crate::gdi::wide;
use std::ptr::null_mut;
use windows_sys::Win32::Graphics::GdiPlus::*;

pub struct Gfx {
    pub g: *mut GpGraphics,
}

#[derive(Clone, Copy)]
pub enum Align {
    Near,
    Center,
    Far,
}

impl Gfx {
    pub fn fill_circle(&self, cx: f32, cy: f32, r: f32, argb: u32) {
        unsafe {
            let mut br: *mut GpSolidFill = null_mut();
            if GdipCreateSolidFill(argb, &mut br) == 0 {
                GdipFillEllipse(self.g, br.cast(), cx - r, cy - r, r * 2.0, r * 2.0);
                GdipDeleteBrush(br.cast());
            }
        }
    }

    pub fn stroke_circle(&self, cx: f32, cy: f32, r: f32, width: f32, argb: u32) {
        unsafe {
            let mut pen: *mut GpPen = null_mut();
            if GdipCreatePen1(argb, width, UnitPixel, &mut pen) == 0 {
                GdipDrawEllipse(self.g, pen, cx - r, cy - r, r * 2.0, r * 2.0);
                GdipDeletePen(pen);
            }
        }
    }

    pub fn stroke_arc(&self, cx: f32, cy: f32, r: f32, start_deg: f32, sweep_deg: f32, width: f32, argb: u32) {
        if sweep_deg.abs() < 0.1 {
            return;
        }
        unsafe {
            let mut pen: *mut GpPen = null_mut();
            if GdipCreatePen1(argb, width, UnitPixel, &mut pen) == 0 {
                GdipSetPenStartCap(pen, LineCapRound);
                GdipSetPenEndCap(pen, LineCapRound);
                GdipDrawArc(self.g, pen, cx - r, cy - r, r * 2.0, r * 2.0, start_deg, sweep_deg);
                GdipDeletePen(pen);
            }
        }
    }

    pub fn line(&self, x1: f32, y1: f32, x2: f32, y2: f32, width: f32, argb: u32) {
        unsafe {
            let mut pen: *mut GpPen = null_mut();
            if GdipCreatePen1(argb, width, UnitPixel, &mut pen) == 0 {
                GdipSetPenStartCap(pen, LineCapRound);
                GdipSetPenEndCap(pen, LineCapRound);
                GdipDrawLine(self.g, pen, x1, y1, x2, y2);
                GdipDeletePen(pen);
            }
        }
    }

    pub fn polyline(&self, pts: &[PointF], width: f32, argb: u32) {
        if pts.len() < 2 {
            return;
        }
        unsafe {
            let mut pen: *mut GpPen = null_mut();
            if GdipCreatePen1(argb, width, UnitPixel, &mut pen) == 0 {
                GdipSetPenLineJoin(pen, LineJoinRound);
                GdipSetPenStartCap(pen, LineCapRound);
                GdipSetPenEndCap(pen, LineCapRound);
                GdipDrawLines(self.g, pen, pts.as_ptr(), pts.len() as i32);
                GdipDeletePen(pen);
            }
        }
    }

    pub fn fill_round_rect(&self, x: f32, y: f32, w: f32, h: f32, r: f32, argb: u32) {
        let Some(path) = make_round_path(x, y, w, h, r) else { return };
        unsafe {
            let mut br: *mut GpSolidFill = null_mut();
            if GdipCreateSolidFill(argb, &mut br) == 0 {
                GdipFillPath(self.g, br.cast(), path);
                GdipDeleteBrush(br.cast());
            }
            GdipDeletePath(path);
        }
    }

    pub fn fill_round_grad(&self, x: f32, y: f32, w: f32, h: f32, r: f32, c1: u32, c2: u32, horiz: bool) {
        let Some(path) = make_round_path(x, y, w, h, r) else { return };
        unsafe {
            let rect = RectF { X: x, Y: y, Width: w.max(1.0), Height: h.max(1.0) };
            let mode = if horiz { LinearGradientModeHorizontal } else { LinearGradientModeVertical };
            let mut br: *mut GpLineGradient = null_mut();
            if GdipCreateLineBrushFromRect(&rect, c1, c2, mode, WrapModeTileFlipXY, &mut br) == 0 {
                GdipFillPath(self.g, br.cast(), path);
                GdipDeleteBrush(br.cast());
            }
            GdipDeletePath(path);
        }
    }

    pub fn stroke_round_rect(&self, x: f32, y: f32, w: f32, h: f32, r: f32, width: f32, argb: u32) {
        let Some(path) = make_round_path(x, y, w, h, r) else { return };
        unsafe {
            let mut pen: *mut GpPen = null_mut();
            if GdipCreatePen1(argb, width, UnitPixel, &mut pen) == 0 {
                GdipDrawPath(self.g, pen, path);
                GdipDeletePen(pen);
            }
            GdipDeletePath(path);
        }
    }

    pub fn text(&self, s: &str, face: &str, px: f32, bold: bool, argb: u32, rect: RectF, h_align: Align, v_align: Align) {
        if s.is_empty() || px < 1.0 {
            return;
        }
        unsafe {
            let fam = create_family(face);
            if fam.is_null() {
                return;
            }
            let style = if bold { FontStyleBold } else { FontStyleRegular };
            let mut font: *mut GpFont = null_mut();
            if GdipCreateFont(fam, px, style, UnitPixel, &mut font) == 0 && !font.is_null() {
                let mut fmt: *mut GpStringFormat = null_mut();
                if GdipCreateStringFormat(StringFormatFlagsNoWrap, 0, &mut fmt) == 0 {
                    GdipSetStringFormatAlign(fmt, map_align(h_align));
                    GdipSetStringFormatLineAlign(fmt, map_align(v_align));
                    GdipSetStringFormatTrimming(fmt, StringTrimmingEllipsisCharacter);
                    let mut br: *mut GpSolidFill = null_mut();
                    if GdipCreateSolidFill(argb, &mut br) == 0 {
                        let wtext: Vec<u16> = s.encode_utf16().collect();
                        GdipDrawString(self.g, wtext.as_ptr(), wtext.len() as i32, font, &rect, fmt, br.cast());
                        GdipDeleteBrush(br.cast());
                    }
                    GdipDeleteStringFormat(fmt);
                }
                GdipDeleteFont(font);
            }
            GdipDeleteFontFamily(fam);
        }
    }
}

unsafe fn create_family(face: &str) -> *mut GpFontFamily {
    let mut fam: *mut GpFontFamily = null_mut();
    let w = wide(face);
    if unsafe { GdipCreateFontFamilyFromName(w.as_ptr(), null_mut(), &mut fam) } == 0 && !fam.is_null() {
        return fam;
    }
    let fb = wide("Segoe UI");
    if unsafe { GdipCreateFontFamilyFromName(fb.as_ptr(), null_mut(), &mut fam) } == 0 && !fam.is_null() {
        return fam;
    }
    let _ = unsafe { GdipGetGenericFontFamilySansSerif(&mut fam) };
    fam
}

fn map_align(a: Align) -> StringAlignment {
    match a {
        Align::Near => StringAlignmentNear,
        Align::Center => StringAlignmentCenter,
        Align::Far => StringAlignmentFar,
    }
}

fn make_round_path(x: f32, y: f32, w: f32, h: f32, r: f32) -> Option<*mut GpPath> {
    if w <= 0.5 || h <= 0.5 {
        return None;
    }
    let rad = r.clamp(0.0, (w * 0.5).min(h * 0.5));
    let d = (rad * 2.0).max(0.1);
    unsafe {
        let mut path: *mut GpPath = null_mut();
        if GdipCreatePath(FillModeAlternate, &mut path) != 0 || path.is_null() {
            return None;
        }
        if rad < 0.5 {
            GdipAddPathRectangle(path, x, y, w, h);
        } else {
            GdipAddPathArc(path, x, y, d, d, 180.0, 90.0);
            GdipAddPathArc(path, x + w - d, y, d, d, 270.0, 90.0);
            GdipAddPathArc(path, x + w - d, y + h - d, d, d, 0.0, 90.0);
            GdipAddPathArc(path, x, y + h - d, d, d, 90.0, 90.0);
            GdipClosePathFigure(path);
        }
        Some(path)
    }
}
