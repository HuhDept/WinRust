//! Native controls keep their selection, input and accessibility state. Only
//! their visual focus cue is local to the control, never to the whole dialog.
#![allow(unsafe_op_in_unsafe_fn)]
use winrust_common::style::{atmos, high_contrast};
use std::ptr::null;
use windows_sys::Win32::{
    Foundation::*, Graphics::Gdi::*,
    UI::{Controls::*, Input::KeyboardAndMouse::GetFocus, Shell::*, WindowsAndMessaging::*},
};

const ID: usize = 0x57524643;
const LIST: usize = 1;
const TREE: usize = 2;
const BOX: usize = 3;
const BUTTON: usize = 4;
const COMBO: usize = 5;
const POPUP: usize = 6;
const HIDE: usize = (UISF_HIDEFOCUS << 16) as usize;

fn kind(class: &str, style: i32) -> Option<usize> {
    match class {
        "syslistview32" => Some(LIST),
        "systreeview32" => Some(TREE),
        "listbox" if style & (LBS_OWNERDRAWFIXED | LBS_OWNERDRAWVARIABLE) == 0 => Some(BOX),
        "button" if style & BS_TYPEMASK != BS_OWNERDRAW => Some(BUTTON),
        "combobox" if style & (CBS_OWNERDRAWFIXED | CBS_OWNERDRAWVARIABLE) == 0 => Some(COMBO),
        "combolbox" => Some(POPUP),
        _ => None,
    }
}

unsafe fn popup(h: HWND) -> HWND {
    let mut info = COMBOBOXINFO { cbSize: size_of::<COMBOBOXINFO>() as u32, ..Default::default() };
    GetComboBoxInfo(h, &mut info);
    info.hwndList
}

/// Apply the current preset to a standard control. Safe to repeat on a theme change.
///
/// # Safety
/// Caller owns the control and runs on its UI thread.
pub unsafe fn attach(h: HWND) {
    if h.is_null() { return; }
    let mut cls = [0; 32];
    let len = GetClassNameW(h, cls.as_mut_ptr(), cls.len() as i32);
    if len <= 0 { return; }
    let name = String::from_utf16_lossy(&cls[..len as usize]).to_ascii_lowercase();
    let Some(k) = kind(&name, GetWindowLongW(h, GWL_STYLE)) else { return };
    if atmos::current().is_none() || high_contrast() {
        detach(h);
        return;
    }
    if SetWindowSubclass(h, Some(control), ID, k) == 0 { return; }
    SendMessageW(h, WM_UPDATEUISTATE, UIS_SET as usize | HIDE, 0);
    if k == COMBO { attach(popup(h)); }
}

/// Restore focus policy from the dialog, including changes made since attach.
///
/// # Safety
/// Caller owns the control and runs on its UI thread.
pub unsafe fn detach(h: HWND) {
    let mut k = 0;
    if h.is_null() || GetWindowSubclass(h, Some(control), ID, &mut k) == 0 { return; }
    RemoveWindowSubclass(h, Some(control), ID);
    if k == COMBO { detach(popup(h)); }
    let parent = GetParent(h);
    let hidden = !parent.is_null() && SendMessageW(parent, WM_QUERYUISTATE, 0, 0) as u32 & UISF_HIDEFOCUS != 0;
    let action = if hidden { UIS_SET } else { UIS_CLEAR };
    SendMessageW(h, WM_UPDATEUISTATE, action as usize | HIDE, 0);
    InvalidateRect(h, null(), 0);
}

// A dialog reveals keyboard cues on Tab/Alt. Preserve accelerator underlines
// and pass all other flags through, changing only this control's focus outline.
fn update(wp: usize) -> usize {
    if wp & 0xffff == UIS_CLEAR as usize { wp & !HIDE } else { wp }
}

