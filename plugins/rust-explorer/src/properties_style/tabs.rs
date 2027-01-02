//! Paint the native tab strip and hairlines; keep Windows' layout and input.
use super::*;
use winrust_common::style::mix;
mod strip;

const WHITE: u32 = 0x00ed_eded;

// Use the same antialiased path as the Explorer toolbar. Each outline
// stays inside the control's hit rectangle, including its focus cue.
unsafe fn outline(dc: HDC, mut r: RECT, diameter: i32, edge: u32, face: u32, thickness: i32) {
    ui::fill(dc, r, edge, diameter);
    InflateRect(&mut r, -thickness, -thickness);
    ui::fill(dc, r, face, (diameter - 2*thickness).max(0));
}

pub(super) unsafe fn attach(h: HWND, part: usize, restore: bool) {
    if part==0 {strip::spacing(h,restore);}
    if restore { RemoveWindowSubclass(h, Some(control), THEME_ID); }
    else { SetWindowSubclass(h, Some(control), THEME_ID, part); }
}

unsafe extern "system" fn control(h: HWND, m: u32, wp: WPARAM, lp: LPARAM, id: usize, part: usize) -> LRESULT {
    if m == WM_NCDESTROY {
        RemoveWindowSubclass(h, Some(control), id);
        return DefSubclassProc(h, m, wp, lp);
    }
    if let Some(t) = atmos::current() {
        if part != 1 && matches!(m, WM_MOUSEMOVE | ui::WM_MOUSELEAVE) { strip::hover(h, m, lp, id, part); }
        if part != 1 && matches!(m, WM_SETFOCUS | WM_KILLFOCUS | WM_UPDATEUISTATE) {
            let result = DefSubclassProc(h, m, wp, lp);
            if IsWindow(h) != 0 { InvalidateRect(h, ptr::null(), 0); }
            return result;
        }
        if m == WM_ERASEBKGND { return 1; }
        if part == 1 && m == WM_NCPAINT { return 0; }
        if m == WM_PAINT || m == WM_PRINTCLIENT || (part == 1 && m == WM_PRINT) {
            let mut ps = PAINTSTRUCT::default();
            let dc = if m == WM_PAINT { BeginPaint(h, &mut ps) } else { wp as HDC };
            let saved = SaveDC(dc);
            let mut r = RECT::default();
            GetClientRect(h, &mut r);
            if part != 1 {
                strip::paint(h, dc, r, t, part as isize - 2);
            } else {
                ui::fill(dc, r, t.surface, 0);
                let top = r.bottom / 2;
                ui::fill(dc, RECT {top, bottom: top+1, ..r}, t.pal.line, 0);
            }
            RestoreDC(dc, saved);
            if m == WM_PAINT { EndPaint(h, &ps); }
            return 0;
        }
    }
    DefSubclassProc(h, m, wp, lp)
}

pub(super) unsafe extern "system" fn list(h: HWND, m: u32, wp: WPARAM, lp: LPARAM, id: usize, hdr: usize) -> LRESULT {
    if m == WM_NCDESTROY { RemoveWindowSubclass(h, Some(list), id); }
    if m == WM_NOTIFY && lp != 0 && let Some(t) = atmos::current() {
        let nm = &*(lp as *const NMHDR);
        if nm.hwndFrom as usize != hdr || nm.code != NM_CUSTOMDRAW { return DefSubclassProc(h, m, wp, lp); }
        let draw = &*(lp as *const NMCUSTOMDRAW);
        if draw.dwDrawStage == CDDS_PREPAINT { return CDRF_NOTIFYITEMDRAW as isize; }
        if draw.dwDrawStage == CDDS_ITEMPREPAINT {
            let (mut text, dc, r) = ([0;256], draw.hdc, draw.rc);
            let mut item = HDITEMW { mask: HDI_TEXT | HDI_FORMAT, pszText: text.as_mut_ptr(), cchTextMax: text.len() as i32, ..Default::default() };
            if SendMessageW(hdr as HWND, HDM_GETITEMW, draw.dwItemSpec, &mut item as *mut _ as _) == 0 { return CDRF_DODEFAULT as isize; }
            let p = t.pal;
            let col = if draw.uItemState & CDIS_HOT != 0 { p.hover } else { t.surface };
            ui::fill(dc, r, col, 0);
            ui::fill(dc, RECT { left:r.right-1, ..r }, p.line, 0);
            let saved = SaveDC(dc);
            SetBkMode(dc, TRANSPARENT as i32);
            SetTextColor(dc, p.text);
            let mut label = RECT { left:r.left+5, right:r.right-4, ..r };
            let format = item.fmt;
            let direction = if format & (HDF_SORTUP|HDF_SORTDOWN) != 0 {
                if format & HDF_SORTUP != 0 { " \u{2191}" } else { " \u{2193}" }
            } else { "" };
            let text = String::from_utf16_lossy(&text[..text.iter().position(|&x| x == 0).unwrap_or(text.len())]) + direction;
            let align = if format & HDF_RIGHT != 0 { DT_RIGHT } else if format & HDF_CENTER != 0 { DT_CENTER } else { DT_LEFT };
            DrawTextW(dc, w(&text).as_ptr(), -1, &mut label, DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS | DT_NOPREFIX | align);
            RestoreDC(dc,saved);
            return CDRF_SKIPDEFAULT as isize;
        }
    }
    DefSubclassProc(h,m,wp,lp)
}

