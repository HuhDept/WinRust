use super::art::{self, Mode};
use crate::dot_scope;
use crate::native::*;
use std::ffi::c_void;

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

#[repr(C)]
struct Size {
    cx: i32,
    cy: i32,
}

#[repr(C)]
struct BlendFunction {
    blend_op: u8,
    blend_flags: u8,
    source_constant_alpha: u8,
    alpha_format: u8,
}

#[link(name = "user32")]
unsafe extern "system" {
    fn GetDC(hwnd: Handle) -> Handle;
    fn ReleaseDC(hwnd: Handle, dc: Handle) -> i32;
    fn UpdateLayeredWindow(
        hwnd: Handle,
        dst_dc: Handle,
        dst_pt: *const Point,
        size: *const Size,
        src_dc: Handle,
        src_pt: *const Point,
        key: u32,
        blend: *const BlendFunction,
        flags: u32,
    ) -> i32;
}

#[link(name = "gdi32")]
unsafe extern "system" {
    fn CreateCompatibleDC(dc: Handle) -> Handle;
    fn DeleteDC(dc: Handle) -> i32;
    fn CreateDIBSection(
        dc: Handle,
        info: *const BitmapHeader,
        usage: u32,
        bits: *mut *mut c_void,
        section: Handle,
        offset: u32,
    ) -> Handle;
    fn SelectObject(dc: Handle, obj: Handle) -> Handle;
}

pub(crate) fn present_overlay(
    hwnd: Handle,
    x: i32,
    y: i32,
    w: i32,
    h: i32,
    scale_factor: f32,
    mode: Mode,
    pill_w: f32,
    pill_h: f32,
    frame: dot_scope::Frame,
    dots: &[[f32; 2]; dot_scope::COLS * dot_scope::ROWS],
    opacity: u8,
) {
    if w <= 0 || h <= 0 {
        return;
    }
    let pixels = art::render(w, h, scale_factor, mode, pill_w, pill_h, frame, dots);
    let info = BitmapHeader {
        size: std::mem::size_of::<BitmapHeader>() as u32,
        width: w,
        height: -h,
        planes: 1,
        bit_count: 32,
        compression: 0,
        size_image: 0,
        x_ppm: 0,
        y_ppm: 0,
        colors_used: 0,
        colors_important: 0,
    };
    unsafe {
        let screen_dc = GetDC(0);
        if screen_dc == 0 {
            return;
        }
        let mem_dc = CreateCompatibleDC(screen_dc);
        if mem_dc != 0 {
            let mut bits: *mut c_void = std::ptr::null_mut();
            let bmp = CreateDIBSection(mem_dc, &info, 0, &mut bits, 0, 0);
            if bmp != 0 && !bits.is_null() {
                std::ptr::copy_nonoverlapping(pixels.as_ptr(), bits.cast::<u32>(), pixels.len());
                let old = SelectObject(mem_dc, bmp);
                let dst_pt = Point { x, y };
                let src_pt = Point { x: 0, y: 0 };
                let size = Size { cx: w, cy: h };
                let blend = BlendFunction {
                    blend_op: 0,
                    blend_flags: 0,
                    source_constant_alpha: opacity,
                    alpha_format: 1, // AC_SRC_ALPHA
                };
                UpdateLayeredWindow(hwnd, screen_dc, &dst_pt, &size, mem_dc, &src_pt, 0, &blend, 2);
                SelectObject(mem_dc, old);
                DeleteObject(bmp);
            } else if bmp != 0 {
                DeleteObject(bmp);
            }
            DeleteDC(mem_dc);
        }
        ReleaseDC(0, screen_dc);
    }
}
