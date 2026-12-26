//! Native controls for the shs11 tab strip. The desktop never uses this child window.
#![allow(unsafe_op_in_unsafe_fn)]
use super::*;

pub(super) fn dark11() -> bool {
    winrust_common::style::style() == winrust_common::style::Style::Win11Dark
}
pub(super) const MIN_BTN: i32 = 41;
pub(super) const MAX_BTN: i32 = 42;
pub(super) const EXIT_BTN: i32 = 43;
pub(super) fn caption_hit(width: i32, x: i32, y: i32) -> i32 {
    if !(0..sc(36)).contains(&y) || x >= width { return NONE; }
    match (width - x - 1) / sc(46).max(1) {
        0 => EXIT_BTN, 1 => MAX_BTN, 2 => MIN_BTN, _ => NONE,
    }
}
pub(crate) unsafe fn in_title(h: HWND, p: POINT) -> bool {
    let mut bounds: RECT = std::mem::zeroed();
    GetClientRect(h, &mut bounds);
    let n = ST.with(|s| s.try_borrow().map_or(1,|s| s.tabs.len()));
    caption_hit(bounds.right,p.x,p.y) == NONE && hit(&layout(bounds.right,n),p.x,p.y) == NONE
}
pub(super) unsafe fn caption(dc: HDC, h: HWND, width: i32, hot: i32) {
    let font = kept_font(10,400,winrust_common::style::icon_face()) as HFONT;
    let old = SelectObject(dc,font);
    let max = if IsZoomed(GetParent(h)) != 0 { "\u{E923}" } else { "\u{E922}" };
    for (i,key,g) in [(3,MIN_BTN,"\u{E921}"),(2,MAX_BTN,max),(1,EXIT_BTN,"\u{E8BB}")] {
        let b=rc(width-i*sc(46),0,width-(i-1)*sc(46),sc(34));
        if hot == key { fill(dc,b,if key == EXIT_BTN {0x2311C4} else {pal().active},0); }
        text(dc,g,b,if key == EXIT_BTN && hot == key {0xffffff} else {pal().text},DT_CENTER);
    }
    SelectObject(dc,old);
}
pub(super) unsafe fn sys_icon(dc:HDC, path:&std::path::Path, x:i32, y:i32) -> bool {
    use windows_sys::Win32::UI::Shell::{SIID_FOLDER,SIID_DESKTOPPC};
    thread_local! {
        static CACHE: RefCell<std::collections::HashMap<PathBuf,i32>> = RefCell::new(std::collections::HashMap::new());
    }
    let cached = CACHE.with_borrow(|c| c.get(path).copied());
    let icon = cached.unwrap_or_else(|| {
        let name = path.to_string_lossy();
        let mut i = if this_pc(path) { stock_icon(SIID_DESKTOPPC) }
            else if path.is_absolute() && !name.starts_with(r"\\") && name.starts_with(['C','c']) {
                own_icon(&w(&name))
            } else { -1 };
        if i < 0 { i=stock_icon(SIID_FOLDER); }
        CACHE.with_borrow_mut(|c| {
            if c.len() >= 128 { c.clear(); }
            c.insert(path.to_path_buf(),i);
        });
        i
    });
    let il=small_icons();
    if il==0 || icon<0 { return false; }
    let (mut iw,mut ih)=(0,0);
    ImageList_GetIconSize(il as _,&mut iw,&mut ih);
    ImageList_Draw(il as _,icon,dc,x-iw/2,y-ih/2,ILD_TRANSPARENT) != 0
}
pub(super) unsafe fn paint_commands(dc:HDC,l:&Layout,hot:i32) {
    let selected=ST.with(|s| s.try_borrow().is_ok_and(|s| !s.list.is_null() && SendMessageW(s.list,LVM_GETSELECTEDCOUNT,0,0)>0));
    let mid=(l.new.bottom+l.new.top)/2;
    if mid > 0 { fill(dc,rc(l.new.right+sc(6),mid-sc(10),l.new.right+sc(6)+1,mid+sc(10)),pal().line,0); }
    for (i,r) in l.cmds.iter().enumerate() {
        let k=CMD+i as i32;
        let enabled=selected || (i==2 && unsafe { windows_sys::Win32::System::DataExchange::IsClipboardFormatAvailable(15) } != 0);
        if enabled { glow(dc,k,*r,pal().bg,pal().hover,sc(4),hot==k); }
        let glyph=if i==4 { "\u{E72D}" } else if i==5 { "\u{E74D}" } else { CMD_GLYPHS[i] };
        text(dc,glyph,*r,if enabled { pal().text } else { mix(pal().text,pal().bg,0.51) },DT_CENTER);
    }
    if let Some(r)=l.cmds.last() {
        fill(dc,rc(r.right+sc(6),r.top+sc(8),r.right+sc(6)+1,r.bottom-sc(8)),pal().line,0);
    }
}
