//! A group is a sibling behind the real controls. Paint only its rim and caption.
use super::*;

pub(super) unsafe extern "system" fn paint(h:HWND,m:u32,wp:WPARAM,lp:LPARAM,id:usize,_:usize)->LRESULT {
    if m==WM_NCDESTROY { RemoveWindowSubclass(h,Some(paint),id); }
    if !matches!(m,WM_PRINTCLIENT|WM_PAINT) || !atmos::unified_windows() {
        return DefSubclassProc(h,m,wp,lp);
    }
    let Some(t)=atmos::current() else {return DefSubclassProc(h,m,wp,lp)};
    let mut r=RECT::default();
    GetClientRect(h,&mut r);
    let mut title=[0u16;256];
    let len=GetWindowTextW(h,title.as_mut_ptr(),title.len() as i32);
    let dpi=GetDpiForWindow(h) as i32;
    let px=|n:i32|(n*dpi+48)/96;
    if r.bottom<px(30) || r.right<px(48) || !(1..255).contains(&len) {
        return DefSubclassProc(h,m,wp,lp);
    }
    let mut ps=PAINTSTRUCT::default();
    let dc=if m==WM_PAINT {BeginPaint(h,&mut ps)} else {wp as HDC};
    let saved=SaveDC(dc);
    if saved!=0 {
        let font=typeface::fit(h,dc,&title,r.right-px(24),px(16),false);
        if font.is_null() {SelectObject(dc,SendMessageW(h,WM_GETFONT,0,0) as _);}
        else { SelectObject(dc,font); }
        let opts=if SendMessageW(h,WM_QUERYUISTATE,0,0) as u32 & UISF_HIDEACCEL!=0 { DT_HIDEPREFIX } else {0};
        let w=marks::width(dc,&title,opts);
        let x=match GetWindowLongW(h,GWL_STYLE)&BS_CENTER {
            BS_RIGHT=>r.right-px(12)-w, BS_CENTER=>(r.right-w)/2,_=>px(12)
        }.max(px(4));
        let mut label=RECT {left:x,right:(x+w+2).min(r.right),top:0,bottom:px(16)};
        r.top=px(8);
        let border=SaveDC(dc);
        if border!=0 {
            ExcludeClipRect(dc,px(6),r.top+px(6),r.right-px(6),r.bottom-px(6));
            ui::fill(dc,r,t.pal.line,px(11));
            InflateRect(&mut r,-1,-1);
            ui::fill(dc,r,t.surface,px(11)-2);
            RestoreDC(dc,border);
        }
        let mut bg=label;
        InflateRect(&mut bg,px(3),0);
        ui::fill(dc,bg,t.surface,0);
        SetTextColor(dc,if IsWindowEnabled(h)==0 {t.pal.dim} else {t.pal.text});
        SetBkMode(dc,TRANSPARENT as _);
        DrawTextW(dc,title.as_ptr(),len,&mut label,DT_SINGLELINE|DT_VCENTER|opts);
        RestoreDC(dc,saved);
        if !font.is_null() {DeleteObject(font);}
    }
    if m==WM_PAINT {EndPaint(h,&ps);}
    0
}
