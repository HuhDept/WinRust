mod art;
mod controls;
mod overlay;
mod paint;
pub(crate) use art::{BUTTON, EXPANDED};
pub(crate) use controls::{control_color, draw_item};
pub(crate) use overlay::{overlay_shape, paint_overlay};
pub(crate) use paint::paint;
use controls::{combo_subclass, SetWindowSubclass};
use paint::{glass, gradient, rect, text};

use crate::native::*;
use std::cell::RefCell;

type Color = u32;
const fn rgb(r: u32, g: u32, b: u32) -> Color {
    r | (g << 8) | (b << 16)
}
use winrust_common::style::{self, pal};

#[repr(C)]
struct Margin {
    left: i32,
    right: i32,
    top: i32,
    bottom: i32,
}
#[repr(C)]
struct Vertex {
    x: i32,
    y: i32,
    r: u16,
    g: u16,
    b: u16,
    a: u16,
}
#[repr(C)]
struct GradientRect {
    upper: u32,
    lower: u32,
}
#[repr(C)]
pub struct DrawItem {
    pub ctl_type: u32,
    pub ctl_id: u32,
    pub item_id: u32,
    pub action: u32,
    pub state: u32,
    pub hwnd: Handle,
    pub dc: Handle,
    pub rect: Rect,
    pub data: usize,
}

#[link(name = "dwmapi")]
unsafe extern "system" {
    fn DwmSetWindowAttribute(hwnd: Handle, attr: u32, value: *const u32, size: u32) -> i32;
    fn DwmExtendFrameIntoClientArea(hwnd: Handle, margins: *const Margin) -> i32;
}
#[link(name = "msimg32")]
unsafe extern "system" {
    fn GradientFill(
        dc: Handle,
        vertices: *const Vertex,
        count: u32,
        mesh: *const GradientRect,
        meshes: u32,
        mode: u32,
    ) -> i32;
}
#[link(name = "gdi32")]
unsafe extern "system" {
    fn CreateRoundRectRgn(l: i32, t: i32, r: i32, b: i32, w: i32, h: i32) -> Handle;
    fn SelectClipRgn(dc: Handle, rgn: Handle) -> i32;
    fn CreatePen(style: i32, width: i32, color: Color) -> Handle;
    fn SelectObject(dc: Handle, object: Handle) -> Handle;
    fn RoundRect(dc: Handle, l: i32, t: i32, r: i32, b: i32, w: i32, h: i32) -> i32;
    fn CreateFontW(
        height: i32,
        width: i32,
        escapement: i32,
        orientation: i32,
        weight: i32,
        italic: u32,
        underline: u32,
        strike: u32,
        charset: u32,
        out: u32,
        clip: u32,
        quality: u32,
        pitch: u32,
        face: *const u16,
    ) -> Handle;
}
#[link(name = "user32")]
unsafe extern "system" {
    pub fn GetDpiForWindow(hwnd: Handle) -> u32;
    pub fn GetDpiForSystem() -> u32;
    fn GetClientRect(hwnd: Handle, rect: *mut Rect) -> i32;
    pub fn AdjustWindowRectExForDpi(
        rect: *mut Rect,
        style: u32,
        menu: i32,
        ex: u32,
        dpi: u32,
    ) -> i32;
    fn FillRect(dc: Handle, rect: *const Rect, brush: Handle) -> i32;
}
#[link(name = "uxtheme")]
unsafe extern "system" {
    fn SetWindowTheme(hwnd: Handle, app: *const u16, id: *const u16) -> i32;
}

#[derive(Clone, Copy)]
pub struct Resources {
    pub normal: Handle,
    pub small: Handle,
    pub title: Handle,
    pub heading: Handle,
    pub field: Handle,
}
thread_local! { static CACHE: RefCell<Vec<(u32, Resources)>> = const { RefCell::new(Vec::new()) }; }

pub fn scale(dpi: u32, n: i32) -> i32 {
    (n * dpi as i32 + 48) / 96
}
pub fn dpi(hwnd: Handle) -> u32 {
    unsafe { GetDpiForWindow(hwnd) }.max(96)
}
pub fn reload(update: impl FnOnce()) {
    style::reload();
    let old = CACHE.with(|c| c.take());
    update();
    // Controls now hold the replacement fonts.
    for (_, r) in old {
        for obj in [r.normal, r.small, r.title, r.heading, r.field] {
            unsafe { DeleteObject(obj); }
        }
    }
}
fn font(dpi: u32, size: i32, weight: i32) -> Handle {
    unsafe {
        CreateFontW(
            -scale(dpi, size),
            0,
            0,
            0,
            weight,
            0,
            0,
            0,
            1,
            0,
            0,
            5,
            0,
            wide(style::ui_face()).as_ptr(),
        )
    }
}
pub fn resources(dpi: u32) -> Resources {
    CACHE.with(|c| {
        let mut c = c.borrow_mut();
        if let Some((_, r)) = c.iter().find(|(d, _)| *d == dpi) {
            return *r;
        }
        let r = Resources {
            normal: font(dpi, 15, 400),
            small: font(dpi, 13, 400),
            title: font(dpi, 29, 600),
            heading: font(dpi, 19, 600),
            field: unsafe { CreateSolidBrush(pal().bg) },
        };
        c.push((dpi, r));
        r
    })
}
pub fn apply(hwnd: Handle) {
    unsafe {
        let dark = u32::from(!style::style().light());
        let mica = 2u32;
        let rounded = 2u32;
        let border = pal().line;
        DwmSetWindowAttribute(hwnd, 20, &dark, 4);
        DwmSetWindowAttribute(hwnd, 38, &mica, 4);
        DwmSetWindowAttribute(hwnd, 33, &rounded, 4);
        DwmSetWindowAttribute(hwnd, 34, &border, 4);
        let m = Margin {
            left: -1,
            right: -1,
            top: -1,
            bottom: -1,
        };
        DwmExtendFrameIntoClientArea(hwnd, &m);
    }
}
pub fn dark_control(hwnd: Handle) {
    unsafe {
        SetWindowTheme(hwnd, wide(if style::style().light() { "Explorer" } else { "DarkMode_CFD" }).as_ptr(), std::ptr::null());
        SetWindowSubclass(hwnd, Some(combo_subclass), 1, 0);
    }
}
