//! Recovery dialog geometry and rendering reuse the same roles as the font list.
use super::*;
use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};

fn action(kind: Media) -> &'static str {
    match kind {
        Media::Folder => tr!("rust_settings.select_folder"),
        _ => tr!("rust_settings.open"),
    }
}

pub(super) fn failed() -> &'static str {
    tr!("rust_settings.path_unavailable")
}
pub(super) fn loading() -> &'static str {
    tr!("rust_settings.loading")
}
fn empty() -> &'static str {
    tr!("rust_settings.no_matching_items")
}

struct Layout {
    back: RECT, up: RECT, address: RECT, group: RECT, list: RECT, status: RECT, ok: RECT, cancel: RECT,
    width: i32, height: i32,
}

const WIDTH: i32 = 2 * control::FIELD_MAX + nav::ITEM_H * 5;
fn bounds(dpi: i32, rows: i32, folder: bool) -> Layout {
    let p = |n: i32| n*dpi/96;
    let (width,pad,gap) = (p(WIDTH),p(space::PAGE),p(space::COMPACT));
    let back = RECT { left:pad, top:pad, bottom:pad+p(FIELD_H), right:pad+p(FIELD_H) };
    let up = RECT { left:back.right+gap, right:back.right+gap+p(FIELD_H), ..back };
    let address = RECT { left:up.right+gap, right:width-pad, ..back };
    let top = address.bottom+p(space::CONTROL);
    let group = RECT { left:pad, top, right:width-pad, bottom:top+rows*p(PICK_ROW)+2*p(popup::PAD) };
    let list = RECT { right:group.right-p(scrollbar::HIT_WIDTH), ..inset(group,p(popup::PAD)) };
    let top = group.bottom+p(space::PANEL);
    let cancel = RECT { left:group.right-p(tokens::dialog::BUTTON), right:group.right, top, bottom:top+p(FIELD_H) };
    let primary = if folder { popup::MIN_W } else { tokens::dialog::BUTTON };
    let ok = RECT { left:cancel.left-gap-p(primary), right:cancel.left-gap, ..cancel };
    let status = RECT { left:pad, right:ok.left-gap, ..ok };
    Layout { back, up, address, group, list, status, ok, cancel, width, height:cancel.bottom+pad }
}

pub(super) unsafe fn init(h: HWND, b: &Browser) {
    unsafe {
        winrust_common::style::set_dark_title_bar(h,!b.theme.light);
        let filter = b.kind.filter();
        let title = filter.split_once('\0').map_or(action(b.kind), |(label,_)| label);
        SetWindowTextW(h,wide(title).as_ptr());
        let back = tr!("rust_settings.back");
        let up = tr!("rust_settings.up");
        for (id,label) in [(BACK,back),(UP,up),(IDOK,action(b.kind)),(IDCANCEL,crate::font_picker::cancel())] {
            SetDlgItemTextW(h,id,wide(label).as_ptr());
        }
        for id in [ADDRESS,LIST] { SetWindowSubclass(GetDlgItem(h,id),Some(child),id as _,0); }
        let mut win = RECT::default();
        GetWindowRect(h,&mut win);
        place(h,b,&win,GetDpiForWindow(h) as _);
    }
}

pub(super) unsafe fn place(h: HWND, b: &Browser, center: &RECT, base: i32) {
    unsafe {
        let (mut win,mut client) = (RECT::default(),RECT::default());
        GetWindowRect(h,&mut win);
        GetClientRect(h,&mut client);
        let (dx,dy) = (win.right-win.left-client.right,win.bottom-win.top-client.bottom);
        let mut info = MONITORINFO { cbSize:size_of::<MONITORINFO>() as _, ..Default::default() };
        GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST),&mut info);
        let work = info.rcWork;
        let limit = ((work.right-work.left-dx)*96/WIDTH).min((work.bottom-work.top-dy)*96/bounds(96,3,false).height);
        let dpi = ((base as f64*accessibility::text_scale()).round() as i32).min(limit).max(96);
        let rows = (2..=PICK_MAX as i32).rev().find(|&n| bounds(dpi,n,false).height+dy <= work.bottom-work.top).unwrap_or(2);
        b.rows.set(rows);
        b.dpi.set(dpi);
        let l = bounds(dpi,rows,matches!(b.kind,Media::Folder));
        let (w,height) = (l.width+dx,l.height+dy);
        let x = ((center.left+center.right-w)/2).clamp(work.left,(work.right-w).max(work.left));
        let y = ((center.top+center.bottom-height)/2).clamp(work.top,(work.bottom-height).max(work.top));
        SetWindowPos(h,null_mut(),x,y,w,height,SWP_NOZORDER|SWP_NOACTIVATE);
        let border = frame_color(&b.theme);
        windows_sys::Win32::Graphics::Dwm::DwmSetWindowAttribute(h,34,(&raw const border).cast(),4);
        let fonts = ui::fonts(dpi,winrust_common::style::ui_face());
        let old = b.fonts.replace(fonts);
        let field = ui::edit_field(h,ADDRESS);
        SendMessageW(field,WM_SETFONT,fonts[0] as _,0);
        let pad = space::CONTROL*dpi/96;
        ui::place_edit(h,field,RECT { left:l.address.left+pad,right:l.address.right-pad,..l.address },fonts[0],dpi);
        for (id,r) in [(LIST,l.list),(IDOK,l.ok),(IDCANCEL,l.cancel),(BACK,l.back),(UP,l.up)] {
            let c = GetDlgItem(h,id);
            SendMessageW(c,WM_SETFONT,fonts[0] as _,0);
            MoveWindow(c,r.left,r.top,r.right-r.left,r.bottom-r.top,1);
        }
        for f in old { if f != 0 { DeleteObject(f as _); } }
        SendDlgItemMessageW(h,LIST,LB_SETITEMHEIGHT,0,(PICK_ROW*dpi/96) as _);
        InvalidateRect(h,null(),1);
    }
}

