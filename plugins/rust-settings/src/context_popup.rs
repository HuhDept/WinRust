//! Keep the native tracking loop, keyboard navigation, check states and
//! accessible menu strings. Only the measured rows belong to Settings.
use crate::*;
use windows_sys::Win32::UI::{
    Controls::{DRAWITEMSTRUCT, MEASUREITEMSTRUCT, ODS_CHECKED, ODS_SELECTED, ODT_MENU},
    Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
};

struct Popup {
    menu: HMENU,
    items: Vec<(usize, String)>,
    dpi: i32,
    fonts: [isize;7],
    theme: Theme,
    checks: bool,
}

impl Popup {
    unsafe fn draw(&self, d: &DRAWITEMSTRUCT, label: &str) {
        unsafe {
            let (r,dc,t) = (d.rcItem,d.hDC,self.theme);
            let px = |v| v*self.dpi/96;
            let mut ink = Ink::new(r,1.0);
            let selected = d.itemState & ODS_SELECTED != 0;
            let bg = t.field();
            shape(dc,r,bg,0);
            if selected {
                let row = RECT {left:r.left+px(popup::PAD),right:r.right-px(popup::PAD),..r};
                shape(dc,row,mix(bg,t.fg,surface::OPTION_HOVER),if t.square { 0 } else { px(diameter::MENU_ITEM) });
            }
            let pad = px(popup::PAD+control::TEXT_PAD);
            let mut body = RECT {left:r.left+pad,right:r.right-pad,..r};
            if self.checks {
                let check = RECT {right:body.left+px(space::PANEL),..body};
                if d.itemState & ODS_CHECKED != 0 { ink.icon(glyph_size::CHECK,"\u{E73E}",check,t.accent,DT_CENTER); }
                body.left = check.right+px(space::COMPACT);
            }
            let (title,key) = label.split_once('\t').unwrap_or((label,""));
            if !key.is_empty() {
                ink.body(type_scale::HELPER,key,body,t.dim,DT_RIGHT);
                let saved = SaveDC(dc);
                body.right -= text_width(dc,self.fonts[3],key)+px(space::CONTROL);
                RestoreDC(dc,saved);
            }
            ink.body(type_scale::BODY,title,body,t.fg,DT_LEFT);
            ink.flush(dc,r,self.dpi,&self.fonts);
        }
    }
}

unsafe extern "system" fn handler(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _: usize, data: usize) -> LRESULT {
    unsafe {
        let p = &*(data as *const Popup);
        if msg == WM_MEASUREITEM && lp != 0 {
            let m = &mut *(lp as *mut MEASUREITEMSTRUCT);
            if m.CtlType == ODT_MENU && let Some((_,label)) = p.items.iter().find(|(id,_)| *id == m.itemID as usize) {
                let (title,key) = label.split_once('\t').unwrap_or((label,""));
                let dc = GetDC(h);
                let saved = SaveDC(dc);
                let px = |v| v*p.dpi/96;
                let icon = if p.checks { px(space::PAGE) } else { 0 };
                let shortcut = if key.is_empty() { 0 } else { px(space::PAGE)+text_width(dc,p.fonts[3],key) };
                let width = text_width(dc,p.fonts[0],title)+px(2*(popup::PAD+control::TEXT_PAD))+icon+shortcut;
                RestoreDC(dc,saved);
                ReleaseDC(h,dc);
                m.itemWidth = width.clamp(px(popup::MIN_W),px(popup::MAX_W)) as u32;
                m.itemHeight = px(PICK_ROW) as u32;
                return 1;
            }
        } else if msg == WM_DRAWITEM && lp != 0 {
            let d = &*(lp as *const DRAWITEMSTRUCT);
            if d.CtlType == ODT_MENU && std::ptr::eq(d.hwndItem,p.menu) &&
                let Some((_,label)) = p.items.iter().find(|(id,_)| *id == d.itemID as usize) {
                p.draw(d,label);
                return 1;
            }
        }
        DefSubclassProc(h,msg,wp,lp)
    }
}

pub(crate) unsafe fn track(hwnd: HWND, menu: HMENU, flags: u32, x: i32, y: i32) -> i32 {
    unsafe {
        winrust_common::style::menus();
        let t = theme();
        let native = || TrackPopupMenu(menu,flags,x,y,0,hwnd,null());
        if t.contrast { return native(); }
        let mut items = Vec::new();
        let mut checks = false;
        for pos in 0..GetMenuItemCount(menu) {
            let id = GetMenuItemID(menu,pos);
            let mut buf = [0u16;512];
            let n = GetMenuStringW(menu,pos as u32,buf.as_mut_ptr(),buf.len() as _,MF_BYPOSITION);
            if n <= 0 || id == u32::MAX { continue; }
            let label = String::from_utf16_lossy(&buf[..n as usize]);
            checks |= label.contains('\t');
            items.push((id as usize,label));
        }
        let dpi = (GetDpiForWindow(hwnd) as f64 * accessibility::text_scale()).round() as i32;
        let p = Popup { menu,items,dpi,theme:t,checks,fonts:winrust_common::ui::fonts(dpi,winrust_common::style::ui_face()) };
        let key = (&raw const p) as usize;
        let result = if SetWindowSubclass(hwnd,Some(handler),key,key) != 0 {
            let brush = CreateSolidBrush(t.field());
            let mut info = MENUINFO { cbSize:size_of::<MENUINFO>() as _, fMask:MIM_BACKGROUND,hbrBack:brush,..Default::default() };
            SetMenuInfo(menu,&info);
            for (id,_) in &p.items {
                let item = MENUITEMINFOW { cbSize:size_of::<MENUITEMINFOW>() as _, fMask:MIIM_FTYPE, fType:MFT_OWNERDRAW, ..Default::default() };
                SetMenuItemInfoW(menu,*id as u32,0,&item);
            }
            let result = native();
            RemoveWindowSubclass(hwnd,Some(handler),key);
            info.hbrBack = null_mut();
            SetMenuInfo(menu,&info);
            DeleteObject(brush);
            result
        } else { native() };
        for f in p.fonts { if f != 0 { DeleteObject(f as _); } }
        result
    }
}
