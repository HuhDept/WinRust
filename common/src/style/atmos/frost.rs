//! Diffuse desktop light behind a buffered WinRust surface. The compositor
//! owns the blur. We only read the app's own back buffer, never the desktop.
use super::{config,current};
use std::cell::RefCell;
use windows_sys::Win32::{
    Foundation::{HWND,RECT},
    Graphics::{Dwm::DwmIsCompositionEnabled,Gdi::*},
    UI::WindowsAndMessaging::*,
};



const MARK:*const u16 = windows_sys::w!("WinRust.Frost.v1");

const FAILED:*const u16 = windows_sys::w!("WinRust.Frost.Failed.v1");

unsafe fn failure_key(hwnd:HWND) -> usize {
    let mut r = RECT::default();
    unsafe { GetClientRect(hwnd,&mut r); }
    let size = (r.right as u32).rotate_left(16) ^ r.bottom as u32;
    let key=config().pack();
    (size.wrapping_mul(0x9e3779b1) ^ key as u32 ^ (key>>32) as u32).max(1) as usize
}

pub fn enabled() -> bool {
    let c=config();
    c.transparency!=0 && c.frost!=0 && current().is_some()
}

/// # Safety
/// The caller owns a live window on this UI thread.
pub unsafe fn active(hwnd:HWND) -> bool {
    unsafe { !GetPropW(hwnd,MARK).is_null() }
}

/// # Safety
/// The caller owns a live window on this UI thread.
pub unsafe fn disable(hwnd:HWND) {
    unsafe {
        if !RemovePropW(hwnd,MARK).is_null() {
            super::super::set_glass(hwnd,0,None);
        }
    }
}

/// Activate only on windows that present a complete buffered client area.
/// An ordinary layered window would reveal the original, sharp desktop.
/// # Safety
/// The caller owns the top-level window. It must repaint after changing modes.
pub unsafe fn apply(hwnd:HWND) -> bool {
    unsafe {
        if !enabled() || super::super::high_contrast() || GetWindowLongW(hwnd,GWL_STYLE) as u32 & WS_CHILD!=0
            || GetWindowLongW(hwnd,GWL_EXSTYLE) as u32 & WS_EX_LAYERED!=0 {
            disable(hwnd);
            return false;
        }
        let (tint,alpha)=material(config());
        let mark=(tint | u32::from(alpha)<<24) as usize as *mut _;
        if GetPropW(hwnd,MARK)==mark { return true; }
        let failed = GetPropW(hwnd,FAILED);
        if !failed.is_null() {
            if failed as usize == failure_key(hwnd) { disable(hwnd); return false; }
            RemovePropW(hwnd,FAILED);
        }
        let mut composed=0;
        if DwmIsCompositionEnabled(&mut composed)<0 || composed==0
            || !super::super::backdrop::frost(hwnd,tint,alpha) {
            disable(hwnd);
            return false;
        }
        if SetPropW(hwnd,MARK,mark)==0 {
            RemovePropW(hwnd,MARK);
            super::super::set_glass(hwnd,0,None);
            return false;
        }
        true
    }
}

/// Damp saturated highlights more strongly at high transmission. No desktop reads.
pub fn adaptation(c:super::Config) -> f32 {
    c.adaptation.map_or_else(|| (0.63+0.01*f32::from(c.transparency)).min(0.95),
                             |v| f32::from(v.min(100))*0.01)
}

// Acrylic exposes tint and density, but not a programmable blur radius.
// Compress the incoming light around a low-chroma version of the active theme.
fn material(c:super::Config) -> (u32,u8) {
    let adapt=adaptation(c);
    let tint = super::THEMES.get(c.preset.wrapping_sub(1) as usize)
        .map_or(0,|t| super::super::mix(t.surface,t.pal.accent,0.12*adapt));
    let density = 0.24*f32::from(c.frost)*0.01 + 0.30*adapt;
    (tint,(255.*density).round().max(1.) as u8)
}

fn coverage(through:u8) -> u32 {
    256 - (u32::from(through.min(super::MAX_TRANSPARENCY))*256+50)/100
}

