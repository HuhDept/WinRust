//! Small, click-through caption labels. One antialiased mask for the outline
//! and the fill, without a second integer window region clipping the corners.
#![allow(unsafe_op_in_unsafe_fn)]
use std::ptr;
use windows_sys::Win32::{
    Foundation::*, Graphics::Gdi::*, System::LibraryLoader::GetModuleHandleW,
    UI::WindowsAndMessaging::*,
};

fn mask(pixels: &mut [u32], width: usize, height: usize, line: u32) {
    let cx = width as f32 * 0.5;
    let cy = height as f32 * 0.5;
    let radius = (cy * 0.68).min(cx);
    for (i,p) in pixels.iter_mut().enumerate() {
        let x = (i % width) as f32 + 0.5;
        let y = (i / width) as f32 + 0.5;
        let dx = (x-cx).abs()-cx+radius;
        let dy = (y-cy).abs()-cy+radius;
        let d = radius - dx.max(dy).min(0.) - (dx.max(0.).powi(2)+dy.max(0.).powi(2)).sqrt();
        let a = ((d+0.5).clamp(0.,1.)*255.).round() as u32;
        let fill = ((d-0.5).clamp(0.,1.)*255.).round() as u32;
        let ch = |s:u32| (((*p>>s & 255)*fill + (line>>s & 255)*(a-fill)+127)/255)<<s;
        *p = (a<<24) | ch(16) | ch(8) | ch(0);
    }
}

/// Returns an owned popup. Destroy on leave or cancellation. Colours are COLORREF.
/// # Safety
/// The owner belongs to this UI thread. The anchor is in client pixels.
pub unsafe fn show(owner: HWND, anchor: RECT, label: &str, dpi: i32, bg: u32, fg: u32, line: u32) -> HWND {
    let none = ptr::null_mut();
    if label.is_empty() || dpi <= 0 {return none;}
    let scale = |n:i32| (n*dpi+48)/96;
    let text:Vec<u16> = label.encode_utf16().chain([0]).collect();
    let face:Vec<u16> = crate::style::ui_face().encode_utf16().chain([0]).collect();
    let dc = CreateCompatibleDC(none);
    if dc.is_null() {return none;}
    let font = CreateFontW(-scale(12),0,0,0,400,0,0,0,DEFAULT_CHARSET as _,0,0,
        ANTIALIASED_QUALITY as _,0,face.as_ptr());
    if font.is_null() {DeleteDC(dc);return none;}
    let prev = SelectObject(dc,font);
    let mut r = RECT::default();
    let flags = DT_NOPREFIX | DT_SINGLELINE;
    DrawTextW(dc,text.as_ptr(),-1,&mut r,flags|DT_CALCRECT);
    let (w,h) = (r.right+2*scale(12),r.bottom+2*scale(6));
    let mut info = BITMAPINFO::default();
    info.bmiHeader = BITMAPINFOHEADER { biSize:size_of::<BITMAPINFOHEADER>() as u32,
        biWidth:w,biHeight:-h,biPlanes:1,biBitCount:32,..Default::default() };
    let mut bits = ptr::null_mut();
    let bmp = CreateDIBSection(dc,&info,DIB_RGB_COLORS,&mut bits,none,0);
    let mut window = none;
    if !bmp.is_null() {
        let old = SelectObject(dc,bmp);
        let mut area = RECT {right:w,bottom:h,..Default::default()};
        SetDCBrushColor(dc,bg);
        FillRect(dc,&area,GetStockObject(DC_BRUSH) as _);
        SetTextColor(dc,fg);
        SetBkMode(dc,TRANSPARENT as _);
        DrawTextW(dc,text.as_ptr(),-1,&mut area,flags|DT_CENTER|DT_VCENTER);
        GdiFlush();
        mask(std::slice::from_raw_parts_mut(bits.cast(),(w*h) as usize),w as usize,h as usize,line.swap_bytes()>>8);
        let mut at = POINT{x:anchor.left+(anchor.right-anchor.left)/2,y:anchor.bottom};
        ClientToScreen(owner,&mut at);
        let mut mi = MONITORINFO {cbSize:size_of::<MONITORINFO>() as u32,..Default::default()};
        if GetMonitorInfoW(MonitorFromPoint(at,MONITOR_DEFAULTTONEAREST),&mut mi)!=0 {
            let work = mi.rcWork;
            let y = if at.y+scale(6)+h <= work.bottom {at.y+scale(6)}
                else {at.y-(anchor.bottom-anchor.top)-scale(6)-h};
            let dest = POINT{x:(at.x-w/2).min(work.right-w).max(work.left),y:y.max(work.top)};
            let blend = BLENDFUNCTION { BlendOp:AC_SRC_OVER as _, BlendFlags:0, SourceConstantAlpha:255, AlphaFormat:AC_SRC_ALPHA as _ };
            window = CreateWindowExW(WS_EX_LAYERED|WS_EX_TRANSPARENT|WS_EX_TOOLWINDOW|WS_EX_NOACTIVATE,
                windows_sys::w!("Static"),ptr::null(),WS_POPUP,0,0,w,h,owner,none,GetModuleHandleW(ptr::null()),ptr::null());
            if !window.is_null() {
                if UpdateLayeredWindow(window,none,&dest,&SIZE{cx:w,cy:h},dc,&POINT::default(),0,&blend,ULW_ALPHA)!=0 {
                    ShowWindow(window,SW_SHOWNOACTIVATE);
                } else { DestroyWindow(window);window=none; }
            }
        }
        SelectObject(dc,old);
        DeleteObject(bmp);
    }
    SelectObject(dc,prev);
    DeleteObject(font);
    DeleteDC(dc);
    window
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn caption_edges_are_symmetric_and_premultiplied() {
        for (w,h) in [(81,27),(98,32),(141,41),(168,54)] {
            let mut px=vec![0xff244185;w*h];
            mask(&mut px,w,h,0x82a1ac);
            assert!(px.iter().any(|p| (1..255).contains(&(p>>24))));
            for (i,p) in px.iter().copied().enumerate() {
                assert_eq!(p,px[i/w*w+w-1-i%w]);
                assert_eq!(p,px[(h-1-i/w)*w+i%w]);
                assert!([0,8,16].iter().all(|s| (p>>s & 255)<=p>>24));
            }
        }
    }
}
