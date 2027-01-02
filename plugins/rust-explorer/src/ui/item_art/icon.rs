#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use windows_sys::Win32::UI::WindowsAndMessaging::*;
pub(crate) unsafe fn summary_icon(side:i32,drive:bool,t:&atmos::Theme)->HICON {
    bitmap_icon(bitmap(side,drive,t),side)
}

/// Consumes the temporary premultiplied bitmap, even if icon creation fails.
pub(crate) unsafe fn bitmap_icon(image:HBITMAP,side:i32)->HICON {
    if image.is_null() { return null_mut(); }
    let blank=vec![0u8; ((side+15)/16*2*side) as usize];
    let mask=CreateBitmap(side,side,1,1,blank.as_ptr() as _);
    let mut icon=null_mut();
    if !mask.is_null() {
        let info=ICONINFO{fIcon:1,hbmMask:mask,hbmColor:image,..Default::default()};
        icon=CreateIconIndirect(&info);
        DeleteObject(mask);
    }
    DeleteObject(image);
    icon
}