// Four BGRA pixels at once. SSE2 is a baseline architecture feature on x86-64.
#[cfg(target_arch="x86_64")]
fn finish_quads(pixels:&mut [u32], base:u32) -> &mut [u32] {
    use std::arch::x86_64::*;
    let mut quads=pixels.chunks_exact_mut(4);
    for quad in &mut quads {
        // Each chunk holds exactly sixteen bytes. Rows may start unaligned.
        unsafe {
            let c=_mm_loadu_si128(quad.as_ptr().cast());
            let light=_mm_max_epu8(c,_mm_max_epu8(_mm_srli_epi32::<8>(c),_mm_srli_epi32::<16>(c)));
            // fade = min(128, 192.saturating_sub(light)). Use just the low byte of each DWORD.
            let fade=_mm_min_epu8(_mm_set1_epi32(128),_mm_subs_epu8(_mm_set1_epi32(192),light));
            let scaled=_mm_mullo_epi16(fade,_mm_set1_epi32((256-base) as i32));
            let rounded=_mm_srli_epi16::<7>(_mm_add_epi16(scaled,_mm_set1_epi32(64)));
            let a=_mm_sub_epi16(_mm_set1_epi32(256),rounded);
            // 255*256+128 fits in 16 bits. Interleave R/B and G/alpha after rounding.
            let pairs=_mm_or_si128(a,_mm_slli_epi32::<16>(a));
            let rb=_mm_mullo_epi16(_mm_and_si128(c,_mm_set1_epi32(0xff00ff)),pairs);
            let rb=_mm_srli_epi16::<8>(_mm_add_epi16(rb,_mm_set1_epi16(128)));
            let g=_mm_mullo_epi16(_mm_srli_epi16::<8>(c),a);
            let g=_mm_and_si128(_mm_add_epi16(g,_mm_set1_epi32(128)),_mm_set1_epi32(0xff00));
            let alpha=_mm_slli_epi32::<24>(_mm_min_epi16(a,_mm_set1_epi32(255)));
            _mm_storeu_si128(quad.as_mut_ptr().cast(),_mm_or_si128(alpha,_mm_or_si128(rb,g)));
        }
    }
    quads.into_remainder()
}

fn finish(pixels:&mut [u32], base:u32) {
    #[cfg(target_arch="x86_64")]
    let pixels=finish_quads(pixels,base);
    finish_scalar(pixels,base);
}

fn finish_scalar(pixels:&mut [u32], base:u32) {
    for p in pixels {
        let c=*p;
        let light=(c&255).max((c>>8)&255).max((c>>16)&255);
        let fade=128-light.saturating_sub(64).min(128);
        let a=256-((256-base)*fade+64)/128;
        let rb=(((c&0xff00ff)*a+0x800080)>>8)&0xff00ff;
        let g=(((c&0xff00)*a+0x8000)>>8)&0xff00;
        *p=((a.min(255))<<24)|rb|g;
    }
}

struct Buffer {
    dc:HDC, bitmap:HBITMAP, old:HGDIOBJ, bits:*mut u32, width:i32, height:i32,
}
impl Drop for Buffer {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc,self.old);
            DeleteObject(self.bitmap);
            DeleteDC(self.dc);
        }
    }
}
impl Buffer {
    unsafe fn new(like:HDC,w:i32,h:i32) -> Option<Self> {
        unsafe {
            if w<=0 || h<=0 || i64::from(w)*i64::from(h)>40_000_000 { return None; }
            let mut bi=BITMAPINFO::default();
            bi.bmiHeader=BITMAPINFOHEADER{biSize:size_of::<BITMAPINFOHEADER>() as u32,
                biWidth:w,biHeight:-h,biPlanes:1,biBitCount:32,biCompression:BI_RGB,..Default::default()};
            let mut bits=std::ptr::null_mut();
            let b=CreateDIBSection(like,&bi,DIB_RGB_COLORS,&mut bits,std::ptr::null_mut(),0);
            if b.is_null() { return None; }
            let dc=CreateCompatibleDC(like);
            if dc.is_null() { DeleteObject(b); return None; }
            let old=SelectObject(dc,b);
            if old.is_null() || bits.is_null() {
                DeleteDC(dc);
                DeleteObject(b);
                return None;
            }
            Some(Self {dc,bitmap:b,old,bits:bits.cast(),width:w,height:h})
        }
    }
}
thread_local! {
    static BUFFER:RefCell<Option<Buffer>>=const{RefCell::new(None)};
}

