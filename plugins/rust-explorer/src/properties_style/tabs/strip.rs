//! The system can reorder and wrap the physical rows when a tab is
//! activated. Query each slot afresh and leave the page origin untouched.
use super::*;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent};

unsafe fn slot(h: HWND, index: isize) -> Option<RECT> {
    let mut r = RECT::default();
    (index >= 0 && SendMessageW(h, TCM_GETITEMRECT, index as usize, (&raw mut r) as _) != 0).then_some(r)
}

// 0 means no hover. 1 belongs to the static hairline subclass.
pub(super) unsafe fn hover(h: HWND, m: u32, lp: LPARAM, id: usize, part: usize) {
    let mut hit = TCHITTESTINFO { pt: POINT { x: lp as i16 as i32, y: (lp >> 16) as i16 as i32 }, flags: 0 };
    let next = if m == WM_MOUSEMOVE { SendMessageW(h, TCM_HITTEST, 0, (&raw mut hit) as _) } else { -1 };
    let old = part as isize - 2;
    if next == old || (next < 0 && old < 0) { return; }
    if next >= 0 && old < 0 {
        let mut track = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: h, dwHoverTime: 0 };
        if TrackMouseEvent(&mut track) == 0 { return; }
    }
    SetWindowSubclass(h, Some(control), id, if next < 0 { 0 } else { next as usize + 2 });
    for i in [old,next] {
        if let Some(r) = slot(h, i) { InvalidateRect(h, &r, 0); }
    }
}

// Redistribute unused space on single-row headers without moving the page
// or changing the native click target for a caption independently of its text.
pub(super) unsafe fn spacing(h:HWND,restore:bool) {
    let mut saved=0;
    if GetWindowSubclass(h,Some(width),THEME_ID,&mut saved)!=0 {
        RemoveWindowSubclass(h,Some(width),THEME_ID);
        SendMessageW(h,TCM_SETMINTABWIDTH,0,saved as _);
    }
    if restore || !atmos::unified_windows() || SendMessageW(h,TCM_GETROWCOUNT,0,0)!=1 {return;}
    let n=SendMessageW(h,TCM_GETITEMCOUNT,0,0);
    if !(2..=10).contains(&n) {return;}
    let mut r=RECT::default();
    GetClientRect(h,&mut r);
    let slots:Vec<_>=(0..n).filter_map(|i|slot(h,i)).collect();
    if slots.len()!=n as usize {return;}
    let room=r.right-slots.iter().map(|s|s.right).max().unwrap_or(r.right)-6;
    let dpi=GetDpiForWindow(h) as i32;
    if room<dpi/24 {return;}
    let Some(min)=(1..=dpi*85/96).rev().find(|&v|slots.iter().map(|s|(v-s.right+s.left).max(0)).sum::<i32>()<=room) else {return;};
    if slots.iter().all(|s|s.right-s.left>=min) {return;}
    let old=SendMessageW(h,TCM_SETMINTABWIDTH,0,min as isize);
    if SendMessageW(h,TCM_GETROWCOUNT,0,0)!=1 || SetWindowSubclass(h,Some(width),THEME_ID,old as _) == 0 {
        SendMessageW(h,TCM_SETMINTABWIDTH,0,old);
    }
}
unsafe extern "system" fn width(h: HWND,m:u32,wp:WPARAM,lp:LPARAM,id:usize,_:usize)->LRESULT {
    if m==WM_NCDESTROY {RemoveWindowSubclass(h,Some(width),id);}
    DefSubclassProc(h,m,wp,lp)
}

fn indicator(r: RECT, dpi: i32) -> RECT {
    let w = r.right - r.left;
    let length = (w / 2).min((34*dpi + 48)/96);
    let left = r.left + (w - length)/2;
    RECT { left, right: left + length, top: r.bottom - (dpi/64).max(2), bottom: r.bottom }
}

pub(super) unsafe fn paint(h: HWND, dc: HDC, area: RECT, t: &atmos::Theme, hot: isize) {
    let count = SendMessageW(h, TCM_GETITEMCOUNT, 0, 0);
    let active = SendMessageW(h, TCM_GETCURSEL, 0, 0);
    let mut page = area;
    SendMessageW(h, TCM_ADJUSTRECT, 0, (&raw mut page) as _);
    ExcludeClipRect(dc, page.left, page.top, page.right, page.bottom);
    let dpi = GetDpiForWindow(h).max(96) as i32;
    let px = |v: i32| (v*dpi + 48)/96;
    let top = (page.top - 2).max(0);
    let p = t.pal;
    let frame = RECT { top, ..area };
    if RectVisible(dc, &frame) != 0 {
        dialog_bg(dc, frame);
        outline(dc, frame, px(10), p.line, t.surface, 1);
    }
    if top<=0 || !matches!(area.right,1..=16384) {return;}
    let band=RECT{bottom:top,..area};
    if RectVisible(dc,&band)==0 { return; }
    // Compose only the title band off-screen. A mixed native/GDI+ paint can
    // otherwise be presented halfway through drawing the selected caption.
    let mem=CreateCompatibleDC(dc);
    if !mem.is_null() {
        let bitmap=CreateCompatibleBitmap(dc,area.right,top);
        if !bitmap.is_null() {
            let prev=SelectObject(mem,bitmap);
            if !prev.is_null() {
                dialog_bg(mem,band);
                labels(h,mem,t,hot,top,dpi,count,active);
                let ok=BitBlt(dc,0,0,area.right,top,mem,0,0,SRCCOPY);
                SelectObject(mem,prev);
                if ok!=0 {DeleteObject(bitmap);DeleteDC(mem);return;}
            }
            DeleteObject(bitmap);
        }
        DeleteDC(mem);
    }
    dialog_bg(dc,band);
    labels(h,dc,t,hot,top,dpi,count,active);
}

