//! Universal macOS/iOS-style cell grid so Small (1x1), Medium (2x1), and Large (2x2)
//! widgets always align to 0.0px on every edge with uniform 16pt gaps and zero overlaps.

use crate::config::WidgetInstance;
use windows_sys::Win32::Foundation::RECT;
use windows_sys::Win32::UI::HiDpi::GetDpiForSystem;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    GetSystemMetrics, SM_CXSCREEN, SM_CYSCREEN, SPI_GETWORKAREA, SystemParametersInfoW,
};

pub const CELL_SIZE: f64 = 164.0;
pub const GAP: f64 = 16.0;
pub const PITCH: f64 = CELL_SIZE + GAP; // 180.0
const MIN_EDGE_MARGIN: f64 = 16.0;
const TOP_MARGIN: f64 = 20.0;
const BOTTOM_DOCK_RESERVE: f64 = 58.0;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WidgetSize {
    Small = 0,
    Medium = 1,
    Large = 2,
}

impl WidgetSize {
    pub fn from_i32(v: i32) -> Self {
        match v {
            1 => Self::Medium,
            2 => Self::Large,
            _ => Self::Small,
        }
    }

    pub fn span(self) -> (i32, i32) {
        match self {
            Self::Small => (1, 1),
            Self::Medium => (2, 1),
            Self::Large => (2, 2),
        }
    }

    pub fn dimensions(self) -> (f64, f64) {
        let (sc, sr) = self.span();
        (
            sc as f64 * CELL_SIZE + (sc - 1) as f64 * GAP,
            sr as f64 * CELL_SIZE + (sr - 1) as f64 * GAP,
        )
    }
}

#[derive(Clone, Copy, Debug)]
pub struct GridMetrics {
    pub origin_x: f64,
    pub origin_y: f64,
    pub cols: i32,
    pub rows: i32,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct GridSlot {
    pub col: i32,
    pub row: i32,
    pub span_c: i32,
    pub span_r: i32,
    pub x: f64,
    pub y: f64,
    pub width: f64,
    pub height: f64,
}

pub fn system_dpi_scale() -> f64 {
    let dpi = unsafe { GetDpiForSystem() };
    if dpi >= 96 { dpi as f64 / 96.0 } else { 1.0 }
}

pub fn work_area_logical() -> (f64, f64, f64, f64, f64) {
    let scale = system_dpi_scale();
    let mut wa = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    unsafe {
        SystemParametersInfoW(SPI_GETWORKAREA, 0, (&mut wa as *mut RECT).cast(), 0);
    }
    let scr_w = unsafe { GetSystemMetrics(SM_CXSCREEN) }.max(800) as f64 / scale;
    let scr_h = unsafe { GetSystemMetrics(SM_CYSCREEN) }.max(600) as f64 / scale;
    if wa.right <= wa.left || wa.bottom <= wa.top {
        return (0.0, 0.0, scr_w, scr_h, scr_h);
    }
    (
        wa.left as f64 / scale,
        wa.top as f64 / scale,
        (wa.right - wa.left) as f64 / scale,
        (wa.bottom - wa.top) as f64 / scale,
        scr_h,
    )
}

pub struct DesktopGrid;

impl DesktopGrid {
    pub fn metrics() -> GridMetrics {
        let (wl, wt, ww, wh, scr_h) = work_area_logical();
        Self::metrics_for(wl, wt, ww, wh, scr_h)
    }

    pub fn metrics_for(wl: f64, wt: f64, ww: f64, wh: f64, scr_h: f64) -> GridMetrics {
        let usable_h = if wt + wh >= scr_h - 4.0 {
            (wh - BOTTOM_DOCK_RESERVE).max(CELL_SIZE + TOP_MARGIN * 2.0)
        } else {
            wh
        };
        let cols = (((ww - 2.0 * MIN_EDGE_MARGIN + GAP) / PITCH).floor() as i32).max(2);
        let rows = (((usable_h - TOP_MARGIN - MIN_EDGE_MARGIN + GAP) / PITCH).floor() as i32).max(2);
        let total_w = cols as f64 * CELL_SIZE + (cols - 1) as f64 * GAP;
        let origin_x = wl + ((ww - total_w) * 0.5).round();
        let origin_y = wt + TOP_MARGIN;
        GridMetrics { origin_x, origin_y, cols, rows }
    }

    pub fn make_slot(m: GridMetrics, col: i32, row: i32, size: WidgetSize) -> GridSlot {
        let (sc, sr) = size.span();
        let c = col.clamp(0, (m.cols - sc).max(0));
        let r = row.clamp(0, (m.rows - sr).max(0));
        let (width, height) = size.dimensions();
        GridSlot {
            col: c,
            row: r,
            span_c: sc,
            span_r: sr,
            x: m.origin_x + c as f64 * PITCH,
            y: m.origin_y + r as f64 * PITCH,
            width,
            height,
        }
    }

    fn occupancy(m: GridMetrics, widgets: &[WidgetInstance], ignore_id: Option<&str>) -> Vec<bool> {
        let mut occ = vec![false; (m.cols * m.rows) as usize];
        for w in widgets {
            if ignore_id.is_some_and(|ig| ig == w.id) {
                continue;
            }
            let (sc, sr) = w.size.span();
            let c0 = (((w.x - m.origin_x) / PITCH).round() as i32).clamp(0, (m.cols - sc).max(0));
            let r0 = (((w.y - m.origin_y) / PITCH).round() as i32).clamp(0, (m.rows - sr).max(0));
            for c in c0..(c0 + sc).min(m.cols) {
                for r in r0..(r0 + sr).min(m.rows) {
                    occ[(r * m.cols + c) as usize] = true;
                }
            }
        }
        occ
    }

