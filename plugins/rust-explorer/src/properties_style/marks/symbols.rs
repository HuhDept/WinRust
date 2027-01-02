//! Compact property-page marks on the same 24-unit grid, with round stroke ends.
use super::*;
use windows_sys::Win32::Graphics::GdiPlus::*;

pub(super) unsafe fn draw(dc:HDC,r:RECT,icon:&str,color:u32)->bool {
    if !matches!(icon,"\u{E72E}"|"\u{E946}"|"\u{E81C}"|"\u{EDA2}"|"\u{E8A1}"|"\u{E72D}"|"\u{E8D7}"|"\u{E9D2}"|"\u{E90F}"|"\u{E73E}"|"\u{E711}"|"\u{E74E}") {return false;}
    let side=r.right-r.left;
    if !(9..=80).contains(&side) {return false;}
    // Small curved symbols lose stems when drawn straight onto the final pixel grid.
    // Sample a linear greyscale mask at 4x and composite once in the chosen accent.
    let key=Key { side,color,kind:icon.chars().next().unwrap() };
    TILES.with_borrow_mut(|tiles| {
        let bitmap=if let Some(tile)=tiles.iter().find(|t|t.0==key) {tile.1} else {
            let Some(tile)=make(dc,key,icon) else {return false;};
            if tiles.len()>=40 {tiles.remove(0);}
            let bitmap=tile.1;
            tiles.push(tile);
            bitmap
        };
        let mem=CreateCompatibleDC(dc);
        if mem.is_null() {return false;}
        let old=SelectObject(mem,bitmap);
        let mode=BLENDFUNCTION{BlendOp:AC_SRC_OVER as _,BlendFlags:0,SourceConstantAlpha:255,AlphaFormat:AC_SRC_ALPHA as _};
        let success=!old.is_null() && AlphaBlend(dc,r.left,r.top,side,side,mem,0,0,side,side,mode)!=0;
        if !old.is_null(){SelectObject(mem,old);}
        DeleteDC(mem);
        success
    })
}

#[derive(PartialEq,Clone,Copy)]
struct Key { side:i32, color:u32, kind:char }
struct Tile(Key,HBITMAP);
impl Drop for Tile {
    fn drop(&mut self) { unsafe { DeleteObject(self.1); } }
}
thread_local!{static TILES:std::cell::RefCell<Vec<Tile>>=const{std::cell::RefCell::new(Vec::new())};}

unsafe fn dib(key:Key,side:i32)->Option<(Tile,*mut u32)> {
    let bi=BITMAPINFO{bmiHeader:BITMAPINFOHEADER{
        biSize:size_of::<BITMAPINFOHEADER>() as u32,biWidth:side,biHeight:-side,
        biPlanes:1,biBitCount:32,biCompression:BI_RGB,..Default::default()
    },..Default::default()};
    let mut bits=ptr::null_mut();
    let tile=Tile(key,CreateDIBSection(ptr::null_mut(),&bi,DIB_RGB_COLORS,&mut bits,ptr::null_mut(),0));
    if bits.is_null()||tile.1.is_null(){return None;}
    Some((tile,bits.cast()))
}

unsafe fn make(dc:HDC,key:Key,icon:&str)->Option<Tile>{
    let s=key.side;
    let (mask,pixels)=dib(key,s*4)?;
    let (tile,out)=dib(key,s)?;
    let mem=CreateCompatibleDC(dc);
    if mem.is_null(){return None;}
    let old=SelectObject(mem,mask.1);
    let r=RECT{right:s*4,bottom:s*4,..Default::default()};
    let ok=!old.is_null() && PatBlt(mem,0,0,s*4,s*4,BLACKNESS)!=0 && trace(mem,r,icon,0xffffff);
    GdiFlush();
    if !old.is_null(){SelectObject(mem,old);}
    DeleteDC(mem);
    if !ok{return None;}
    for y in 0..s {
        for x in 0..s {
            let mut sum=0;
            for dy in 0..4 {
                for dx in 0..4 {
                    sum+=*pixels.add(((y*4+dy)*s*4+x*4+dx) as usize)&255;
                }
            }
            let a=(sum+8)/16;
            let chan=|shift:u32| (((key.color>>shift)&255)*a+127)/255;
            *out.add((y*s+x) as usize)=a<<24|chan(0)<<16|chan(8)<<8|chan(16);
        }
    }
    Some(tile)
}

