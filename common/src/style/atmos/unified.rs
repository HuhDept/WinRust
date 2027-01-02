//! Optional shared surfaces for WinRust-owned windows. No hooks into other processes.
#![allow(unsafe_op_in_unsafe_fn)]
use super::current;
use std::cell::RefCell;
use windows_sys::Win32::{Foundation::RECT, Graphics::Gdi::*};

/// Only active with an Atmosphere palette. A local app style still takes precedence.
pub fn unified_windows() -> bool {
    super::config().unified && current().is_some() && !super::super::high_contrast()
}

/// Limit cached GDI resources to a few DPI sizes on each drawing thread.
struct SymbolFont(i32, HFONT);
impl Drop for SymbolFont {
    fn drop(&mut self) { unsafe { DeleteObject(self.1); } }
}
thread_local! { static FONTS: RefCell<Vec<SymbolFont>> = const { RefCell::new(Vec::new()) }; }

fn side(r: RECT) -> i32 { (r.right - r.left).min(r.bottom - r.top) }

/// Draw a scalable system icon, restoring the caller's text and font state.
/// # Safety
/// The DC belongs to this thread and must support text output.
pub unsafe fn glyph(dc: HDC, area: RECT, glyph: &str, color: u32) {
    let size = side(area);
    if size < 4 || dc.is_null() || glyph.is_empty() { return; }
    let mut text = [0; 2];
    let u = glyph.chars().next().unwrap().encode_utf16(&mut text);
    let height = (size * 9 / 10).clamp(4, 192);
    FONTS.with_borrow_mut(|fonts| {
        let font = if let Some(f) = fonts.iter().find(|f| f.0 == height) { f.1 } else {
            let face: Vec<_> = crate::style::icon_face().encode_utf16().chain([0]).collect();
            let h = CreateFontW(-height,0,0,0,400,0,0,0,1,0,0,ANTIALIASED_QUALITY as _,0,face.as_ptr());
            if h.is_null() { return; }
            if fonts.len() >= 8 { fonts.remove(0); }
            fonts.push(SymbolFont(height,h));
            h
        };
        let old = SelectObject(dc,font);
        let fg = SetTextColor(dc,color);
        let bk = SetBkMode(dc,TRANSPARENT as _);
        let mut r = area;
        DrawTextW(dc,u.as_ptr(),u.len() as i32,&mut r,DT_CENTER|DT_VCENTER|DT_SINGLELINE|DT_NOPREFIX);
        SetBkMode(dc,bk);
        SetTextColor(dc,fg);
        SelectObject(dc,old);
    });
}

/// Rounded, inset control surface. Never changes the hit rectangle.
/// # Safety
/// The caller owns a valid GDI device context.
pub unsafe fn surface(dc:HDC, r:RECT, color:u32, radius:i32) {
    if side(r) < 1 || dc.is_null() { return; }
    let d = (radius*2).clamp(1,side(r));
    let old = SelectObject(dc,GetStockObject(DC_BRUSH));
    let pen = SelectObject(dc,GetStockObject(NULL_PEN));
    let saved = SetDCBrushColor(dc,color);
    RoundRect(dc,r.left,r.top,r.right,r.bottom,d,d);
    SetDCBrushColor(dc,saved);
    SelectObject(dc,pen);
    SelectObject(dc,old);
}

fn square(r:RECT, length:i32)->RECT {
    let left=r.left+(r.right-r.left-length)/2;
    let top=r.top+(r.bottom-r.top-length)/2;
    RECT {left,top,right:left+length,bottom:top+length}
}

/// # Safety
/// The DC belongs to the current paint operation.
pub unsafe fn badge(dc:HDC, area:RECT, symbol:&str, active:bool) {
    let Some(t)=current() else { return };
    let w=side(area);
    if w<6 {return}
    surface(dc,square(area,w),if active {t.pal.active} else {t.pal.hover},w/4);
    glyph(dc,square(area,w*2/3),symbol,if active {t.pal.text} else {t.pal.dim});
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn glyph_and_badge_share_a_center_at_fractional_scales() {
        for dpi in [96,120,144,168,192] {
            let r=RECT {left:4,top:2,right:4+31*dpi/96,bottom:2+35*dpi/96};
            for w in [side(r),side(r)*2/3] {
                let b=square(r,w);
                assert!((b.left+b.right-r.left-r.right).abs()<=1 && (b.top+b.bottom-r.top-r.bottom).abs()<=1);
                assert_eq!(b.right-b.left,b.bottom-b.top);
            }
        }
    }
}