pub(super) fn plain_command(style: u32) -> bool {
    style & 15 <= 1 && style & (BS_BITMAP | BS_ICON | BS_MULTILINE | BS_LEFT | BS_RIGHT) as u32 == 0
}

/// Keep native input and skip split buttons, shields, icons and custom controls.
pub(super) unsafe fn command(sheet: HWND, lp: LPARAM, t: &atmos::Theme, page: bool) -> bool {
    if lp == 0 { return false; }
    let hdr = &*(lp as *const NMHDR);
    if hdr.code != NM_CUSTOMDRAW || (!page && !matches!(hdr.idFrom, 1 | 2 | 0x3021)) { return false; }
    let h = hdr.hwndFrom;
    let draw = &*(lp as *const NMCUSTOMDRAW);
    if draw.dwDrawStage != CDDS_PREPAINT || GetParent(h) != sheet || class(h) != "Button" { return false; }
    let style = GetWindowLongW(h, GWL_STYLE) as u32;
    if !plain_command(style) { return false; }
    let mut images = BUTTON_IMAGELIST::default();
    if page && SendMessageW(h, BCM_GETIMAGELIST, 0, &mut images as *mut _ as _) != 0 && images.himl != 0 { return false; }
    let (dc, r) = (draw.hdc, draw.rc);
    let mut label = [0; 128];
    if GetWindowTextW(h, label.as_mut_ptr(), label.len() as i32) <= 0 { return false; }
    let saved = SaveDC(dc);
    if saved == 0 { return false; }
    let state = draw.uItemState;
    let cues = SendMessageW(h, WM_QUERYUISTATE, 0, 0) as u32;
    let disabled = state & CDIS_DISABLED != 0 || IsWindowEnabled(h) == 0;
    let focused = GetFocus() == h && cues & UISF_HIDEFOCUS == 0;
    let unified = atmos::unified_windows();
    let primary = !page && hdr.idFrom == 1;
    let apply = !page && hdr.idFrom == 0x3021;
    let p = t.pal;
    let (base, mut edge, ink) = if disabled {
        (mix(p.bg,t.surface,0.50), p.line, mix(p.dim,t.surface,0.29))
    } else if primary {
        let face = mix(p.accent,p.text,0.20);
        (face, mix(face,p.text,0.20), winrust_common::style::on_accent())
    } else if unified && apply {
        (mix(t.surface,p.active,0.38), mix(p.line,p.accent,0.62), p.text)
    } else {
        (if page { p.bg } else { t.surface }, mix(p.line,p.dim,0.17), p.text)
    };
    let hot = state & CDIS_HOT != 0;
    let color = if disabled { base } else if state & CDIS_SELECTED != 0 {
        mix(base, if primary {p.bg} else {p.accent}, 0.18)
    } else if hot { mix(base, p.text, 0.12) } else { base };
    if !disabled && !primary && (hot || style & 15 == 1) { edge = p.accent; }
    let diameter = ((r.bottom-r.top)/2).max(6);
    if page { ui::fill(dc, r, t.surface, 0); } else { dialog_bg(dc, r); }
    let mut local = r;
    if focused {
        outline(dc, local, diameter, WHITE, p.bg, 1);
        InflateRect(&mut local,-2,-2);
    }
    outline(dc, local, diameter - if focused {4} else {0}, edge, color, 1);
    InflateRect(&mut local,-1,-1);
    SelectObject(dc, SendMessageW(h, WM_GETFONT, 0, 0) as _);
    SetBkMode(dc, TRANSPARENT as i32);
    SetTextColor(dc, ink);
    let flags = if cues & UISF_HIDEACCEL != 0 { DT_HIDEPREFIX } else { 0 };
    let mut caption = if unified && !page { marks::command(dc, local, hdr.idFrom, &label, flags, ink) } else { local };
    DrawTextW(dc, label.as_ptr(), -1, &mut caption, flags | DT_CENTER | DT_VCENTER | DT_SINGLELINE);
    RestoreDC(dc,saved);
    true
}
