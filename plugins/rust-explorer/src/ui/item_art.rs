//! Original 32-unit folder and volume marks shared with the Open dialog.
//! Premultiplied BGRA, including a transparent margin and antialiased contours.
#![allow(unsafe_op_in_unsafe_fn)]
mod icon;
pub(crate) use icon::summary_icon;
use std::{cell::RefCell, ptr::null_mut};
use windows_sys::Win32::Graphics::Gdi::*;
use winrust_common::style::{atmos, mix};

struct Inks { back: u32, face: u32, paper: u32, rim: u32, shadow: u32, light: u32 }
impl Inks {
    fn new(bg: u32, accent: u32, text: u32) -> Self {
        Self {
            back: mix(bg, accent, 0.62), face: accent, paper: mix(text, accent, 0.18),
            rim: mix(accent, text, 0.55), shadow: mix(bg, accent, 0.17), light: text,
        }
    }

    fn drive(&self, x: f32, y: f32) -> Option<u32> {
        let rounded = |l: f32, t: f32, r: f32, b: f32, radius: f32| {
            let dx = ((l + radius - x).max(x - r + radius)).max(0.);
            let dy = ((t + radius - y).max(y - b + radius)).max(0.);
            dx * dx + dy * dy <= radius * radius
        };
        if rounded(1., 15., 31., 27., 3.) {
            return Some(if rounded(23., 20., 26., 23., 1.5) { self.light }
                else if rounded(5., 20.5, 18., 22.5, 1.) { self.shadow }
                else if y < 16.25 { self.rim }
                else { self.back });
        }
        if rounded(1., 5., 31., 21., 3.) && (x - 16.).abs() <= 11. + (y - 5.) * 0.30 {
            return Some(if y < 6.25 { self.rim } else { self.face });
        }
        None
    }

    fn pixel(&self, x: i32, y: i32, px: i32, drive: bool) -> u32 {
        if !drive { return self.folder(x,y,px,&[]); }
        // Four samples per pixel on large drive thumbnails, sixteen at small sizes.
        let n = if px <= 48 { 4 } else { 2 };
        // Quantize sample centres before the float conversion so opposite
        // sides remain exact mirrors at 125% / 175% and other fractional DPI.
        let span = px * n;
        let coord = |v: i32| (((2 * v + 1) * 65536 + span / 2) / span) as f32 / 4096.;
        let (mut a, mut r, mut g, mut b) = (0u32, 0u32, 0u32, 0u32);
        for j in 0..n {
            for i in 0..n {
                if let Some(c) = self.drive(coord(x * n + i), coord(y * n + j)) {
                    a += 255;
                    r += c & 255;
                    g += (c >> 8) & 255;
                    b += (c >> 16) & 255;
                }
            }
        }
        let count = (n * n) as u32;
        (a / count) << 24 | (r / count) << 16 | (g / count) << 8 | (b / count)
    }
}

/// A small, top-down premultiplied image supplied by a thumbnail worker.
pub(crate) struct Sheet {
    pub width: usize,
    pub height: usize,
    pub pixels: Box<[u32]>,
}

impl Sheet {
    // Fit the natural aspect ratio and composite straight onto the recessed
    // folder. Transparent icon margins must never acquire a backing tile.
    fn sample(&self, x:f32, y:f32, w:f32, h:f32, under:u32, cover:impl Fn(f32)->f32) -> u32 {
        let scale=(self.width as f32/w).max(self.height as f32/h);
        let half_w=self.width as f32/(2.*scale);
        let half_h=self.height as f32/(2.*scale);
        let coverage=cover(rounded(x,y,[-half_w,-half_h,half_w,half_h],0.72f32.min(half_w).min(half_h)));
        if coverage==0. {return under;}
        let u=((x+half_w)*scale-0.5).clamp(0.,self.width as f32-1.);
        let v=((y+half_h)*scale-0.5).clamp(0.,self.height as f32-1.);
        let (i,j)=(u as usize,v as usize);
        let at=|x:usize,y:usize| self.pixels[y.min(self.height-1)*self.width+x.min(self.width-1)];
        let sample=|s:u32| {
            let ch=|p:u32| ((p>>s)&255) as f32;
            let row=|k| ch(at(i,k))*(1.-u.fract())+ch(at(i+1,k))*u.fract();
            row(j)*(1.-v.fract())+row(j+1)*v.fract()
        };
        let through=1.-sample(24)/255.;
        let c=|s:u32| (sample(16-s)+through*((under>>s)&255) as f32).round().min(255.) as u32;
        mix(under,c(0)|c(8)<<8|c(16)<<16,coverage)
    }
}

// Signed distance in design units. The transition is one physical pixel
// regardless of DPI. Both outer outlines and the joins inside stay smooth.
fn rounded(x:f32,y:f32,bounds:[f32;4],radius:f32) -> f32 {
    let [l,t,r,b]=bounds;
    let dx=(l-x).max(x-r)+radius;
    let dy=(t-y).max(y-b)+radius;
    let corner=dx.max(0.)*dx.max(0.)+dy.max(0.)*dy.max(0.);
    corner.sqrt()+dx.max(dy).min(0.)-radius
}