unsafe fn trace(dc:HDC,r:RECT,icon:&str,color:u32)->bool {
    let mut g=ptr::null_mut();
    if GdipCreateFromHDC(dc,&mut g)!=0 || g.is_null() {return false;}
    GdipSetSmoothingMode(g,SmoothingModeAntiAlias);
    let scale=(r.right-r.left) as f32/24.;
    let x=|n:f32|r.left as f32-0.5+n*scale;
    let y=|n:f32|r.top as f32-0.5+n*scale;
    let mut pen=ptr::null_mut();
    if GdipCreatePen1(0xff000000|(color.swap_bytes()>>8),(scale*1.84).max(4.7),UnitPixel,&mut pen)!=0 || pen.is_null() {
        GdipDeleteGraphics(g);return false;
    }
    GdipSetPenStartCap(pen,LineCapRound);
    GdipSetPenEndCap(pen,LineCapRound);
    let line=|a,b,c,d|{GdipDrawLine(g,pen,x(a),y(b),x(c),y(d));};
    let arc=|a,b,diameter:f32,start,sweep|{GdipDrawArc(g,pen,x(a),y(b),diameter*scale,diameter*scale,start,sweep);};
    let box_at=|l,t,u:f32,v:f32|{
        line(l+2.,t,u-2.,t);line(l+2.,v,u-2.,v);line(l,t+2.,l,v-2.);line(u,t+2.,u,v-2.);
        for (a,b,angle) in [(l,t,180.),(u-4.,t,270.),(l,v-4.,90.),(u-4.,v-4.,0.)] {arc(a,b,4.,angle,90.);}
    };
    match icon {
        "\u{E73E}"=>{line(3.,12.,9.,18.);line(9.,18.,21.,6.);}
        "\u{E711}"=>{line(5.,5.,19.,19.);line(5.,19.,19.,5.);}
        "\u{E74E}"=>{box_at(3.,3.,21.,21.);line(7.,3.,7.,9.);line(7.,9.,16.,9.);line(16.,9.,16.,3.);box_at(8.,13.,16.,21.);}
        "\u{E72E}"=>{ box_at(4.,10.,20.,21.); arc(7.,3.,10.,180.,180.);line(7.,8.,7.,10.);line(17.,8.,17.,10.);line(12.,14.,12.,17.); }
        "\u{E946}"=>{ arc(3.,3.,18.,0.,360.);line(12.,7.,12.,7.4);line(11.,11.,12.,11.);line(12.,11.,12.,17.); }
        "\u{E81C}"=>{ arc(3.,3.,18.,214.,302.);line(4.,3.,4.,8.);line(4.,8.,9.,8.);line(12.,7.,12.,12.);line(12.,12.,15.,14.); }
        "\u{EDA2}"=>{ box_at(2.,11.,22.,19.);line(2.5,12.,6.,5.);line(6.,5.,18.,5.);line(18.,5.,21.5,12.);line(6.,15.,12.,15.);line(18.,15.,18.3,15.); }
        "\u{E8A1}"=>{ box_at(5.,3.,19.,21.);for k in [8.,12.,16.] {line(9.,k,15.,k);} }
        "\u{E72D}"=>{for (a,b) in [(3.,9.5),(16.,3.),(16.,16.)]{arc(a,b,5.,0.,360.);}line(8.,11.,16.,6.);line(8.,13.,16.,18.);}
        "\u{E8D7}"=>{arc(5.,2.5,14.,0.,360.);line(9.,9.,11.,11.);line(11.,11.,15.,7.);line(8.,16.,7.,21.);line(7.,21.,12.,19.);line(12.,19.,17.,21.);line(17.,21.,16.,16.);}
        "\u{E9D2}"=>{arc(3.,3.,18.,0.,270.);line(12.,3.,12.,12.);line(12.,12.,21.,12.);arc(4.,2.,18.,285.,60.);}
        _=>{arc(9.,3.,12.,-10.,287.);line(16.,3.,13.,7.);line(13.,7.,17.,11.);line(17.,11.,21.,8.);line(10.,12.,3.,19.);line(3.,19.,5.,21.);line(5.,21.,12.,14.);}
    }
    GdipDeletePen(pen);GdipDeleteGraphics(g);true
}
