//! Keep the shell's icon and edit HWNDs, including its access keys, selection and IME.
use super::*;
mod check;
mod group;
const SS_ICON: u32 = 3;
const SS_CENTERIMAGE: u32 = 0x200;

pub(super) unsafe fn checkbox(page: HWND, lp: LPARAM, t: &atmos::Theme) -> bool {
    check::draw(page,lp,t)
}

// Do not add a second cue to checks and command buttons that we paint ourselves.
pub(super) unsafe fn custom_button(h: HWND, page: bool) -> bool {
    let style = GetWindowLongW(h, GWL_STYLE);
    let command = tabs::plain_command(style as u32) && GetWindowTextLengthW(h) > 0;
    if !page { return command && matches!(GetDlgCtrlID(h), 1 | 2 | 0x3021); }
    if !command && !check::plain(style) { return false; }
    let mut images = BUTTON_IMAGELIST::default();
    SendMessageW(h, BCM_GETIMAGELIST, 0, &mut images as *mut _ as _) == 0 || images.himl == 0
}

unsafe fn name_field(h: HWND) -> bool { matches!(GetDlgCtrlID(h), 13156 | 14401) }

unsafe fn refresh_frame(h: HWND, restore: bool) {
    if !restore {
        let pad = ((GetDpiForWindow(h) as isize * if name_field(h) { 7 } else { 5 } + 48) / 96).max(3);
        SendMessageW(h, EM_SETMARGINS, (EC_LEFTMARGIN | EC_RIGHTMARGIN) as usize, pad | (pad << 16));
    }
    if name_field(h) {
        SetWindowPos(h,ptr::null_mut(),0,0,0,0,SWP_NOZORDER|SWP_NOACTIVATE|SWP_NOMOVE|SWP_NOSIZE|SWP_FRAMECHANGED);
    }
    RedrawWindow(h, ptr::null(), ptr::null_mut(), RDW_FRAME | RDW_INVALIDATE);
}

pub(super) unsafe fn apply(h: HWND, class: &str, style: u32, restore: bool) {
    if class=="Button" && style & BS_TYPEMASK as u32==BS_GROUPBOX as u32 && style & (BS_BITMAP|BS_ICON) as u32 == 0 {
        if restore { RemoveWindowSubclass(h,Some(group::paint),THEME_ID); }
        else { SetWindowSubclass(h,Some(group::paint),THEME_ID,0); }
    }
    // SS_BITMAP controls already composite their own background. White can be image content.
    if class == "Static" && style & 31 == SS_ICON {
        if restore { RemoveWindowSubclass(h, Some(icon), THEME_ID); }
        else { SetWindowSubclass(h, Some(icon), THEME_ID, 0); }
    } else if class == "Edit" && GetDlgCtrlID(h) == 13065 {
        if restore { RemoveWindowSubclass(h, Some(location), THEME_ID); }
        else if style & (ES_READONLY | ES_AUTOHSCROLL | ES_MULTILINE) as u32 == (ES_READONLY | ES_AUTOHSCROLL) as u32 {
            SetWindowSubclass(h, Some(location), THEME_ID, 0);
        }
    } else if class == "Edit" {
        let mut margins = 0;
        if GetWindowSubclass(h, Some(field), THEME_ID, &mut margins) != 0 {
            if restore {
                RemoveWindowSubclass(h, Some(field), THEME_ID);
                SendMessageW(h, EM_SETMARGINS, 3, margins as isize);
            }
            refresh_frame(h, restore);
        } else if !restore && style & (ES_READONLY | ES_MULTILINE) as u32 == 0
            && (GetWindowLongW(h, GWL_EXSTYLE) as u32 & WS_EX_CLIENTEDGE != 0 || name_field(h)) {
            margins = SendMessageW(h, EM_GETMARGINS, 0, 0) as usize;
            if SetWindowSubclass(h, Some(field), THEME_ID, margins) != 0 { refresh_frame(h, false); }
        }
    }
}

