//! A native EDIT can grow taller than the requested line for fonts with
//! unusually large ascenders. A clipping parent keeps its caret inside the field.
use super::*;
use windows_sys::Win32::{Foundation::*, UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass}};
use std::ptr::null_mut;

const HOST: i32 = 4130;

unsafe extern "system" fn host(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM, id: usize, _: usize) -> LRESULT {
    unsafe {
        if msg == WM_NCDESTROY { RemoveWindowSubclass(h, Some(host), id); }
        match msg {
            WM_COMMAND | WM_CTLCOLOREDIT => SendMessageW(GetParent(h),msg,wp,lp),
            WM_ERASEBKGND => 1,
            _ => DefSubclassProc(h,msg,wp,lp),
        }
    }
}

/// # Safety
/// The parent must own a single search field with this ID.
pub unsafe fn edit_field(owner: HWND, id: i32) -> HWND {
    unsafe {
        let host = GetDlgItem(owner, HOST);
        GetDlgItem(if host.is_null() { owner } else { host }, id)
    }
}

/// # Safety
/// The native edit and its selected font must belong to the current UI thread.
pub unsafe fn place_edit(owner: HWND, edit: HWND, field: RECT, font: isize, dpi: i32) -> HWND {
    unsafe {
        let mut container = GetDlgItem(owner, HOST);
        if container.is_null() {
            container = CreateWindowExW(WS_EX_CONTROLPARENT, windows_sys::core::w!("STATIC"), std::ptr::null(),
                WS_CHILD | WS_CLIPCHILDREN | WS_CLIPSIBLINGS, 0,0,0,0,owner,HOST as _,null_mut(),std::ptr::null());
            if !container.is_null() {
                SetWindowPos(container,edit,0,0,0,0,SWP_NOMOVE|SWP_NOSIZE|SWP_NOACTIVATE);
                if SetWindowSubclass(container,Some(host),1,0) == 0 || SetParent(edit,container).is_null() {
                    DestroyWindow(container);
                    container = null_mut();
                }
            }
        }
        let (height, width, clip, y) = metrics(edit, field, font, dpi);
        const EM_SETMARGINS: u32 = 0xd3;
        SendMessageW(edit,EM_SETMARGINS,(EC_LEFTMARGIN|EC_RIGHTMARGIN) as _,0);
        if container.is_null() {
            MoveWindow(edit, field.left, y, width, clip, 1);
            return edit;
        }
        MoveWindow(container,field.left,y,width,clip,1);
        MoveWindow(edit,0,(clip-height)/2,width,height,1);
        ShowWindow(container,SW_SHOWNA);
        container
    }
}

unsafe fn metrics(edit: HWND, field: RECT, font: isize, dpi: i32) -> (i32, i32, i32, i32) {
    unsafe {
        let width = (field.right-field.left).max(1);
        let inset = 2*dpi/96;
        let available = (field.bottom-field.top-2*inset).max(1);
        let mut height = available;
        let dc = GetDC(edit);
        if !dc.is_null() {
            let prev = SelectObject(dc,font as _);
            let mut tm = TEXTMETRICW::default();
            if GetTextMetricsW(dc,&mut tm) != 0 && tm.tmHeight > 0 { height = tm.tmHeight; }
            if !prev.is_null() { SelectObject(dc,prev); }
            ReleaseDC(edit,dc);
        }
        let clip = available.min(height);
        let y = (field.top+field.bottom-clip)/2;
        (height, width, clip, y)
    }
}

/// Center a single-line EDIT and clip tall custom fonts in place. This keeps
/// the native parent and its child IDs intact on pages with multiple edits.
///
/// # Safety
/// The native edit and its selected font must belong to the current UI thread.
/// Pass the field bounds in parent coordinates with horizontal text padding removed.
pub unsafe fn place_inline_edit(edit: HWND, field: RECT, font: isize, dpi: i32) {
    unsafe {
        let (height, width, clip, y) = metrics(edit, field, font, dpi);
        let top = (height - clip) / 2;
        const EM_SETMARGINS: u32 = 0xd3;
        SendMessageW(edit, EM_SETMARGINS, (EC_LEFTMARGIN | EC_RIGHTMARGIN) as _, 0);
        MoveWindow(edit, field.left, y - top, width, height, 1);
        let region = CreateRectRgn(0, top, width, top + clip);
        if !region.is_null() && SetWindowRgn(edit, region, 1) == 0 {
            DeleteObject(region);
        }
    }
}