impl Inks {
    fn folder(&self, i:i32, j:i32, px:i32, sheets:&[Sheet]) -> u32 {
        let scale=px as f32/32.;
        let (x,y)=((i as f32+0.5)/scale,(j as f32+0.5)/scale);
        // A single outline from tab to base. Intersecting two rounded
        // rectangles used to leave a notch where the front met each side.
        let cover=|d:f32| {
            let v=(0.5-d*scale/1.65).clamp(0.,1.);
            v*v*(3.-2.*v)
        };
        let bend=((x-9.)/8.).clamp(0.,1.);
        let tab=3.8+3.1*bend*bend*(3.-2.*bend);
        let slope=3.1*6./8.*bend*(1.-bend);
        let back=rounded(x,y,[1.,tab,31.,28.2],3.4);
        let a=cover(back/(1.+slope*slope).sqrt());
        if a==0. {return 0;}
        let front=if sheets.is_empty() {11.6} else {18.6};
        // The small rise of the pocket joins the horizontal edge tangentially.
        let rise=((x-9.)/6.).clamp(0.,1.);
        let lip=front+1.35*(1.-rise*rise*(3.-2.*rise));
        let face=rounded(x,y,[-0.1,lip,32.1,34.],3.6);
        let mut color=mix(self.back,self.shadow,((y-tab)*0.024).clamp(0.,0.36));
        if sheets.is_empty() {
            let d=rounded(x,y,[4.,8.55,28.,17.],1.45);
            color=mix(color,self.paper,cover(d));
        } else {
            for (k,sheet) in sheets.iter().take(2).enumerate() {
                let (cx,width)=if sheets.len()==1 {(16.,23.6)} else {(10.+12.*k as f32,11.4)};
                color=sheet.sample(x-cx,y-13.35,width,10.7,color,cover);
            }
        }
        let base=mix(self.face,self.back,0.27*((y-front)/(28.2-front)).clamp(0.,1.));
        // Roll the highlight into the cover. No one-pixel stroke at the
        // top or sides that would alias independently at fractional DPI.
        let glow=(1.-(y-front).max(0.)/3.2).max(0.);
        let face_color=mix(base,self.rim,0.36*glow*glow);
        let out=mix(color,face_color,cover(face));
        let channel=|s:u32| ((((out>>s)&255) as f32)*a).round() as u32;
        ((255.*a).round() as u32)<<24 | channel(0)<<16 | channel(8)<<8 | channel(16)
    }
}

pub(crate) fn folder_pixels(px:i32,t:&atmos::Theme,sheets:&[Sheet]) -> Option<Box<[u32]>> {
    if !(1..=1536).contains(&px) {return None;}
    let inks=Inks::new(t.pal.bg,atmos::system::options().folder_ink(t.pal.accent),t.pal.text);
    let mut pixels=vec![0u32;(px*px) as usize];
    for y in 0..px {
        for x in 0..px { pixels[(y*px+x) as usize]=inks.folder(x,y,px,sheets); }
    }
    Some(pixels.into_boxed_slice())
}

/// A fresh icon for an image list. The caller owns the returned bitmap.
pub(crate) unsafe fn bitmap(px: i32, drive: bool, t: &atmos::Theme) -> HBITMAP {
    if !(1..=1536).contains(&px) { return null_mut(); }
    let bi = BITMAPINFO { bmiHeader: BITMAPINFOHEADER {
        biSize: size_of::<BITMAPINFOHEADER>() as u32, biWidth: px, biHeight: -px,
        biPlanes: 1, biBitCount: 32, biCompression: BI_RGB, ..Default::default()
    }, ..Default::default() };
    let mut bits = null_mut();
    let bmp = CreateDIBSection(null_mut(), &bi, DIB_RGB_COLORS, &mut bits, null_mut(), 0);
    if bmp.is_null() { return bmp; }
    if !drive {
        let pixels=folder_pixels(px,t,&[]).unwrap();
        std::ptr::copy_nonoverlapping(pixels.as_ptr(),bits.cast::<u32>(),pixels.len());
        return bmp;
    }
    let inks = Inks::new(t.pal.bg, t.pal.accent, t.pal.text);
    for y in 0..px {
        for x in 0..px {
            bits.cast::<u32>().add((y * px + x) as usize).write(inks.pixel(x, y, px, drive));
        }
    }
    bmp
}

struct Mark { key: (i32, bool, [u32;4]), dc: HDC, old: HGDIOBJ, bmp: HBITMAP }
impl Drop for Mark {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            DeleteObject(self.bmp);
            DeleteDC(self.dc);
        }
    }
}
thread_local! { static CACHE: RefCell<Vec<Mark>> = const { RefCell::new(Vec::new()) }; }

