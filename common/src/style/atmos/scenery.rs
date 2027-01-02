//! Hand-plotted landscapes with an extended shoreline for the Matrix Start footer.
use super::{Theme, config, current, bitmap::Bitmap};
use crate::style::mix;
use std::cell::RefCell;
use windows_sys::Win32::Graphics::Gdi::HDC;
mod sky;
mod forest;
mod vistas;

fn art_size(n:u8,footer:bool) -> (i32,i32) {
    if footer || matches!(n,3|4) {forest::SIZE} else {(120,44)}
}

fn ink(c:u32) -> u32 { 0xff000000|(c&255)<<16|(c&0xff00)|((c>>16)&255) }

/// Keep the same pixel aspect ratio as the source, even beside a long account name.
pub fn footer_size(room:i32, regular:(i32,i32)) -> (i32,i32) {
    forest::fit(room,regular)
}

struct Art<'a>(&'a mut [u32],i32);
impl Art<'_> {
    fn rect(&mut self, x:i32,y:i32,w:i32,h:i32,color:u32) {
        let stride=self.1;
        let x=x+(stride-120)/2;
        for j in y.max(0)..(y+h).min(self.0.len() as i32/stride) {
            for i in x.max(0)..(x+w).min(stride) {
                self.0[(j*stride+i) as usize]=color;
            }
        }
    }
    fn disk(&mut self,x:i32,y:i32,r:i32,q:u32) {
        for j in -r..=r {
            let d=((r*r-j*j) as f32).sqrt() as i32;
            self.rect(x-d,y+j,2*d+1,1,q);
        }
    }
    fn ridge(&mut self,points:&[(i32,i32)],q:u32) {
        for p in points.windows(2) {
            let ((x,y),(u,v))=(p[0],p[1]);
            for i in x..=u {
                let t=y+((v-y) as f32*(i-x) as f32/(u-x) as f32).round() as i32;
                self.rect(i,t,1,self.0.len() as i32/self.1-t,q);
            }
        }
    }
    fn tree(&mut self,x:i32,y:i32,h:i32,q:u32) {
        self.pine(x,y,h,q,q);
    }
    fn pine(&mut self,x:i32,y:i32,h:i32,q:u32,rim:u32) {
        let toward=(60-x).signum();
        self.rect(x,y-h,1,h,q);
        for j in 2..h-1 {
            let w=(j*22+(j%4)*37)/100;
            self.rect(x-w,y-h+j,1+w*2,1,q);
            if rim!=q && j%4>=2 && j<h-4 {
                self.rect(x+toward*w,y-h+j,1,1,rim);
            }
        }
    }
    fn draw(&mut self,n:u8,t:&Theme,footer:bool) {
        let color=ink;
        let shade=|f|color(mix(t.surface,t.pal.accent,f));
        let (dark,mid,hi,a,light)=(shade(0.19),shade(0.42),shade(0.72),color(t.pal.accent),color(t.pal.text));
        if n==5 {
        for (x,y) in [(22,29),(32,19),(45,9),(51,15),(57,6),(62,21),(82,3),(95,16),(109,9),(116,19),(17,17),(38,6),(88,23)] {
            self.rect(x,y,1,1,hi);
            if x==32 || x==95 {
                self.rect(x-1,y,3,1,light);
                self.rect(x,y-2,1,5,light);
            }
        }
        } else {
        // Faint pinpoints only. Bake the larger glints in clear sky at display DPI.
        for (x,y) in [(22,29),(45,9),(51,15),(57,6),(62,21),(82,3),(109,9),(116,19),(17,17),(38,6),(88,23)] {
            if n==1 && ((footer && matches!(x,51|57|62)) || (!footer && x==82)) { continue; }
            if n==3 && (45..=88).contains(&x) { continue; }
            if n==4 && (38..=88).contains(&x) { continue; }
            self.rect(x,y,1,1,hi);
        }
        }
        match n {
            1 if footer => self.forest(t),
            _ if footer || matches!(n,3|4) => self.vista(n,t),
            1=>{
                self.ridge(&[(0,44),(22,36),(34,31),(42,34),(62,21),(70,28),(78,26),(88,31),(103,22),(119,25)],dark);
                self.ridge(&[(16,44),(36,36),(46,38),(58,30),(68,34),(87,26),(98,34),(117,27),(119,27)],mid);
                for x in (45..120).step_by(4){self.tree(x,39-x%7,5+(x*3)%10,mid);}
                self.ridge(&[(0,44),(25,40),(50,36),(68,39),(86,36),(96,39),(119,32)],hi);
                for (x,y,h) in [(31,42,10),(40,42,19),(48,41,12),(93,41,15),(100,39,26),(109,38,33),(117,39,19)] {
                    self.tree(x,y,h,a);
                }
                self.ridge(&[(0,44),(22,42),(45,40),(58,43),(85,42),(119,37)],a);
            }
            2=>{
                self.ice_moon(t,92,13);
                self.ridge(&[(4,44),(31,32),(50,16),(58,24),(68,20),(83,31),(100,19),(116,29),(119,26)],dark);
                self.ridge(&[(10,44),(43,31),(53,25),(60,26),(75,7),(88,23),(94,20),(109,31),(119,27)],hi);
                self.ridge(&[(36,44),(57,30),(75,7),(68,30),(81,21),(92,33),(107,22),(119,34)],mid);
                for j in 0..12 {
                    self.rect(75-j,7+(j*12+5)/10,1,1.max(8-j+j%3),light);
                    self.rect(75+j,7+(j*12+5)/10,1,1.max(6-j*7/10+j%2),light);
                }
                self.ridge(&[(0,44),(40,37),(59,32),(70,36),(90,30),(101,32),(119,22)],dark);
                for y in 37..44 { for x in (18..116).step_by(5) {
                    if x*y%9<3 {self.rect(x,y,2+(x+y)%8,1,if (x+y)%2==1{mid}else{hi});}
                }}
                for (x,h) in [(27,9),(38,11),(111,13),(118,15)]{self.tree(x,41,h,a);}
            }
            _=>{
                // a village of clay houses under a low sun
                self.disk(80,14,9,a);
                self.ridge(&[(0,44),(20,33),(38,27),(56,34),(74,25),(95,31),(119,22)],dark);
                self.ridge(&[(8,44),(30,37),(52,39),(78,34),(100,37),(119,30)],mid);
                for (x,y,w) in [(28,33,15),(43,27,13),(56,32,17),(76,29,12),(88,34,18)] {
                    self.rect(x,y,w,44-y,a);
                    self.rect(x,y,w,1,light);
                    self.rect(x+w-3,y+1,3,43-y,hi);
                    for i in (x+2..x+w-3).step_by(4) { self.rect(i,y+3,1,2,dark); }
                    self.rect(x+w/2-1,40,3,4,dark);
                }
                for (x,h) in [(20,13),(72,17),(110,14)] {
                    self.rect(x,43-h,1,h,hi);
                    for (dx,dy) in [(-3,2),(-2,1),(-1,0),(1,0),(2,1),(3,2)] { self.rect(x+dx,43-h+dy,1,2,mid); }
                }
                self.ridge(&[(0,44),(26,42),(60,43),(92,41),(119,40)],dark);
            }
        }
    }
}