/// # Safety
/// Both DCs must be valid with the same coordinate system as the client area.
pub unsafe fn present(hwnd:HWND,dst:HDC,src:HDC,r:RECT) -> bool {
    let (sx,sy) = (r.left,r.top);
    unsafe {
        let (w,h)=(r.right-r.left,r.bottom-r.top);
        if w<=0 || h<=0 { return true; }
        let plain=|| BitBlt(dst,r.left,r.top,w,h,src,sx,sy,SRCCOPY)!=0;
        if hwnd.is_null() || !active(hwnd) || WindowFromDC(dst)!=hwnd { return plain(); }
        let fallback=|| {
            let marked = SetPropW(hwnd,FAILED,failure_key(hwnd) as *mut _) != 0;
            disable(hwnd);
            if marked { InvalidateRect(hwnd,std::ptr::null(),0); }
            plain()
        };
        let mut clip=RECT::default();
        match GetClipBox(dst,&mut clip) {
            0 => return fallback(),
            1 => return true,
            _ => {}
        }
        let (x,y)=(r.left.max(clip.left),r.top.max(clip.top));
        let (w,h)=(r.right.min(clip.right)-x,r.bottom.min(clip.bottom)-y);
        if w<=0 || h<=0 { return true; }
        BUFFER.with(|buf| {
            let Ok(mut slot)=buf.try_borrow_mut() else { return fallback(); };
            if slot.as_ref().is_none_or(|b| b.width<w || b.height<h) {
                let Some(b)=Buffer::new(dst,(w+63)&!63,(h+63)&!63) else {return fallback();};
                *slot=Some(b);
            }
            let b=slot.as_ref().unwrap();
            let a=coverage(config().transparency);
            {
                if BitBlt(b.dc,0,0,w,h,src,sx+(x-r.left),sy+(y-r.top),SRCCOPY)==0 || GdiFlush()==0 {
                    return fallback();
                }
                for row in 0..h as usize {
                    let start=b.bits.add(row*b.width as usize);
                    finish(std::slice::from_raw_parts_mut(start,w as usize),a);
                }
            }
            BitBlt(dst,x,y,w,h,b.dc,0,0,SRCCOPY)!=0 || fallback()
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn coverage_matches_scalar_for_unaligned_rows_and_short_tails() {
        // Each channel takes a turn as the brightest one at every value,
        // including both sides of 64 and 192. Incoming GDI alpha is arbitrary.
        const N:usize = 3*256;
        let original:[u32;N+8] = std::array::from_fn(|i| {
            let v=(i as u32)&255;
            let (r,g,b)=match (i/256)%3 {
                0 => (v,v/3,v/2),
                1 => (v/2,v,v/3),
                _ => (v/3,v/2,v),
            };
            (255-v)<<24 | r<<16 | g<<8 | b
        });
        for through in 0..=super::super::MAX_TRANSPARENCY {
            let base=coverage(through);
            for start in 0..4 {
                for len in [0,1,2,3,4,5,6,7,N,N+1,N+2,N+3] {
                    let mut expected=original;
                    let mut actual=original;
                    finish_scalar(&mut expected[start..start+len],base);
                    finish(&mut actual[start..start+len],base);
                    assert_eq!(actual, expected, "transparency={through}, start={start}, len={len}");
                }
            }
        }
    }

    #[test]
    fn texture_cannot_change_diffusion_or_colour() {
        let c=super::super::Config { preset:1, frost:80, transparency:12, ..Default::default() };
        let m=material(c);
        assert_eq!(m, material(super::super::Config {grain:0,..c}));
        assert_eq!(m, material(super::super::Config {grain:500,..c}));
        assert!(m.1>material(super::super::Config {frost:1,..c}).1);
        assert!(m.1>material(super::super::Config {adaptation:Some(0),..c}).1);
        assert_eq!(m,material(super::super::Config {adaptation:Some(75),..c}));
    }

    #[test]
    fn text_stays_opaque_while_dark_surfaces_transmit_diffused_light() {
        for through in 0..=35 {
            let a=coverage(through);
            let mut pixels=[0x002a2a2a,0xff2a2a2a,0x00baffcf,0xfffafafa];
            finish(&mut pixels,a);
            assert_eq!(pixels[0],pixels[1]);
            assert_eq!(pixels[2],0xffbaffcf);
            assert_eq!(pixels[3],0xfffafafa);
            if through==0 { assert_eq!(pixels[0],0xff2a2a2a); }
            else { assert!((166..255).contains(&(pixels[0]>>24))); }
        }
    }
    #[test]
    fn unknown_gdi_alpha_cannot_punch_holes_in_an_opaque_control() {
        for value in 0..=255 {
            let mut p=[value*0x010101,0xff000000 | (value*0x010101)];
            finish(&mut p,coverage(35));
            assert_eq!(p[0],p[1]);
            assert!((p[0]&255)<=(p[0]>>24));
        }
    }
}
