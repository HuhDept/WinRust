use super::*;
use super::art::{self, Mode};
use crate::app::View;

#[repr(C)]
struct BitmapHeader {
    size: u32,
    width: i32,
    height: i32,
    planes: u16,
    bit_count: u16,
    compression: u32,
    size_image: u32,
    x_ppm: i32,
    y_ppm: i32,
    colors_used: u32,
    colors_important: u32,
}

#[link(name = "gdi32")]
unsafe extern "system" {
    fn StretchDIBits(dc: Handle, x: i32, y: i32, w: i32, h: i32,
        sx: i32, sy: i32, sw: i32, sh: i32, bits: *const u32,
        info: *const BitmapHeader, usage: u32, op: u32) -> i32;
}
#[link(name = "user32")]
unsafe extern "system" {
    fn SetWindowRgn(hwnd: Handle, region: Handle, redraw: i32) -> i32;
}

pub(crate) fn overlay_shape(hwnd: Handle, width: i32, height: i32) {
    unsafe {
        let region = CreateRoundRectRgn(0, 0, width, height, height, height);
        if SetWindowRgn(hwnd, region, 1) == 0 { DeleteObject(region); }
    }
}

pub(crate) fn paint_overlay(hwnd: Handle, view: &View, phase: f32, level: f32) {
    unsafe {
        let mut client = Rect::default();
        GetClientRect(hwnd, &mut client);
        let (w, h) = (client.right, client.bottom);
        if w <= 0 || h <= 0 { return; }
        let mode = match view {
            View::Idle => Mode::Idle,
            View::Recording { near_limit: true, .. } => Mode::Warning,
            View::Recording { .. } => Mode::Recording,
            View::Processing => Mode::Processing,
        };
        let pixels = art::render(w, h, mode, phase, level);
        let info = BitmapHeader {
            size: std::mem::size_of::<BitmapHeader>() as u32,
            width: w, height: -h, planes: 1, bit_count: 32, compression: 0,
            size_image: 0, x_ppm: 0, y_ppm: 0, colors_used: 0, colors_important: 0,
        };
        let mut p = Paint::default();
        let dc = BeginPaint(hwnd, &mut p);
        StretchDIBits(dc, 0, 0, w, h, 0, 0, w, h, pixels.as_ptr(), &info, 0, 0x00cc0020);
        if w >= h * 5 / 2 {
            let d = dpi(hwnd);
            let s = |n| scale(d, n);
            let label = match view {
                View::Idle => None,
                View::Recording { elapsed, .. } => Some(elapsed.as_str()),
                View::Processing => Some(t!("Обработка", "Processing", tw: "辨識中", zh: "处理中")),
            };
            if let Some(label) = label {
                text(dc, label, rect(s(5), 0, s(82), h), resources(d).small,
                    pal().text, 0x1 | 0x4 | 0x20);
            }
        }
        EndPaint(hwnd, &p);
    }
}