// General / Location is a selectable read-only edit. Keep its actual text untouched,
// and hand it back to the edit control for scrolling, keyboard selection and copy.
unsafe extern "system" fn location(h: HWND, m: u32, wp: WPARAM, lp: LPARAM, id: usize, _: usize) -> LRESULT {
    if m == WM_NCDESTROY { RemoveWindowSubclass(h, Some(location), id); }
    if matches!(m, WM_SETFOCUS | WM_KILLFOCUS) { InvalidateRect(h, ptr::null(), 0); }
    if matches!(m, WM_PAINT | WM_PRINTCLIENT) && GetFocus() != h && let Some(t) = atmos::current() {
        let len = GetWindowTextLengthW(h);
        if !(1..=32767).contains(&len) { return DefSubclassProc(h, m, wp, lp); }
        let mut path = vec![0u16; len as usize + 1];
        GetWindowTextW(h, path.as_mut_ptr(), len+1);
        if !path.contains(&(b'\\' as u16)) { return DefSubclassProc(h, m, wp, lp); }
        let mut ps = PAINTSTRUCT::default();
        let dc = if m == WM_PAINT { BeginPaint(h, &mut ps) } else { wp as HDC };
        let mut r = RECT::default();
        GetClientRect(h, &mut r);
        let saved = SaveDC(dc);
        ui::fill(dc, r, t.surface, 0);
        SelectObject(dc, SendMessageW(h, WM_GETFONT, 0, 0) as _);
        SetBkMode(dc, TRANSPARENT as _);
        SetTextColor(dc, t.pal.text);
        r.left += 1;
        r.right -= 2;
        if atmos::unified_windows() {
            let side = (GetDpiForWindow(h) as i32 * 13 + 48) / 96;
            r = marks::prefix(dc, r, marks::width(dc, &path, DT_NOPREFIX), side, false, "\u{E8B7}", t.pal.text);
        }
        DrawTextW(dc, path.as_ptr(), -1, &mut r, DT_SINGLELINE | DT_NOPREFIX | DT_PATH_ELLIPSIS | DT_END_ELLIPSIS);
        RestoreDC(dc, saved);
        if m == WM_PAINT { EndPaint(h, &ps); }
        return 0;
    }
    DefSubclassProc(h, m, wp, lp)
}

unsafe extern "system" fn icon(h: HWND, m: u32, wp: WPARAM, lp: LPARAM, id: usize, _: usize) -> LRESULT {
    if m == WM_NCDESTROY { RemoveWindowSubclass(h, Some(icon), id); }
    if matches!(m, WM_PAINT | WM_PRINT | WM_PRINTCLIENT) && let Some(t) = atmos::current() {
        // Borrow the current handle on each paint: opening with another app can replace it.
        let image = SendMessageW(h, STM_GETICON, 0, 0) as HICON;
        if image.is_null() { return DefSubclassProc(h, m, wp, lp); }
        let mut r = RECT::default();
        GetClientRect(h, &mut r);
        let mut ps = PAINTSTRUCT::default();
        let dc = if m == WM_PAINT { BeginPaint(h, &mut ps) } else { wp as HDC };
        let saved = SaveDC(dc);
        ui::fill(dc, r, t.surface, 0);
        if summary::emblem(h, dc, r) {
            RestoreDC(dc,saved);
            if m == WM_PAINT { EndPaint(h, &ps); }
            return 0;
        }
        // A non-centred static is sized to its image. A centred one may be larger,
        // so get the intrinsic size without changing the icon or owning its handle.
        let mut x = 0;
        let mut y = 0;
        if GetWindowLongW(h, GWL_STYLE) as u32 & SS_CENTERIMAGE != 0 {
            let mut info = ICONINFO::default();
            if GetIconInfo(image, &mut info) != 0 {
                let mut b = BITMAP::default();
                let mono = info.hbmColor.is_null();
                let src = if mono { info.hbmMask } else { info.hbmColor };
                if GetObjectW(src, size_of::<BITMAP>() as _, &mut b as *mut _ as _) != 0 {
                    let height = if mono { b.bmHeight / 2 } else { b.bmHeight };
                    x = (r.right - b.bmWidth) / 2;
                    y = (r.bottom - height) / 2;
                    r.right = b.bmWidth;
                    r.bottom = height;
                }
                for bmp in [info.hbmColor, info.hbmMask] {
                    if !bmp.is_null() { DeleteObject(bmp); }
                }
            }
        }
        DrawIconEx(dc, x, y, image, r.right, r.bottom, 0, ptr::null_mut(), DI_NORMAL);
        RestoreDC(dc, saved);
        if m == WM_PAINT { EndPaint(h, &ps); }
        return 0;
    }
    DefSubclassProc(h, m, wp, lp)
}