unsafe extern "system" fn control(h: HWND, m: u32, wp: WPARAM, lp: LPARAM, id: usize, k: usize) -> LRESULT {
    if m == WM_NCDESTROY {
        RemoveWindowSubclass(h, Some(control), id);
        return DefSubclassProc(h, m, wp, lp);
    }
    if m == WM_UPDATEUISTATE && wp != update(wp) {
        let flags = update(wp);
        if flags >> 16 == 0 { return 0; }
        return DefSubclassProc(h, m, flags, lp);
    }
    let result = DefSubclassProc(h, m, wp, lp);
    if !matches!(m, WM_PAINT | WM_PRINTCLIENT | WM_SETFOCUS | WM_KILLFOCUS | WM_THEMECHANGED | WM_SETTINGCHANGE | WM_UPDATEUISTATE) {
        return result;
    }
    if matches!(m, WM_THEMECHANGED | WM_SETTINGCHANGE) {
        if high_contrast() || atmos::current().is_none() { detach(h); }
    } else if m == WM_UPDATEUISTATE && wp as u32 & 0xffff == UIS_INITIALIZE {
        SendMessageW(h, WM_UPDATEUISTATE, UIS_SET as usize | HIDE, 0);
    } else if matches!(m, WM_SETFOCUS | WM_KILLFOCUS) {
        InvalidateRect(h, null(), 0);
    } else if matches!(m, WM_PAINT | WM_PRINTCLIENT) && k != POPUP && k != TREE && GetFocus() == h {
        if let Some(t) = atmos::current() {
            paint(h, k, wp as HDC, t.pal.accent);
        } else {
            detach(h);
        }
    }
    result
}

// Ctrl+arrow can move focus away from the selection. Only that independent
// caret needs a solid cue; selected rows already use the focused fill.
unsafe fn cue(h: HWND, k: usize, clip: &mut RECT) -> Option<RECT> {
    let mut r = RECT::default();
    match k {
        LIST => {
            let at = SendMessageW(h, LVM_GETNEXTITEM, usize::MAX, LVNI_FOCUSED as _);
            if at < 0 || SendMessageW(h, LVM_GETITEMSTATE, at as _, LVIS_SELECTED as _) != 0 { return None; }
            if SendMessageW(h, LVM_GETITEMRECT, at as _, (&raw mut r) as _) == 0 { return None; }
            if SendMessageW(h, LVM_GETVIEW, 0, 0) == LV_VIEW_DETAILS as isize {
                let header = SendMessageW(h, LVM_GETHEADER, 0, 0) as HWND;
                let mut head = RECT::default();
                if !header.is_null() && IsWindowVisible(header) != 0 && GetWindowRect(header, &mut head) != 0 {
                    let mut point = POINT { x: head.left, y: head.bottom };
                    if ScreenToClient(h, &mut point) != 0 { clip.top = clip.top.max(point.y); }
                }
            }
        }
        BOX => {
            let at = SendMessageW(h, LB_GETCARETINDEX, 0, 0);
            if at < 0 || SendMessageW(h, LB_GETSEL, at as _, 0) > 0 { return None; }
            if SendMessageW(h, LB_GETITEMRECT, at as _, (&raw mut r) as _) < 0 { return None; }
        }
        COMBO | BUTTON => {
            r = *clip;
            InflateRect(&mut r, -2, -2);
        }
        _ => return None,
    }
    (r.right > clip.left && r.left < clip.right && r.bottom > clip.top && r.top < clip.bottom).then_some(r)
}

unsafe fn paint(h: HWND, k: usize, supplied: HDC, color: u32) {
    let mut clip = RECT::default();
    GetClientRect(h, &mut clip);
    let Some(r) = cue(h, k, &mut clip) else { return };
    let dc = if supplied.is_null() { GetDC(h) } else { supplied };
    if dc.is_null() { return; }
    let saved = SaveDC(dc);
    if saved != 0 {
        IntersectClipRect(dc, clip.left, clip.top, clip.right, clip.bottom);
        SetDCBrushColor(dc, color);
        FrameRect(dc, &r, GetStockObject(DC_BRUSH));
        RestoreDC(dc, saved);
    }
    if supplied.is_null() { ReleaseDC(h, dc); }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_remove_focus_from_keyboard_cue_changes() {
        let alt = (UISF_HIDEACCEL << 16) as usize;
        assert_eq!(update(UIS_CLEAR as usize | alt | HIDE), UIS_CLEAR as usize | alt);
        assert_eq!(update(UIS_SET as usize | HIDE), UIS_SET as usize | HIDE);
        assert_eq!(update(UIS_INITIALIZE as usize), UIS_INITIALIZE as usize);
    }

    #[test]
    fn skip_edits_and_owner_drawn_controls() {
        assert_eq!(kind("listbox", LBS_NOTIFY), Some(BOX));
        assert_eq!(kind("edit", 0), None);
        assert_eq!(kind("listbox", LBS_OWNERDRAWFIXED), None);
        assert_eq!(kind("combobox", CBS_OWNERDRAWVARIABLE), None);
        assert_eq!(kind("button", BS_OWNERDRAW), None);
    }
}
