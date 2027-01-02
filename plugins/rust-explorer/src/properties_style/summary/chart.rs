//! The shell knows about quotas and refreshes these values itself. Do not query
//! a drive by its label, and never calculate proportions from rounded GB strings.
use super::*;
use winrust_common::style::mix;

fn bytes(s: &[u16]) -> Option<u64> {
    let digits: String = String::from_utf16_lossy(s).chars().filter(char::is_ascii_digit).collect();
    digits.parse().ok()
}

unsafe fn amount(page: HWND) -> Option<(u64,u64)> {
    let number = |id| {
        let mut buf = [0;96];
        let n = GetDlgItemTextW(page,id,buf.as_mut_ptr(),buf.len() as i32);
        if n == 0 || n >= 95 { return None; }
        bytes(&buf[..n as usize])
    };
    let used = number(14406)?;
    let free = number(14407)?;
    let total = number(14409)?;
    (total > 0 && used.checked_add(free)? == total).then_some((used,total))
}

// In device pixels. A one-pixel transition keeps both the outer and inner
// circumferences smooth even at fractional DPI. No GDI pen seams or white disc.
fn raster(size: usize, portion: f32, bg: u32, used: u32, free: u32, dot: bool) -> Vec<u32> {
    let mut pixels = Vec::with_capacity(size*size);
    let center = size as f32 * 0.5;
    let outer = center - 0.5;
    let inner = if dot { -1.0 } else { center*0.78 };
    let end = std::f32::consts::TAU * portion;
    let (sin,cos) = end.sin_cos();
    for y in 0..size {
        let dy = center - y as f32 - 0.5;
        for x in 0..size {
            let dx = x as f32 + 0.5 - center;
            let dist = (dx*dx+dy*dy).sqrt();
            let edge = (outer-dist).min(dist-inner)+0.5;
            let color = if edge <= 0.0 { bg } else {
                let mut coverage = edge.min(1.0);
                let mut ink = used;
                if !dot && portion < 1.0 {
                    let before_end = dx*cos - dy*sin;
                    if portion == 0.0 || if portion < 0.5 { dx < 0.0 || before_end > 0.0 }
                        else { dx < 0.0 && before_end > 0.0 } { ink = free; }
                    if (0.012..0.988).contains(&portion) {
                        let mut seam = outer;
                        if dy > 0.0 { seam=dx.abs(); }
                        if dx*sin+dy*cos > 0.0 { seam=seam.min(before_end.abs()); }
                        coverage = coverage.min((seam-center*0.021+0.5).clamp(0.0,1.0));
                    }
                }
                mix(bg,ink,coverage)
            };
            pixels.push(color.swap_bytes() >> 8);
        }
    }
    pixels
}

pub(in crate::properties_style) unsafe fn draw(page: HWND, lp: LPARAM, t: &atmos::Theme) -> bool {
    if lp == 0 {return false;}
    let item = &*(lp as *const DRAWITEMSTRUCT);
    if item.CtlType != ODT_BUTTON || !matches!(item.CtlID,14403|14404|14411)
        || !attached(page).is_some_and(|s| (*s).drive)
        || item.hwndItem != GetDlgItem(page,item.CtlID as i32) {return false;}
    let Some((used,total))=amount(page) else {return false};
    let (dc,mut r)=(item.hDC,item.rcItem);
    let side=(r.right-r.left).min(r.bottom-r.top);
    if !(4..=768).contains(&side) {return false;}
    let saved=SaveDC(dc);
    if saved==0 {return false;}
    let p=t.pal;
    let dot=item.CtlID!=14411;
    let ratio=used as f64/total as f64;
    let accent=mix(p.accent,p.text,0.22);
    let track=mix(t.surface,p.dim,0.49);
    let ink=if item.CtlID==14404 {track} else {accent};
    let pixels=raster(side as usize,ratio as f32,t.surface,ink,track,dot);
    let info=BITMAPINFO{bmiHeader: BITMAPINFOHEADER{
        biSize:size_of::<BITMAPINFOHEADER>() as u32,biWidth:side,biHeight:-side,
        biPlanes:1,biBitCount:32,biCompression:BI_RGB,..Default::default()
    },..Default::default()};
    ui::fill(dc,r,t.surface,0);
    let x=r.left+(r.right-r.left-side)/2;
    let y=r.top+(r.bottom-r.top-side)/2;
    let ok=SetDIBitsToDevice(dc,x,y,side as _,side as _,0,0,0,side as _,pixels.as_ptr() as _,&info,DIB_RGB_COLORS)!=0;
    if ok && !dot {
        let font=ui::font_px(side/5,600,ui::ui_face()) as HFONT;
        if !font.is_null() {
            SelectObject(dc,font);
            SetBkMode(dc,TRANSPARENT as _);
            SetTextColor(dc,p.text);
            let text=w(&format!("{:.0}%",ratio*100.0));
            DrawTextW(dc,text.as_ptr(),-1,&mut r,DT_CENTER|DT_VCENTER|DT_SINGLELINE|DT_NOPREFIX);
            RestoreDC(dc,saved);
            DeleteObject(font);
            return true;
        }
    }
    RestoreDC(dc,saved);
    ok
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_bytes_ignore_local_group_separators_and_reject_placeholders() {
        for s in ["1 024 000 bytes","1,024,000 bytes","1.024.000 байт"] {
            assert_eq!(bytes(&w(s)),Some(1_024_000));
        }
        assert_eq!(bytes(&w("—")),None);
    }
    #[test]
    fn ratio_is_clockwise_and_center_is_transparent_to_surface() {
        for n in [64,91,136,182] {
            for (p,expected) in [(0.,[2,2,2,2]),(0.25,[1,2,2,2]),(0.75,[1,1,1,2]),(1.,[1,1,1,1])] {
                let image=raster(n,p,0,0x10000,0x20000,false);
                assert_eq!(image[(n/2)*n+n/2],0);
                for ((x,y),color) in [(81,19),(81,81),(19,81),(19,19)].into_iter().zip(expected) {
                    assert_eq!(image[(y*n/100)*n+x*n/100],color);
                }
            }
        }
    }
}