// A single-line EDIT top-aligns its formatting rectangle. Move the entire native
// client area, including its hit tests, selection, caret and IME, into the centre.
unsafe fn center_name(h: HWND, r: &mut RECT) {
    let dc = GetDC(h);
    if dc.is_null() { return; }
    let old = SelectObject(dc, SendMessageW(h, WM_GETFONT, 0, 0) as _);
    let mut tm = TEXTMETRICW::default();
    if GetTextMetricsW(dc,&mut tm) != 0 && tm.tmHeight > 0 {
        let spare = (r.bottom-r.top-tm.tmHeight-1).max(0);
        r.top += spare/2;
        r.bottom -= spare/2;
    }
    if !old.is_null() { SelectObject(dc,old); }
    ReleaseDC(h,dc);
}

unsafe extern "system" fn field(h: HWND, m: u32, wp: WPARAM, lp: LPARAM, id: usize, _: usize) -> LRESULT {
    if m == WM_NCDESTROY { RemoveWindowSubclass(h, Some(field), id); }
    let result = DefSubclassProc(h, m, wp, lp);
    if m == WM_NCCALCSIZE && lp != 0 && name_field(h) && atmos::current().is_some() {
        // The first member of NCCALCSIZE_PARAMS is the client RECT for wParam == TRUE.
        center_name(h, &mut *(lp as *mut RECT));
    } else if m == WM_DPICHANGED_AFTERPARENT {
        refresh_frame(h,false);
    } else if matches!(m, WM_SETFOCUS | WM_KILLFOCUS | WM_ENABLE) {
        RedrawWindow(h, ptr::null(), ptr::null_mut(), RDW_FRAME | RDW_INVALIDATE);
    } else if (m == WM_NCPAINT || (m == WM_PRINT && lp & PRF_NONCLIENT as isize != 0))
        && let Some(t) = atmos::current() {
        let dc = if m == WM_PRINT { wp as HDC } else { GetWindowDC(h) };
        if dc.is_null() { return result; }
        let saved = SaveDC(dc);
        let mut info = WINDOWINFO { cbSize: size_of::<WINDOWINFO>() as _, ..Default::default() };
        if saved != 0 && GetWindowInfo(h, &mut info) != 0 {
            let (w, c) = (info.rcWindow, info.rcClient);
            // Draw only the original non-client frame. Never cover the caret or selected text.
            ExcludeClipRect(dc, c.left-w.left, c.top-w.top, c.right-w.left, c.bottom-w.top);
            let mut r = RECT { right: w.right-w.left, bottom: w.bottom-w.top, ..Default::default() };
            let active = GetFocus() == h;
            let dpi = (GetDpiForWindow(h) as i32).max(96);
            let diameter = (r.bottom * 2 / 5).max(6).min((dpi * 10 + 48) / 96);
            let idle = winrust_common::style::mix(t.pal.line, t.pal.dim, 0.26);
            let edge = if active { t.pal.accent } else if IsWindowEnabled(h) == 0 { t.pal.line } else { idle };
            let weight = if active && name_field(h) { (dpi+48)/96 } else { 1 };
            ui::fill(dc, r, t.surface, 0);
            ui::fill(dc, r, edge, diameter);
            InflateRect(&mut r, -weight, -weight);
            ui::fill(dc, r, t.pal.bg, (diameter-2*weight).max(0));
        }
        if saved != 0 { RestoreDC(dc,saved); }
        if m != WM_PRINT { ReleaseDC(h, dc); }
    }
    result
}
