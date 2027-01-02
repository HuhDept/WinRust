//! Paint only standard checkbox faces. BUTTON still handles click, Space, accessibility and state.
use super::*;
use winrust_common::style::mix;

pub(super) fn plain(style: i32) -> bool {
    matches!(style & BS_TYPEMASK, BS_CHECKBOX | BS_AUTOCHECKBOX | BS_3STATE | BS_AUTO3STATE)
        && style & (BS_BITMAP | BS_ICON | BS_PUSHLIKE) == 0
}

fn slots(r: RECT, dpi: i32, right: bool) -> Option<(RECT, RECT)> {
    let px = |n: i32| (dpi * n + 48) / 96;
    let side = px(13).min(r.bottom-r.top).min(r.right-r.left);
    if side < 6 { return None; }
    let left = if right { r.right-side } else { r.left };
    let mut label = r;
    if right { label.right = left-px(4); } else { label.left = left+side+px(4); }
    Some((RECT { left, right:left+side, top:r.top, bottom:r.top+side }, label))
}

unsafe fn mark(dc: HDC, area: RECT, t: &atmos::Theme, state: u32, disabled: bool, value: u32) {
    let p = t.pal;
    let checked = matches!(value, BST_CHECKED | BST_INDETERMINATE);
    let down = state & CDIS_SELECTED != 0;
    let hot = state & CDIS_HOT != 0;
    let base = if checked { p.accent } else if hot { p.active } else { p.bg };
    let fill = if disabled { mix(base, t.surface, 0.38) } else if down { mix(base, p.bg, 0.25) }
        else if checked && hot { mix(base, p.text, 0.24) } else { base };
    let edge = if disabled { mix(p.line,p.dim,0.28) } else if hot || down { p.text } else if checked { fill } else { p.dim };
    let side = area.right-area.left;
    let edge_px = (side/12).max(1);
    let diameter = (side/2).max(4);
    ui::fill(dc, area, edge, diameter);
    let mut inside = area;
    InflateRect(&mut inside, -edge_px, -edge_px);
    ui::fill(dc, inside, fill, diameter-2*edge_px);
    if value == BST_INDETERMINATE {
        let weight = (side/7).max(2);
        let top = area.top+(side-weight)/2;
        ui::fill(dc, RECT {left:area.left+side/4, right:area.right-side/4, top, bottom:top+weight}, p.bg, weight);
    } else if value == BST_CHECKED {
        atmos::unified::glyph(dc, area, "\u{E73E}", p.bg);
    }
}