pub(super) unsafe fn paint(h: HWND, b: &Browser) {
    unsafe {
        let mut ps = PAINTSTRUCT::default();
        let dc = BeginPaint(h,&mut ps);
        let dpi = b.dpi.get();
        let l = bounds(dpi,b.rows.get(),matches!(b.kind,Media::Folder));
        let t = b.theme;
        let p = |n: i32| n*dpi/96;
        let rd = |n| if t.square { 0 } else { p(n) };
        FillRect(dc,&ps.rcPaint,b.brushes[0]);
        shape(dc,l.group,t.group(),rd(diameter::GROUP));
        shape(dc,l.address,t.field(),rd(diameter::CONTROL));
        if GetFocus() == ui::edit_field(h,ADDRESS) {
            let r = l.address;
            shape(dc,RECT { left:r.left+p(space::TIGHT),right:r.right-p(space::TIGHT),top:r.bottom-p(text_entry::UNDERLINE),..r },t.accent,0);
        }
        let mut ink = Ink::new(l.status,1.0);
        if b.entries.borrow().is_empty() {
            ink.clip = l.group;
            ink.body(type_scale::BODY,if b.status.get().is_empty() { empty() } else { b.status.get() },l.group,t.dim,DT_CENTER);
            ink.flush(dc,l.group,dpi,&b.fonts.get());
        } else {
            ink.body(type_scale::BODY,b.status.get(),l.status,t.dim,DT_LEFT);
            ink.flush(dc,l.status,dpi,&b.fonts.get());
        }
        if let Some(bar) = thumb(h,b) { shape(dc,bar,t.track(),rd(scrollbar::WIDTH)); }
        EndPaint(h,&ps);
    }
}

pub(super) unsafe fn item(_h: HWND, b: &Browser, item: &DRAWITEMSTRUCT) {
    let (dc,r,id) = (item.hDC,item.rcItem,item.CtlID as i32);
    let t = b.theme;
    let dpi = b.dpi.get();
    let p = |n: i32| n*dpi/96;
    let rd = if t.square { 0 } else { p(diameter::CONTROL) };
    let mut ink = Ink::new(r,1.0);
    let selected = item.itemState & ODS_SELECTED != 0;
    let disabled = item.itemState & ODS_DISABLED != 0;
    unsafe {
        if id == LIST {
            FillRect(dc,&r,b.brushes[2]);
            let entries = b.entries.borrow();
            let Some(e) = entries.get(item.itemID as usize) else { return };
            if selected {
                let bg = if t.contrast { t.accent } else { mix(t.group(),t.fg,surface::NAV_SELECTION) };
                shape(dc,RECT { top:r.top+p(1),bottom:r.bottom-p(1),..r },bg,rd);
            }
            let fg = if selected && t.contrast { t.on_accent } else { t.fg };
            let glyph = if e.folder { "\u{E8B7}" } else if matches!(b.kind,Media::Video) { "\u{E8B2}" } else { "\u{EB9F}" };
            let slot = r.left+p(nav::ICON_SLOT);
            ink.icon(glyph_size::NAV,glyph,RECT { right:slot,..r },if selected && t.contrast { fg } else { t.accent },DT_CENTER);
            ink.body(type_scale::BODY,&e.name,RECT { left:slot,right:r.right-p(space::CONTROL),..r },fg,DT_LEFT);
        } else {
            FillRect(dc,&r,b.brushes[0]);
            let bg = if disabled { t.group() } else if id == IDOK { t.accent } else { t.field() };
            let fg = if disabled { t.dim } else if id == IDOK { t.on_accent } else { t.fg };
            shape(dc,r,if selected { mix(bg,fg,surface::OPTION_HOVER) } else { bg },rd);
            if matches!(id,BACK|UP) {
                ink.icon(glyph_size::BUTTON,if id == BACK { "\u{E72B}" } else { "\u{E74A}" },r,fg,DT_CENTER);
            } else {
                ink.body(type_scale::BODY,if id == IDOK { action(b.kind) } else { crate::font_picker::cancel() },r,fg,DT_CENTER);
            }
        }
        let c = if (id == IDOK && !disabled) || (id == LIST && selected && t.contrast) { t.on_accent } else { t.accent };
        button_focus(item,&t,dpi,c);
        ink.flush(dc,r,dpi,&b.fonts.get());
    }
}