unsafe fn labels(h:HWND,dc:HDC,t:&atmos::Theme,hot:isize,top:i32,dpi:i32,count:isize,active:isize) {
    let p=t.pal;
    let px=|v:i32| (v*dpi+48)/96;
    let state = SendMessageW(h, WM_QUERYUISTATE, 0, 0) as u32;
    let focus = GetFocus() == h && state & UISF_HIDEFOCUS == 0;
    let focused = if focus { SendMessageW(h, TCM_GETCURFOCUS, 0, 0) } else { -1 };
    let flags = if state & UISF_HIDEACCEL == 0 { 0 } else { DT_HIDEPREFIX };
    let unified = atmos::unified_windows();
    // Measure against the real tab slots. Changing WM_SETFONT here could
    // wrap titles without moving the shell extension pages below them.
    let compact = count >= 5 && SendMessageW(h,TCM_GETROWCOUNT,0,0) == 1;
    let face=w(ui::ui_face());
    let size=if compact { (28*dpi+144)/288 } else { px(10) };
    let fonts=[(size,0),(size,(size*8+8)/17),((size-1).max(9), (size*7+8)/17)].map(|(height,advance)|
        CreateFontW(-height,advance,0,0,400,0,0,0,1,0,0,ANTIALIASED_QUALITY as _,0,face.as_ptr()));
    let old=SelectObject(dc,SendMessageW(h,WM_GETFONT,0,0) as _);
    let original=GetCurrentObject(dc,OBJ_FONT as u32);
    SetBkMode(dc, TRANSPARENT as i32);
    for i in 0..count {
        let Some(mut r) = slot(h, i) else { continue; };
        r.bottom = r.bottom.min(top-1);
        if r.bottom <= r.top || RectVisible(dc, &r) == 0 { continue; }
        let mut text = [0; 256];
        let mut item = TCITEMW { mask: TCIF_TEXT, pszText: text.as_mut_ptr(), cchTextMax: text.len() as i32, ..Default::default() };
        if SendMessageW(h, TCM_GETITEMW, i as usize, (&raw mut item) as _) == 0 { continue; }
        let selected = i == active;
        if r.left > px(3) {
            let pad = (r.bottom - r.top)/4;
            ui::fill(dc, RECT { right:r.left+1, top:r.top+pad, bottom:r.bottom-pad, ..r }, mix(p.line,p.dim,0.44), 0);
        }
        let tile = RECT { left: r.left+px(2), right: r.right-px(2), top: r.top+1, bottom: r.bottom-1 };
        if i == focused {
            outline(dc, tile, px(9), p.text, t.surface, 1);
        } else if selected && unified {
            ui::fill(dc, tile, mix(t.surface, WHITE, 0.045), px(9));
        } else if i == hot {
            ui::fill(dc, tile, mix(p.bg,p.hover,0.68), px(9));
        }
        if selected {
            let accent = indicator(r, dpi);
            ui::fill(dc, accent, mix(p.accent,p.text,0.32), accent.bottom-accent.top);
        }
        let ink = if selected { WHITE } else if i == hot { p.text } else { mix(p.dim,p.text,0.60) };
        SetTextColor(dc, ink);
        r.left += px(1);
        r.right -= px(1);
        r.bottom -= 1;
        let available=r.right-r.left;
        let mut best=original;
        let mut gap=-1;
        let desired=if unified && marks::known(&text) {px(13)} else {0};
        for &font in &fonts {
            if font.is_null() {continue;}
            SelectObject(dc,font);
            let spare=available-marks::width(dc,&text,DT_HIDEPREFIX);
            if spare>gap {best=font;gap=spare;}
            if spare>=desired || (gap>=0 && spare==gap && font==fonts[1] && spare<px(6)) {break;}
        }
        SelectObject(dc,best);
        if unified { r = marks::tab(dc,r,&text,dpi,if selected {mix(p.accent,p.text,0.65)} else {mix(p.accent,p.text,0.48)}); }
        DrawTextW(dc, text.as_ptr(), -1, &mut r, DT_SINGLELINE | DT_VCENTER | DT_CENTER | DT_END_ELLIPSIS | flags);
    }
    if !old.is_null() {SelectObject(dc,old);}
    for font in fonts { if !font.is_null() { DeleteObject(font); } }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn indicator_stays_centered_inside_each_native_row() {
        for dpi in [96,120,144,192,240] {
            for width in [44,67,92,143,242] {
                let r = RECT { left: 100, top: 28, right: 100+width, bottom: 51 };
                let line = indicator(r,dpi);
                assert!(line.left > r.left && line.right < r.right && line.top > r.top);
                assert_eq!(line.bottom,r.bottom);
                assert!((line.left+line.right-r.left-r.right).abs() <= 1);
            }
        }
    }
}
