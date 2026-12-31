//! Scope GDI+ to the window's drawing resources. Never draw with GDI while
//! a Graphics for the same DC is live. The caller can fall back to plain GDI.
use super::{G, R, Rgb};
use winapi::um::wingdi::{GetClipBox, NULLREGION, SIMPLEREGION};
use std::ptr::null_mut;
use windows_sys::Win32::Graphics::GdiPlus::*;
use winrust_common::style::argb_u8;

pub struct GdiPlus(usize);

impl GdiPlus {
    pub fn start() -> Self {
        let mut token = 0;
        let input = GdiplusStartupInput { GdiplusVersion: 1, ..Default::default() };
        let status = unsafe { GdiplusStartup(&mut token, &input, null_mut()) };
        Self(if status == Ok { token } else { 0 })
    }
}

impl Drop for GdiPlus {
    fn drop(&mut self) {
        if self.0 != 0 {
            unsafe { GdiplusShutdown(self.0) };
        }
    }
}

pub(crate) struct Smooth(*mut GpGraphics);

impl Drop for Smooth {
    fn drop(&mut self) {
        unsafe { GdipDeleteGraphics(self.0) };
    }
}

impl G<'_> {
    pub(crate) fn smooth(&self, paint: impl FnOnce(&Smooth) -> bool) -> bool {
        if self.gdiplus.0 == 0 { return false; }
        unsafe {
            // GDI+ does not reliably inherit the DC's clip. Include the scrolled
            // viewport as well as the plot inset before touching the back buffer.
            let mut rc = std::mem::zeroed();
            let clip = GetClipBox(self.dc, &mut rc);
            if clip == NULLREGION { return true; }
            if clip != SIMPLEREGION { return false; } // rectangular clips only
            let mut raw = null_mut();
            if GdipCreateFromHDC(self.dc.cast(), &mut raw) != Ok { return false; }
            let g = Smooth(raw);
            if GdipSetClipRectI(raw, rc.left, rc.top, rc.right - rc.left, rc.bottom - rc.top, CombineModeReplace) != Ok
                || GdipSetSmoothingMode(raw, SmoothingModeAntiAlias8x8) != Ok && GdipSetSmoothingMode(raw, SmoothingModeAntiAlias) != Ok {
                return false;
            }
            paint(&g)
        }
    }
}

impl Smooth {
    pub(super) fn rounded(&self, r: R, diameter: i32, color: Rgb) -> bool {
        let (x, y) = (r.l as f32 - 0.5, r.t as f32 - 0.5);
        let d = diameter.min(r.w()).min(r.h()).max(1) as f32;
        let (right, bottom) = (x + r.w() as f32 - d, y + r.h() as f32 - d);
        unsafe {
            let mut path = null_mut();
            if GdipCreatePath(FillModeWinding, &mut path) != Ok { return false; }
            let mut brush = null_mut();
            let mut status = GdipCreateSolidFill(argb_u8(color.c(), 255), &mut brush);
            if status == Ok {
                for (l, t, start) in [(x, y, 180.), (right, y, 270.), (right, bottom, 0.), (x, bottom, 90.)] {
                    GdipAddPathArc(path, l, t, d, d, start, 90.);
                }
                GdipClosePathFigure(path);
                status = GdipFillPath(self.0, brush.cast(), path);
                GdipDeleteBrush(brush.cast());
            }
            GdipDeletePath(path);
            status == Ok
        }
    }

    pub fn area(&self, points: &[PointF], color: Rgb) -> bool {
        unsafe {
            let mut brush = null_mut();
            if GdipCreateSolidFill(argb_u8(color.c(), 255), &mut brush) != Ok { return false; }
            let status = GdipFillPolygon(self.0, brush.cast(), points.as_ptr(), points.len() as i32, FillModeWinding);
            GdipDeleteBrush(brush.cast());
            status == Ok
        }
    }

    /// Заливка полигона вертикальным градиентом в пределах `r` (цвет у верхней кромки -> цвет у нижней).
    /// Альфа задаётся отдельно: синий у линии полупрозрачен, глубокий низ — почти плотный.
    #[allow(clippy::too_many_arguments)]
    pub fn area_gradient(&self, points: &[PointF], r: R, top: Rgb, top_a: u8, bottom: Rgb, bottom_a: u8) -> bool {
        unsafe {
            let rect = RectF { X: r.l as f32, Y: r.t as f32, Width: r.w() as f32, Height: r.h() as f32 };
            let mut brush = null_mut();
            // Линейная кисть GDI+ не принимает WrapModeClamp (InvalidParameter): только tile-режимы.
            // Полигон заливки лежит внутри прямоугольника кисти, поэтому повторение не видно.
            let created = GdipCreateLineBrushFromRect(
                &rect,
                argb_u8(top.c(), top_a),
                argb_u8(bottom.c(), bottom_a),
                LinearGradientModeVertical,
                WrapModeTile,
                &mut brush,
            );
            if created != Ok { return false; }
            let status = GdipFillPolygon(self.0, brush.cast(), points.as_ptr(), points.len() as i32, FillModeWinding);
            GdipDeleteBrush(brush.cast());
            status == Ok
        }
    }

    /// Контур скруглённого прямоугольника без заливки (рамка клавиатурного фокуса строки).
    pub(super) fn rounded_stroke(&self, r: R, diameter: i32, color: Rgb, width: f32) -> bool {
        let (x, y) = (r.l as f32 - 0.5, r.t as f32 - 0.5);
        let d = diameter.min(r.w()).min(r.h()).max(1) as f32;
        let (right, bottom) = (x + r.w() as f32 - d, y + r.h() as f32 - d);
        unsafe {
            let mut path = null_mut();
            if GdipCreatePath(FillModeWinding, &mut path) != Ok { return false; }
            let mut pen = null_mut();
            let mut status = GdipCreatePen1(argb_u8(color.c(), 255), width, UnitPixel, &mut pen);
            if status == Ok {
                GdipSetPenLineJoin(pen, LineJoinRound);
                for (l, t, start) in [(x, y, 180.), (right, y, 270.), (right, bottom, 0.), (x, bottom, 90.)] {
                    GdipAddPathArc(path, l, t, d, d, start, 90.);
                }
                GdipClosePathFigure(path);
                status = GdipDrawPath(self.0, pen, path);
                GdipDeletePen(pen);
            }
            GdipDeletePath(path);
            status == Ok
        }
    }

    pub fn stroke(&self, points: &[PointF], color: Rgb, width: f32) -> bool {
        unsafe {
            let mut pen = null_mut();
            if GdipCreatePen1(argb_u8(color.c(), 255), width, UnitPixel, &mut pen) != Ok { return false; }
            GdipSetPenLineJoin(pen, LineJoinRound);
            let status = GdipDrawLines(self.0, pen, points.as_ptr(), points.len() as i32);
            GdipDeletePen(pen);
            status == Ok
        }
    }
}