pub(super) unsafe fn thumb(h: HWND, b: &Browser) -> Option<RECT> {
    let dpi = b.dpi.get();
    let rows = b.rows.get();
    let l = bounds(dpi, rows, matches!(b.kind,Media::Folder));
    let count = unsafe { SendDlgItemMessageW(h, LIST, LB_GETCOUNT, 0, 0) } as i32;
    if count <= rows { return None; }
    let first = unsafe { SendDlgItemMessageW(h, LIST, LB_GETTOPINDEX, 0, 0) } as i32;
    let size = l.list.bottom - l.list.top;
    let len = (size*rows/count).max(FIELD_H*dpi/96);
    let top = l.list.top + ((size-len) as i64 * first as i64 / (count-rows) as i64) as i32;
    Some(crate::chrome::scroll_indicator(l.group.right, top, top+len, dpi))
}

pub(super) unsafe fn pointer(h: HWND, b: &Browser, msg: u32, lp: LPARAM) -> bool {
    unsafe {
        if msg == WM_CAPTURECHANGED || msg == WM_LBUTTONUP {
            if b.drag.take().is_some() && GetCapture() == h { ReleaseCapture(); }
            return false;
        }
        let (x,y) = (lp as i16 as i32, (lp >> 16) as i16 as i32);
        let l = bounds(b.dpi.get(), b.rows.get(), matches!(b.kind,Media::Folder));
        if msg == WM_LBUTTONDOWN && winrust_common::ui::chrome::within(&l.address, x, y) {
            SetFocus(winrust_common::ui::edit_field(h, ADDRESS));
            return true;
        }
        let Some(bar) = thumb(h, b) else { return false };
        let len = bar.bottom-bar.top;
        if msg == WM_LBUTTONDOWN && x >= l.list.right && x < l.group.right && y >= l.list.top && y < l.list.bottom {
            b.drag.set(Some(if y >= bar.top && y < bar.bottom { y-bar.top } else { len/2 }));
            SetCapture(h);
        }
        let Some(grab) = b.drag.get() else { return false };
        let max = SendDlgItemMessageW(h, LIST, LB_GETCOUNT, 0, 0) as i32 - b.rows.get();
        let run = (l.list.bottom-l.list.top-len).max(1);
        if max <= 0 { b.drag.take(); ReleaseCapture(); return true; }
        let top = ((y-grab-l.list.top) as i64 * max as i64 / run as i64).clamp(0,max as i64);
        SendDlgItemMessageW(h, LIST, LB_SETTOPINDEX, top as usize, 0);
        InvalidateRect(h, null(), 0);
        true
    }
}

unsafe extern "system" fn child(w: HWND, msg: u32, wp: WPARAM, lp: LPARAM, id: usize, _: usize) -> LRESULT {
    unsafe {
        if msg == WM_NCDESTROY { RemoveWindowSubclass(w, Some(child), id); }
        let h = GetAncestor(w, GA_ROOT);
        if msg == WM_CHAR && wp == 1 && id == ADDRESS as usize { return 0; }
        if msg == WM_KEYDOWN && wp == VK_A as usize && GetKeyState(VK_CONTROL as _) < 0 && id == ADDRESS as usize {
            SendMessageW(w,EM_SETSEL,0,-1);
            return 0;
        }
        if msg == WM_KEYDOWN && id == LIST as usize { InvalidateRect(h,null(),0); }
        if msg == WM_MOUSEWHEEL {
            let top = SendDlgItemMessageW(h, LIST, LB_GETTOPINDEX, 0, 0);
            let delta = (wp >> 16) as i16 as isize;
            SendDlgItemMessageW(h, LIST, LB_SETTOPINDEX, (top - delta.signum() * (delta.abs()/40).max(1)).max(0) as _, 0);
            InvalidateRect(h, null(), 0);
            return 0;
        }
        DefSubclassProc(w, msg, wp, lp)
    }
}

#[test]
fn rows_and_actions_keep_their_size_at_fractional_scales() {
    for dpi in [96,120,144,168,192,240] {
        for n in 2..=PICK_MAX as i32 {
            let l = bounds(dpi,n,false);
            assert_eq!(l.ok.right-l.ok.left, l.cancel.right-l.cancel.left);
            assert!(bounds(dpi,n,true).ok.left < l.ok.left);
            assert_eq!(l.list.bottom-l.list.top,n*(PICK_ROW*dpi/96));
            assert_eq!(l.ok.bottom-l.ok.top,l.address.bottom-l.address.top);
            assert!(l.list.right < l.group.right && l.status.right < l.ok.left);
            assert_eq!(l.cancel.right,l.address.right);
            assert_eq!(l.back.left,l.status.left);
        }
    }
}
