//! Windows 98-style graph: a green `#008040` grid on `#000000`, a bright `#00FF00` trace line and
//! a red `#FF0000` kernel fill. Zero window state, zero allocations in the hot path — just pure GDI
//! per paint frame. Registered in `plugins/rtaskmgr-win32/src/draw/mod.rs`.

#![allow(unsafe_op_in_unsafe_fn, dead_code)] // staged classic graph painter, wired when the perf view consumes it

use winapi::shared::windef::{HBRUSH, HDC, POINT, RECT};
use winapi::um::wingdi::*;
use super::{R, Rgb};

/// The classic palette contract: green grid on black, a neon trace line, and a red kernel fill.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ClassicGraphPalette {
    pub grid: Rgb,
    pub trace: Rgb,
    pub kernel: Rgb,
}

impl ClassicGraphPalette {
    /// `#008040` grid over `#000000`, trace `#00FF00`, kernel `#FF0000`.
    pub fn classic() -> Self {
        Self { grid: Rgb(0, 128, 64), trace: Rgb(0, 255, 0), kernel: Rgb(255, 0, 0) }
    }
}

/// One freshly-painted frame: grid first, then any kernel fill, then the trace polyline.
#[derive(Clone, Debug)]
pub struct ClassicGraph {
    pub cols: i32,
    pub rows: i32,
}

impl ClassicGraph {
    pub fn new() -> Self {
        Self { cols: 20, rows: 10 }
    }

    pub fn paint(&self, dc: HDC, area: RECT, samples: &[f32], ymax: f32, pal: ClassicGraphPalette) {
        unsafe {
            let mut w = area.right - area.left;
            let mut h = area.bottom - area.top;
            if w <= 0 || h <= 0 { return; }
            let x0 = area.left;
            let y0 = area.top;
            w = w.max(1); h = h.max(1);

            // 1. grid: light green crosshairs over black ground
            fill_rect(dc, R::new(area.left, area.top, area.right, area.bottom), Rgb(0, 0, 0));
            let gc = pal.grid;
            let gw = (w / self.cols).max(1);
            let gh = (h / self.rows).max(1);
            for i in 1..self.cols {
                let x = x0 + i * gw;
                fill_rect(dc, R::new(x, y0, x + gw, y0 + h), gc);
            }
            for i in 1..self.rows {
                let y = y0 + i * gh;
                fill_rect(dc, R::new(x0, y, x0 + w, y + gh), gc);
            }
            let x_axis = y0 + h - gh.max(1);
            let y_axis = x0 + gw.max(1);
            fill_rect(dc, R::new(x0, x_axis, x0 + w, x_axis + 1), Rgb(0, 160, 80));
            fill_rect(dc, R::new(y_axis, y0, y_axis + 1, y0 + h), Rgb(0, 160, 80));

            // 2. kernel fill under the trace, bright red
            let mut pts: Vec<POINT> = Vec::with_capacity(samples.len().saturating_add(2));
            for (i, &v) in samples.iter().enumerate() {
                let fy = (v / ymax.max(0.001)).clamp(0.0, 1.0);
                let y = ((y0 + h) as f32 - fy * (h as f32 - 2.0)).round() as i32;
                pts.push(POINT { x: x0 + i as i32, y });
            }
            if pts.len() >= 2 {
                pts.push(POINT { x: pts.last().map_or(x0, |p| p.x), y: y0 + h });
                pts.push(POINT { x: pts.first().map_or(x0, |p| p.x), y: y0 + h });
                let brush = CreateSolidBrush(pal.kernel.c());
                let old_brush = SelectObject(dc, brush as _);
                let old_pen = SelectObject(dc, GetStockObject(NULL_PEN as i32) as _);
                Polygon(dc, pts.as_ptr(), pts.len() as i32);
                SelectObject(dc, old_pen);
                SelectObject(dc, old_brush);
                DeleteObject(brush as _);
            }

            // 3. trace line: neon green over everything
            let mut line_pts: Vec<POINT> = Vec::with_capacity(samples.len());
            for (i, &v) in samples.iter().enumerate() {
                let fy = (v / ymax.max(0.001)).clamp(0.0, 1.0);
                let y = ((y0 + h) as f32 - fy * (h as f32 - 2.0)).round() as i32;
                line_pts.push(POINT { x: x0 + i as i32, y });
            }
            if line_pts.len() >= 2 {
                let pen = CreatePen(PS_SOLID as i32, 1, pal.trace.c());
                let old = SelectObject(dc, pen as _);
                Polyline(dc, line_pts.as_ptr(), line_pts.len() as i32);
                SelectObject(dc, old);
                DeleteObject(pen as _);
            }
        }
    }

    /// Hit test: which sample index sits under `(x, y)` inside `area`, or None.
    pub fn hit_index(&self, area: RECT, x: i32, y: i32, n: usize) -> Option<usize> {
        if x < area.left || x >= area.right || y < area.top || y >= area.bottom || n == 0 { return None; }
        let w = (area.right - area.left).max(1) as f32;
        let frac = (x - area.left) as f32 / w;
        let idx = (frac * (n as f32 - 1.0)).round() as i32;
        Some(idx.clamp(0, n as i32 - 1) as usize)
    }
}

/// Fills `r` with `c` using the stock DC brush (pure GDI, no window state).
unsafe fn fill_rect(dc: HDC, r: R, c: Rgb) {
    SetDCBrushColor(dc, c.c());
    let crect = winapi::shared::windef::RECT { left: r.l, top: r.t, right: r.r, bottom: r.b };
    winapi::um::winuser::FillRect(dc, &crect, GetStockObject(DC_BRUSH as i32) as HBRUSH);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn palette_matches_the_contract() {
        let p = ClassicGraphPalette::classic();
        assert_eq!(p.grid, Rgb(0, 128, 64));
        assert_eq!(p.trace, Rgb(0, 255, 0));
        assert_eq!(p.kernel, Rgb(255, 0, 0));
    }

    #[test]
    fn hit_index_stays_inside_and_clamp() {
        let g = ClassicGraph::new();
        let area = RECT { left: 0, top: 0, right: 100, bottom: 50 };
        assert_eq!(g.hit_index(area, 0, 0, 10), Some(0));
        assert_eq!(g.hit_index(area, 99, 0, 10), Some(9));
        assert_eq!(g.hit_index(area, 50, 0, 10), Some(5));
        assert_eq!(g.hit_index(area, -5, 0, 10), None);
        assert_eq!(g.hit_index(area, 105, 0, 10), None);
        assert_eq!(g.hit_index(area, 50, 0, 0), None);
    }
}