// Only fade the outer tips, once when constructing the cached DIB.
// GdiAlphaBlend requires premultiplied BGRA, including at the edges.
fn taper(pixels: &mut [u32],stride:usize) {
    // Keep the shaped tips, with at most six percent extra fade over
    // the outer twelve columns. The inner artwork stays fully opaque.
    const EDGE: usize = 12;
    let smooth=|t:f32| t*t*(3.-2.*t);
    for row in pixels.chunks_exact_mut(stride) {
        for x in 0..EDGE {
            let outer=smooth((x as f32/4.).min(1.));
            let alpha=(255.*outer*(0.94+0.06*smooth(x as f32/EDGE as f32))).round() as u32;
            for i in [x,stride-1-x] {
                let v = row[i];
                if v == 0 { continue; }
                let ch = |n: u32| (((v >> n) & 255) * alpha + 127) / 255;
                row[i] = (alpha<<24) | (ch(16)<<16) | (ch(8)<<8) | ch(0);
            }
        }
    }
}

/// # Safety
/// Caller must supply a live device context and destination bounds.
pub unsafe fn scene(dc:HDC,x:i32,y:i32,w:i32,h:i32) {
    unsafe { draw_scene(dc,x,y,w,h,false); }
}

/// Free-standing illustration for the space between a label and buttons.
///
/// # Safety
/// Caller must supply a live device context and destination bounds.
pub unsafe fn footer_scene(dc:HDC,x:i32,y:i32,w:i32,h:i32) {
    unsafe { draw_scene(dc,x,y,w,h,true); }
}