    fn fits_free(occ: &[bool], m: GridMetrics, col: i32, row: i32, sc: i32, sr: i32) -> bool {
        if col < 0 || row < 0 || col + sc > m.cols || row + sr > m.rows {
            return false;
        }
        for c in col..(col + sc) {
            for r in row..(row + sr) {
                if occ[(r * m.cols + c) as usize] {
                    return false;
                }
            }
        }
        true
    }

    pub fn find_nearest_free(
        m: GridMetrics,
        desired_x: f64,
        desired_y: f64,
        size: WidgetSize,
        widgets: &[WidgetInstance],
        ignore_id: Option<&str>,
    ) -> GridSlot {
        let (sc, sr) = size.span();
        let occ = Self::occupancy(m, widgets, ignore_id);
        let max_c = (m.cols - sc).max(0);
        let max_r = (m.rows - sr).max(0);
        let raw_c = (desired_x - m.origin_x) / PITCH;
        let raw_r = (desired_y - m.origin_y) / PITCH;
        let pref_c = (raw_c.round() as i32).clamp(0, max_c);
        let pref_r = (raw_r.round() as i32).clamp(0, max_r);

        if Self::fits_free(&occ, m, pref_c, pref_r, sc, sr) {
            return Self::make_slot(m, pref_c, pref_r, size);
        }
        let mut best = (pref_c, pref_r);
        let mut best_d = f64::MAX;
        for r in 0..=max_r {
            for c in 0..=max_c {
                if !Self::fits_free(&occ, m, c, r, sc, sr) {
                    continue;
                }
                let d = (c as f64 - raw_c).powi(2) + (r as f64 - raw_r).powi(2);
                if d < best_d {
                    best_d = d;
                    best = (c, r);
                }
            }
        }
        Self::make_slot(m, best.0, best.1, size)
    }

    pub fn find_best_open_for_new(m: GridMetrics, size: WidgetSize, widgets: &[WidgetInstance]) -> GridSlot {
        let (sc, sr) = size.span();
        let occ = Self::occupancy(m, widgets, None);
        let max_c = (m.cols - sc).max(0);
        let max_r = (m.rows - sr).max(0);

        let mut band = 0;
        while band <= max_c {
            for r in 0..=max_r {
                for c in band..(band + 2).min(max_c + 1) {
                    if Self::fits_free(&occ, m, c, r, sc, sr) {
                        return Self::make_slot(m, c, r, size);
                    }
                }
            }
            band += 2;
        }
        for r in 0..=max_r {
            for c in 0..=max_c {
                if Self::fits_free(&occ, m, c, r, sc, sr) {
                    return Self::make_slot(m, c, r, size);
                }
            }
        }
        Self::make_slot(m, 0, 0, size)
    }

    pub fn snap_all(m: GridMetrics, widgets: &mut [WidgetInstance]) -> bool {
        let mut placed: Vec<WidgetInstance> = Vec::with_capacity(widgets.len());
        let mut changed = false;
        for w in widgets.iter_mut() {
            let slot = Self::find_nearest_free(m, w.x, w.y, w.size, &placed, None);
            if (w.x - slot.x).abs() > 0.5 || (w.y - slot.y).abs() > 0.5 {
                w.x = slot.x;
                w.y = slot.y;
                changed = true;
            }
            placed.push(w.clone());
        }
        changed
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn all_sizes_align_flush_on_every_edge() {
        let m = DesktopGrid::metrics_for(0.0, 0.0, 1280.0, 800.0, 800.0);
        assert_eq!((m.cols, m.rows, m.origin_x as i32, m.origin_y as i32), (7, 4, 18, 20));
        let med = DesktopGrid::make_slot(m, 0, 0, WidgetSize::Medium);
        let s1 = DesktopGrid::make_slot(m, 0, 1, WidgetSize::Small);
        let s2 = DesktopGrid::make_slot(m, 1, 1, WidgetSize::Small);
        let lg = DesktopGrid::make_slot(m, 2, 0, WidgetSize::Large);
        assert_eq!(med.x, s1.x);
        assert_eq!(med.x + med.width, s2.x + s2.width);
        assert_eq!(s1.y - (med.y + med.height), GAP);
        assert_eq!(s2.x - (s1.x + s1.width), GAP);
        assert_eq!(lg.y + lg.height, s1.y + s1.height);
    }

    #[test]
    fn snap_all_prevents_overlaps() {
        let m = DesktopGrid::metrics_for(0.0, 0.0, 1280.0, 800.0, 800.0);
        let mut list = vec![
            WidgetInstance { id: "a".into(), kind: "weather".into(), size: WidgetSize::Medium, x: 28.0, y: 28.0, city: String::new(), use_fahrenheit: false },
            WidgetInstance { id: "b".into(), kind: "calendar".into(), size: WidgetSize::Small, x: 32.0, y: 208.0, city: String::new(), use_fahrenheit: false },
            WidgetInstance { id: "c".into(), kind: "clock".into(), size: WidgetSize::Small, x: 32.0, y: 208.0, city: String::new(), use_fahrenheit: false },
        ];
        assert!(DesktopGrid::snap_all(m, &mut list));
        assert_eq!((list[0].x, list[0].y), (18.0, 20.0));
        assert_eq!((list[1].x, list[1].y), (18.0, 200.0));
        assert_ne!((list[1].x, list[1].y), (list[2].x, list[2].y));
    }
}