/// Directly painted rows and side panes share a small cache across paints.
pub(crate) unsafe fn draw(dc: HDC, x: i32, y: i32, px: i32, drive: bool, cut: bool) -> bool {
    let Some(t) = atmos::system::icon_theme() else { return false; };
    let key = (px, drive, [t.pal.bg,t.pal.text,t.pal.accent,atmos::system::options().folder as u32]);
    CACHE.with_borrow_mut(|cache| {
        let src = if let Some(m) = cache.iter().find(|m| m.key == key) { m.dc } else {
            let bmp = bitmap(px, drive, t);
            if bmp.is_null() { return false; }
            let src = CreateCompatibleDC(dc);
            if src.is_null() { DeleteObject(bmp); return false; }
            let old = SelectObject(src, bmp);
            if old.is_null() { DeleteObject(bmp); DeleteDC(src); return false; }
            if cache.len() >= 10 { cache.remove(0); }
            cache.push(Mark { key, dc: src, old, bmp });
            src
        };
        AlphaBlend(dc, x, y, px, px, src, 0, 0, px, px, BLENDFUNCTION {
            BlendOp: AC_SRC_OVER as u8, BlendFlags: 0, SourceConstantAlpha: if cut { 128 } else { 255 },
            AlphaFormat: AC_SRC_ALPHA as u8,
        }) != 0
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn large_folder_edges_have_continuous_coverage() {
        let inks=Inks::new(0x2b2b2b,0x59b553,0xcaffb8);
        for px in [48,97,145,256,384] {
            let mut levels=std::collections::BTreeSet::new();
            for y in 0..px {
                for x in 0..px {
                    let p=inks.folder(x,y,px,&[]);
                    let a=p>>24;
                    if (1..255).contains(&a) {levels.insert(a);}
                    assert!([0,8,16].iter().all(|&s|((p>>s)&255)<=a));
                }
            }
            assert!(levels.len()>10,"{px}: {} coverage levels",levels.len());
        }
    }

    #[test]
    fn both_sides_are_flush_with_or_without_previews() {
        let inks=Inks::new(0x2b2b2b,0x59b553,0xcaffb8);
        let image=Sheet {width:2,height:2,pixels:vec![0xff705332;4].into_boxed_slice()};
        for px in [16,20,24,32,40,48,60,72,84,96,144,192] {
            for sheets in [&[][..],std::slice::from_ref(&image)] {
                for x in 0..(px/16+1) {
                    let alpha=|x:i32,y:i32| inks.folder(x,y,px,sheets)>>24;
                    let a=alpha(x,px/2);
                    for y in (px*11+31)/32..px*24/32 {
                        assert!(a.abs_diff(alpha(x,y))<=1);
                        assert!(a.abs_diff(alpha(px-1-x,y))<=1);
                    }
                }
            }
        }
    }

    #[test]
    fn transparent_and_letterboxed_files_reveal_the_actual_folder() {
        let inks=Inks::new(0x2b2b2b,0x59b553,0xcaffb8);
        let sample=|pixel| Sheet {width:2,height:4,pixels:vec![pixel;8].into_boxed_slice()};
        let clear=[sample(0)];
        let portrait=[sample(0xffff0000)];
        let half=[sample(0x80800000)];
        for px in [32,48,72,96,144,256] {
            let at=|x:i32,s:&[Sheet]| inks.folder(x*px/32,13*px/32,px,s);
            assert_eq!(at(8,&portrait),at(8,&clear));
            assert_eq!(at(16,&portrait),0xffff0000);
            let back=at(16,&clear);
            assert!((back>>16 & 255)<100);
            let red=at(16,&half)>>16 & 255;
            assert!(red.abs_diff(128+(back>>16 & 255)/2)<=1);
        }
    }

    #[test]
    fn two_photos_stay_distinct_and_behind_the_front_lip() {
        let inks=Inks::new(0x2b2b2b,0x59b553,0xcaffb8);
        let image=|color|Sheet {width:4,height:4,pixels:vec![color;16].into_boxed_slice()};
        let sheets=[image(0xffff0000),image(0xff0000ff)];
        for px in [48,96,256,384] {
            let at=|x:i32,y:i32|inks.folder(x*px/32,y*px/32,px,&sheets);
            assert_eq!(at(10,13),0xffff0000);
            assert_eq!(at(22,13),0xff0000ff);
            assert_eq!(at(10,21),at(22,21));
            assert_ne!(at(10,21),0xffff0000);
            assert_eq!(at(16,0),0);
        }
    }

    #[test]
    fn marks_keep_padding_and_premultiplied_edges() {
        let inks = Inks::new(0x2b2b2b, 0x59b553, 0xcaffb8);
        for px in [16, 20, 24, 28, 32, 48, 96, 256] {
            for drive in [false, true] {
                for y in 0..px {
                    for x in 0..px {
                        let c = inks.pixel(x, y, px, drive);
                        if y == 0 || y == px - 1 { assert_eq!(c, 0); }
                        for s in [0, 8, 16] { assert!((c >> s) & 255 <= c >> 24); }
                        if drive { assert_eq!(c >> 24, inks.pixel(px - x - 1, y, px, drive) >> 24); }
                    }
                }
                assert_eq!(inks.pixel(px / 2, px / 2, px, drive) >> 24, 255);
            }
        }
    }
}
