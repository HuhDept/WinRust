//! Native text editing provides selection, paste, undo and IME support.
use super::*;
use crate::{nav, ui, wide};
use windows_sys::Win32::{Graphics::Gdi::*, UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass}};
use std::ptr::null_mut;

const EM_LIMITTEXT: u32 = 0xc5;
const EM_SETSEL: u32 = 0xb1;
pub(super) const FIELD: i32 = 101;

pub(super) unsafe fn place(hwnd: HWND) {
    let edit = ui::edit_field(hwnd, FIELD);
    if edit.is_null() || !APP.with_borrow(|a| a.search_focused) { return; }
    let (dpi, font) = APP.with_borrow(|a| (a.dpi, a.fonts[0]));
    let [l,y,_,b] = search_rect();
    let p = |v: i32| v*dpi/96;
    let field = RECT { left: p(l+nav::SEARCH_ICON), top:p(y), right:p(clear_rect()[0]), bottom:p(b) };
    SendMessageW(edit, WM_SETFONT, font as _, 0);
    ui::place_edit(hwnd,edit,field,font,dpi);
}

pub(super) unsafe fn set_search_focus(hwnd: HWND, focused: bool) {
    let mut edit = ui::edit_field(hwnd,FIELD);
    if focused {
        if edit.is_null() {
            edit = CreateWindowExW(0, windows_sys::core::w!("EDIT"), null(), WS_CHILD | ES_AUTOHSCROLL as u32,
                0,0,0,0,hwnd,FIELD as _,null_mut(),null());
            if edit.is_null() { return; }
            SetWindowSubclass(edit, Some(keys),1,0);
            SendMessageW(edit,EM_LIMITTEXT,128,0);
        }
        let query = APP.with_borrow_mut(|a| {
            a.row = None;
            a.focus = None;
            a.armed_reset = false;
            a.search_focused = true;
            a.query.clone()
        });
        place(hwnd);
        SetWindowTextW(edit, wide(&query).as_ptr());
        ShowWindow(edit,SW_SHOWNA);
        SetFocus(edit);
        SendMessageW(edit,EM_SETSEL,0,-1);
    } else {
        APP.with_borrow_mut(|a| a.search_focused = false);
        if !edit.is_null() {
            if GetFocus() == edit { SetFocus(hwnd); }
            let parent = GetParent(edit);
            ShowWindow(if parent == hwnd { edit } else { parent }, SW_HIDE);
        }
    }
    InvalidateRect(hwnd,null(),0);
}

pub(super) unsafe fn changed(hwnd: HWND) {
    let mut buf = [0u16;129];
    let n = GetWindowTextW(ui::edit_field(hwnd,FIELD),buf.as_mut_ptr(),buf.len() as _);
    let value = String::from_utf16_lossy(&buf[..n as usize]);
    APP.with_borrow_mut(|a| {
        if a.query != value {
            a.query = value;
            a.status = None;
            a.armed_reset = false;
            a.scroll = 0;
            a.row = None;
            a.hover = None;
        }
    });
    InvalidateRect(hwnd,null(),0);
}

pub(super) unsafe fn colors(dc: HDC) -> LRESULT {
    let t = ui::settings_theme();
    let fill = if t.light { t.group() } else { t.field() };
    SetTextColor(dc,t.fg);
    SetBkColor(dc,fill);
    SetDCBrushColor(dc,fill);
    GetStockObject(DC_BRUSH) as _
}

unsafe extern "system" fn keys(edit: HWND, msg: u32, wp: WPARAM, lp: LPARAM, id: usize, _: usize) -> LRESULT {
    if msg == WM_NCDESTROY { RemoveWindowSubclass(edit, Some(keys), id); }
    let h = GetAncestor(edit, GA_ROOT);
    if msg == WM_KEYDOWN {
        let k = wp as u16;
        if k == VK_ESCAPE && GetWindowTextLengthW(edit) > 0 {
            SetWindowTextW(edit, windows_sys::core::w!(""));
            return 0;
        }
        if matches!(k, VK_DOWN | VK_UP | VK_RETURN | VK_TAB | VK_ESCAPE | VK_PRIOR | VK_NEXT) {
            set_search_focus(h,false);
            if k == VK_ESCAPE { return 0; }
            if k == VK_RETURN { actions::pick_list(h, |_| i32::MIN); }
            return input::on_keydown(h,msg,wp,lp);
        }
        if matches!(k,VK_K | VK_F) && GetKeyState(VK_CONTROL as _) < 0 {
            SendMessageW(edit,EM_SETSEL,0,-1);
            return 0;
        }
    }
    if msg == WM_CHAR && matches!(wp, 6 | 9 | 11 | 13 | 27) { return 0; }
    DefSubclassProc(edit,msg,wp,lp)
}

#[test]
fn leaving_search_hides_an_unwrapped_edit() {
    unsafe {
        // A hidden owner lets us inspect the edit's own visibility bit without showing UI.
        let owner = CreateWindowExW(0, windows_sys::core::w!("STATIC"), null(), WS_POPUP,
            0,0,100,30,null_mut(),null_mut(),null_mut(),null());
        assert!(!owner.is_null());
        let edit = CreateWindowExW(0, windows_sys::core::w!("EDIT"), null(), WS_CHILD | WS_VISIBLE,
            0,0,100,30,owner,FIELD as _,null_mut(),null());
        assert!(!edit.is_null());
        let visible = || GetWindowLongW(edit, GWL_STYLE) as u32 & WS_VISIBLE != 0;
        assert!(visible());
        set_search_focus(owner, false);
        let hidden = !visible();
        DestroyWindow(owner);
        assert!(hidden);
    }
}
