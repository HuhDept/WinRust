//! Non-activating caption hints for the Settings window.
#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use std::cell::Cell;
use std::time::Instant;

const TIMER: usize = 0x7254;
thread_local! {
    static HINT: Cell<Option<(u32, Instant, HWND)>> = const { Cell::new(None) };
}

unsafe fn dismiss(hwnd: HWND) {
    if let Some((_,_,popup))=HINT.take() {
        KillTimer(hwnd,TIMER);
        if !popup.is_null() && GetWindow(popup,GW_OWNER)==hwnd {DestroyWindow(popup);}
    }
}

unsafe fn tick(hwnd: HWND) {
    let Some((hot,started,popup))=HINT.get() else {return;};
    let mut pt=POINT::default();
    let mut cr=RECT::default();
    if GetForegroundWindow()!=hwnd || !GetCapture().is_null() || GetCursorPos(&mut pt)==0
        || WindowFromPoint(pt)!=hwnd || ScreenToClient(hwnd,&mut pt)==0 || GetClientRect(hwnd,&mut cr)==0
        || started.elapsed().as_millis()>=5450 {
        return dismiss(hwnd);
    }
    let dpi=APP.with_borrow(|a|a.dpi);
    let Some((_,rect))=buttons(cr.right,dpi).into_iter().find(|(code,r)| *code==hot && within(r,pt.x,pt.y))
        else {return dismiss(hwnd);};
    if !popup.is_null() || started.elapsed().as_millis()<440 {return;}
    let cmd=match hot {
        HTMINBUTTON=>SC_MINIMIZE,
        HTMAXBUTTON if IsZoomed(hwnd)!=0=>SC_RESTORE,
        HTMAXBUTTON=>SC_MAXIMIZE,
        _=>SC_CLOSE,
    };
    let mut buf=[0u16;128];
    let len=GetMenuStringW(GetSystemMenu(hwnd,0),cmd,buf.as_mut_ptr(),buf.len() as i32,MF_BYCOMMAND);
    let name=String::from_utf16_lossy(&buf[..len.max(0) as usize]);
    let title=name.split('\t').next().unwrap_or("").replace('&',"");
    let t=theme();
    let popup=winrust_common::style::atmos::caption_tip::show(hwnd,rect,&title,dpi,t.bg,t.fg,t.sep);
    HINT.set(Some((hot,started,popup)));
    if popup.is_null() || SetTimer(hwnd,TIMER,150,None)==0 {dismiss(hwnd);}
}

pub(super) unsafe fn message(hwnd:HWND,msg:u32,wp:WPARAM)->bool {
    match msg {
        WM_TIMER if wp==TIMER=>{ tick(hwnd); return true; }
        WM_NCMOUSEMOVE=>{
            let code=wp as u32;
            if HINT.get().is_some_and(|(hot,_,_)| hot==code) {return false;}
            dismiss(hwnd);
            if matches!(code,HTMINBUTTON|HTMAXBUTTON|HTCLOSE) && BTN.get().1==0 &&
                GetForegroundWindow()==hwnd && SetTimer(hwnd,TIMER,450,None)!=0 {
                HINT.set(Some((code,Instant::now(),std::ptr::null_mut())));
            }
        }
        WM_NCMOUSELEAVE|WM_NCLBUTTONDOWN|WM_NCLBUTTONDBLCLK|WM_NCRBUTTONDOWN|
        WM_MOUSEMOVE|WM_LBUTTONDOWN|WM_KEYDOWN|WM_CANCELMODE|WM_DESTROY|
        WM_SIZE|WM_MOVE|WM_DPICHANGED|WM_KILLFOCUS|WM_ACTIVATE=>dismiss(hwnd),
        _=>{}
    }
    false
}
