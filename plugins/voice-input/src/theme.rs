pub(crate) mod art;
mod overlay;

use crate::native::Handle;

pub(crate) use art::{BUTTON, PILL_H, PILL_W, SHADOW_PAD};
pub(crate) use overlay::present_overlay;

#[link(name = "user32")]
unsafe extern "system" {
    fn GetDpiForWindow(hwnd: Handle) -> u32;
}

pub(crate) fn dpi(hwnd: Handle) -> u32 {
    unsafe { GetDpiForWindow(hwnd).max(96) }
}

pub(crate) fn scale(d: u32, px: i32) -> i32 {
    (px * d as i32 + 48) / 96
}