unsafe fn draw_scene(dc:HDC,x:i32,y:i32,w:i32,h:i32,footer:bool) {
    let c=config();
    if !c.scenery || w<=0 || h<=0 {return;}
    let Some(t)=current() else { return; };
    let footer = footer && c.preset != 5;
    struct Cached { key:(u8,i32,i32), image:Bitmap, top:i32 }
    thread_local! { static ART:RefCell<Option<Cached>>=const{RefCell::new(None)}; }
    let key = (c.preset | if footer { 0x80 } else { 0 }, w,h);
    ART.with_borrow_mut(|cache|{
        if cache.as_ref().is_none_or(|entry|entry.key!=key) {
            let (stride,rows)=art_size(c.preset,footer);
            let Some(mut map)=Bitmap::new(stride,rows) else {return;};
            let pixels = map.pixels();
            Art(pixels,stride).draw(c.preset,t,footer);
            if footer { taper(pixels,stride as usize); }
            let (image,top)=if c.preset==5 {(map,0)} else {sky::with_sky(map,w,h,t.pal.text,c.preset,footer)};
            *cache=Some(Cached{key,image,top});
        }
        if let Some(entry)=cache { unsafe{ entry.image.blit(dc,x,y-entry.top,w,h+entry.top); } }
    })
}
#[cfg(test)]
#[test]
fn landscapes_have_distinct_ink_and_transparent_sky() {
    let mut previous=Vec::new();
    for (i,t) in super::THEMES.iter().enumerate() {
        let (w,h)=art_size(i as u8+1,false);
        let mut pixels=vec![0;(w*h) as usize];
        Art(&mut pixels,w).draw(i as u8+1,t,false);
        assert!(pixels.iter().filter(|&&c|c!=0).count()>600);
        assert!(pixels.iter().filter(|&&c|c==0).count()>1500);
        assert!(pixels.iter().all(|c|*c==0 || c>>24==255));
        assert_ne!(previous,pixels);
        previous=pixels;
    }
}

#[cfg(test)]
#[test]
fn footer_has_clear_edges_and_premultiplied_ink() {
    for (i,t) in super::THEMES.iter().take(4).enumerate() {
        let (stride,h)=art_size(i as u8+1,true);
        let w=stride as usize;
        let mut pixels = vec![0;(stride*h) as usize];
        Art(&mut pixels,stride).draw(i as u8+1,t,true);
        taper(&mut pixels,w);
        assert!(pixels.chunks_exact(w).all(|row| row[0]==0 && row[w-1]==0));
        assert!(pixels.iter().any(|&v| v>>24==255));
        assert!(pixels.iter().any(|&v| (1..255).contains(&(v>>24))));
        for v in pixels {
            assert!(v.to_le_bytes()[..3].iter().all(|&b| u32::from(b)<=v>>24));
        }
    }
}