pub(super) unsafe fn draw(page: HWND, lp: LPARAM, t: &atmos::Theme) -> bool {
    if lp == 0 || (*(lp as *const NMHDR)).code != NM_CUSTOMDRAW { return false; }
    let draw = &*(lp as *const NMCUSTOMDRAW);
    let (h,dc,r) = (draw.hdr.hwndFrom,draw.hdc,draw.rc);
    if draw.dwDrawStage != CDDS_PREPAINT || dc.is_null() || GetParent(h) != page || class(h) != "Button" { return false; }
    let style = GetWindowLongW(h, GWL_STYLE);
    if !plain(style) { return false; }
    let mut images = BUTTON_IMAGELIST::default();
    if SendMessageW(h, BCM_GETIMAGELIST, 0, &mut images as *mut _ as _) != 0 && images.himl != 0 { return false; }
    let dpi = (GetDpiForWindow(h) as i32).max(96);
    let Some((mut box_rc,mut text)) = slots(r, dpi, style & BS_LEFTTEXT != 0) else { return false };
    let len = GetWindowTextLengthW(h);
    if !(0..=32767).contains(&len) || (len > 0 && text.right <= text.left) { return false; }
    let mut label = vec![0; len as usize+1];
    GetWindowTextW(h,label.as_mut_ptr(),len+1);
    let value = SendMessageW(h,BM_GETCHECK,0,0) as u32;
    let disabled = draw.uItemState & CDIS_DISABLED != 0 || IsWindowEnabled(h) == 0;
    let cues = SendMessageW(h,WM_QUERYUISTATE,0,0) as u32;
    let mut flags = if cues & UISF_HIDEACCEL != 0 { DT_HIDEPREFIX } else { 0 };
    flags |= match style & BS_CENTER { BS_CENTER => DT_CENTER, BS_RIGHT => DT_RIGHT, _ => DT_LEFT };
    if GetWindowLongW(h,GWL_EXSTYLE) as u32 & WS_EX_RTLREADING != 0 { flags |= DT_RTLREADING; }
    let wrap = style & BS_MULTILINE != 0 || label.contains(&10);
    flags |= if wrap { DT_WORDBREAK } else { DT_SINGLELINE };

    let saved = SaveDC(dc);
    if saved == 0 { return false; }
    SelectObject(dc, SendMessageW(h, WM_GETFONT, 0, 0) as _);
    let mut wrapped_font = ptr::null_mut();
    if wrap && GetDlgCtrlID(h) == 13158 {
        let font = ui::font_px((dpi*11+48)/96,400,ui::ui_face()) as HFONT;
        if !font.is_null() {
            let prev=SelectObject(dc,font);
            let mut probe=text;
            let height=DrawTextW(dc,label.as_ptr(),-1,&mut probe,flags|DT_CALCRECT);
            if height > 0 && height<=text.bottom-text.top && probe.right<=text.right {
                wrapped_font=font;
            } else { SelectObject(dc,prev); DeleteObject(font); }
        }
    }
    SetBkMode(dc,TRANSPARENT as i32);
    SetTextColor(dc, if disabled { t.pal.dim } else { t.pal.text });
    let mut measured = text;
    let height = DrawTextW(dc, label.as_ptr(), -1, &mut measured, flags | DT_CALCRECT);
    let mut metrics = TEXTMETRICW::default();
    GetTextMetricsW(dc,&mut metrics);
    let side = box_rc.bottom-box_rc.top;
    let gap = (r.bottom-r.top-height).max(0);
    text.top += match style & BS_VCENTER { BS_TOP => 0, BS_BOTTOM => gap, _ => gap/2 };
    // On wrapped captions align the mark with the first line rather than the paragraph centre.
    let top = if wrap && height > metrics.tmHeight { text.top+(metrics.tmHeight-side)/2 }
        else { r.top+(r.bottom-r.top-side)/2 };
    box_rc.top = top.clamp(r.top,r.bottom-side);
    box_rc.bottom = box_rc.top+side;
    ui::fill(dc, r, t.surface, 0);
    // Keep the focus cue on the mark, away from wrapped or right-aligned captions.
    if !disabled && GetFocus() == h && cues & UISF_HIDEFOCUS == 0 {
        ui::fill(dc, box_rc, t.pal.text, (side/2).max(4));
        let inset = (dpi/96).max(1).min((side-4)/2);
        InflateRect(&mut box_rc, -inset, -inset);
    }
    mark(dc,box_rc,t,draw.uItemState,disabled,value);
    if len > 0 { DrawTextW(dc,label.as_ptr(),-1,&mut text,flags); }
    RestoreDC(dc,saved);
    if !wrapped_font.is_null() { DeleteObject(wrapped_font); }
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preserve_native_command_buttons_and_custom_icons() {
        assert!(plain(BS_AUTOCHECKBOX | BS_MULTILINE | BS_TOP));
        assert!(plain(BS_AUTO3STATE));
        for style in [BS_DEFPUSHBUTTON, BS_OWNERDRAW, BS_RADIOBUTTON, BS_AUTOCHECKBOX | BS_PUSHLIKE, BS_3STATE | BS_ICON] {
            assert!(!plain(style));
        }
    }
    #[test]
    fn box_and_label_do_not_overlap_at_dialog_dpis() {
        for dpi in [96,120,144,168,192] {
            let r = RECT { left:0, top:0, right:75*dpi/96, bottom:17*dpi/96 };
            let (left,text) = slots(r,dpi,false).unwrap();
            let (right,rtl) = slots(r,dpi,true).unwrap();
            assert!(left.right < text.left && right.left > rtl.right);
            assert_eq!(text.right-text.left,rtl.right-rtl.left);
            assert!(text.right-text.left >= 55*dpi/96);
        }
    }
}
