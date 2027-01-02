//! List rows report NM_CUSTOMDRAW to the property page. Header notifications
//! go to the list itself and remain the responsibility of tabs::list.
use super::*;
use winrust_common::style::{Pal, mix};

pub(super) unsafe fn attach(list: HWND, sheet: HWND, restore: bool) {
    let page = GetParent(list);
    if restore { crate::properties_style::focus::detach(list); }
    let mut previous = 0;
    if GetWindowSubclass(list, Some(lifetime), THEME_ID, &mut previous) != 0
        && (restore || previous != page as usize)
    {
        RemoveWindowSubclass(previous as HWND, Some(notify), list as usize);
        RemoveWindowSubclass(list, Some(lifetime), THEME_ID);
    }
    if restore || page.is_null() || GetWindowLongW(list, GWL_STYLE) as u32 & LVS_OWNERDRAWFIXED != 0 {
        return;
    }
    if page != sheet && (GetParent(page) != sheet || GetClassLongW(page, GCW_ATOM) != 32770)
        && !hardware(page, sheet)
    {
        return;
    }
    crate::properties_style::focus::attach(list);
    // A page can host several lists, including ones created after the sheet opens.
    if SetWindowSubclass(list, Some(lifetime), THEME_ID, page as usize) != 0
        && SetWindowSubclass(page, Some(notify), list as usize, 0) == 0
    {
        RemoveWindowSubclass(list, Some(lifetime), THEME_ID);
    }
}

unsafe extern "system" fn lifetime(
    h: HWND, m: u32, wp: WPARAM, lp: LPARAM, id: usize, page: usize,
) -> LRESULT {
    if m == WM_NCDESTROY {
        RemoveWindowSubclass(page as HWND, Some(notify), h as usize);
        RemoveWindowSubclass(h, Some(lifetime), id);
    }
    let result = DefSubclassProc(h, m, wp, lp);
    if (m == WM_NCPAINT || (m == WM_PRINT && wp != 0 && lp as i32 & PRF_NONCLIENT != 0))
        && let Some(t) = atmos::current()
    {
        let dc = if m == WM_PRINT { wp as HDC } else { GetWindowDC(h) };
        if !dc.is_null() {
            edge(h, dc, &t.pal);
            if m == WM_NCPAINT { ReleaseDC(h, dc); }
        }
    }
    result
}

// Keep the native non-client layout, including scrollbars. Measure the actual
// top inset so the classic 3D bevel is replaced at the current monitor DPI.
unsafe fn edge(h: HWND, dc: HDC, p: &Pal) {
    let mut r = RECT::default();
    let mut origin = POINT::default();
    if GetWindowRect(h, &mut r) == 0 || ClientToScreen(h, &mut origin) == 0 { return; }
    let thickness = origin.y - r.top;
    if !(1..=12).contains(&thickness) { return; }
    OffsetRect(&mut r, -r.left, -r.top);
    let old = SetDCBrushColor(dc, p.line);
    for i in 0..thickness {
        if i == 1 { SetDCBrushColor(dc, p.bg); }
        FrameRect(dc, &r, GetStockObject(DC_BRUSH));
        InflateRect(&mut r, -1, -1);
    }
    SetDCBrushColor(dc, old);
}

unsafe extern "system" fn notify(
    h: HWND, m: u32, wp: WPARAM, lp: LPARAM, id: usize, _: usize,
) -> LRESULT {
    if m == WM_NCDESTROY { RemoveWindowSubclass(h, Some(notify), id); }
    if m != WM_NOTIFY || lp == 0 { return DefSubclassProc(h, m, wp, lp); }
    let hdr = &*(lp as *const NMHDR);
    if hdr.code != NM_CUSTOMDRAW || hdr.hwndFrom as usize != id {
        return DefSubclassProc(h, m, wp, lp);
    }
    // Let shell extensions handle their own cells, images and post-paint passes.
    let result = DefSubclassProc(h, m, wp, lp);
    if result & CDRF_SKIPDEFAULT as isize != 0 { return result; }
    let Some(t) = atmos::current() else { return result; };
    let draw = &mut *(lp as *mut NMLVCUSTOMDRAW);
    let stage = draw.nmcd.dwDrawStage;
    if stage == CDDS_PREPAINT { return result | CDRF_NOTIFYITEMDRAW as isize; }
    // Hardware uses the system's shared device image list. Only repaint the
    // native icon slot, leaving the model, state icons, hit tests and ownership intact.
    let disk = wp == 1412 && hardware(h, GetAncestor(h, GA_ROOT)) && atmos::unified_windows();
    if disk && stage == CDDS_ITEMPOSTPAINT && draw.dwItemType == LVCDI_ITEM {
        disk_icon(id as HWND, &draw.nmcd, &t.pal);
        return result;
    }
    if stage != CDDS_ITEMPREPAINT && stage != (CDDS_ITEMPREPAINT | CDDS_SUBITEM) { return result; }
    let result = if disk && stage == CDDS_ITEMPREPAINT { result | CDRF_NOTIFYPOSTPAINT as isize } else { result };
    if draw.dwItemType != LVCDI_ITEM { return result; }
    let item = draw.nmcd.dwItemSpec;
    let state = SendMessageW(id as HWND, LVM_GETITEMSTATE, item, (LVIS_SELECTED | LVIS_FOCUSED) as _) as u32;
    let active = GetFocus() as usize == id;
    // The shared list subclass draws a solid line for Ctrl+arrows after native
    // painting, using LVIS_FOCUSED. Only change the transient paint flags here.
    let result = if focus_only(draw, active, state) { result | CDRF_SKIPPOSTPAINT as isize } else { result };
    if !highlight(draw, &t.pal, active, state & LVIS_SELECTED != 0) {
        return result;
    }
    // A subitem may share the row's rectangle. Never paint over earlier cells.
    if stage == CDDS_ITEMPREPAINT {
        let dc = draw.nmcd.hdc;
        let old = SetDCBrushColor(dc, draw.clrTextBk);
        FillRect(dc, &draw.nmcd.rc, GetStockObject(DC_BRUSH));
        SetDCBrushColor(dc, old);
    }
    // The active/inactive fill already shows focus. Suppress the final dotted
    // rectangle on selected rows without changing the list's LVIS_FOCUSED.
    let flags = if state & LVIS_SELECTED != 0 { LVCDRF_NOSELECT | CDRF_SKIPPOSTPAINT } else { LVCDRF_NOSELECT };
    result | flags as isize
}

unsafe fn disk_icon(list: HWND, item: &NMCUSTOMDRAW, p: &Pal) {
    let mut r = RECT { left: LVIR_ICON as _, ..Default::default() };
    if SendMessageW(list, LVM_GETITEMRECT, item.dwItemSpec, &mut r as *mut _ as _) == 0 { return; }
    let width = r.right-r.left;
    let height = r.bottom-r.top;
    let side = width.min(height) - 2;
    if !(8..=96).contains(&side) || width > side*2 || RectVisible(item.hdc,&r) == 0 { return; }
    let selected = SendMessageW(list, LVM_GETITEMSTATE, item.dwItemSpec, LVIS_SELECTED as _) != 0;
    let full = SendMessageW(list, LVM_GETEXTENDEDLISTVIEWSTYLE, 0, 0) as u32 & LVS_EX_FULLROWSELECT != 0;
    let bg = if selected && full {
        if GetFocus() == list { p.active } else { mix(p.bg,p.active,0.72) }
    } else { p.bg };
    ui::fill(item.hdc,r,bg,0);
    ui::item_art::draw(item.hdc,r.left+(width-side)/2,r.top+(height-side)/2,side,true,false);
}

fn focus_only(draw: &mut NMLVCUSTOMDRAW, active: bool, state: u32) -> bool {
    if !active || state & (LVIS_FOCUSED | LVIS_SELECTED) != LVIS_FOCUSED
        || draw.nmcd.uItemState & (CDIS_DISABLED | CDIS_GRAYED | CDIS_DROPHILITED) != 0
    { return false; }
    draw.nmcd.uItemState &= !CDIS_FOCUS;
    true
}

fn highlight(draw: &mut NMLVCUSTOMDRAW, p: &Pal, focused: bool, selected: bool) -> bool {
    let state = draw.nmcd.uItemState;
    if state & (CDIS_DISABLED | CDIS_GRAYED | CDIS_DROPHILITED) != 0 { return false; }
    // comctl32 reuses the same custom-draw buffer for successive rows.
    // Always reset text and background before considering this row's state.
    draw.clrTextBk = p.bg;
    draw.clrText = p.text;
    let bg = if selected {
        if focused { p.active } else { mix(p.bg, p.active, 0.72) }
    } else if state & CDIS_HOT != 0 {
        p.hover
    } else {
        return false;
    };
    draw.nmcd.uItemState &= !(CDIS_SELECTED | CDIS_HOT);
    if selected { draw.nmcd.uItemState &= !CDIS_FOCUS; }
    draw.clrTextBk = bg;
    true
}

#[cfg(test)]
mod tests {
    use super::*;
    use winrust_common::style::PALS;

    #[test]
    fn selection_replaces_dotted_focus_and_preserves_checks() {
        let mut d = NMLVCUSTOMDRAW::default();
        d.nmcd.uItemState = CDIS_SELECTED | CDIS_HOT | CDIS_FOCUS | CDIS_CHECKED;
        assert!(highlight(&mut d, &PALS[1], true, true));
        assert_eq!(d.clrTextBk, PALS[1].active);
        assert_eq!(d.nmcd.uItemState, CDIS_CHECKED);
        assert!(highlight(&mut d, &PALS[1], false, true));
        assert_ne!(d.clrTextBk, PALS[1].active);
    }

    #[test]
    fn focus_without_selection_uses_the_solid_cue_even_under_the_mouse() {
        for hot in [0, CDIS_HOT] {
            let mut d = NMLVCUSTOMDRAW::default();
            d.nmcd.uItemState = hot | CDIS_FOCUS | CDIS_CHECKED;
            assert!(!focus_only(&mut d, false, LVIS_FOCUSED));
            assert!(!focus_only(&mut d, true, LVIS_FOCUSED | LVIS_SELECTED));
            assert_eq!(d.nmcd.uItemState, hot | CDIS_FOCUS | CDIS_CHECKED);
            assert!(focus_only(&mut d, true, LVIS_FOCUSED));
            assert_eq!(highlight(&mut d, &PALS[1], true, false), hot != 0);
            assert_eq!(d.nmcd.uItemState, CDIS_CHECKED);
            assert_eq!(d.clrTextBk, if hot != 0 { PALS[1].hover } else { PALS[1].bg });
        }
    }

    #[test]
    fn leave_disabled_normal_and_drop_targets_to_the_control() {
        for state in [0, CDIS_FOCUS, CDIS_DISABLED | CDIS_SELECTED, CDIS_DROPHILITED | CDIS_HOT] {
            let mut d = NMLVCUSTOMDRAW::default();
            d.nmcd.uItemState = state;
            assert!(!highlight(&mut d, &PALS[1], true, state & CDIS_SELECTED != 0));
            assert_eq!(d.nmcd.uItemState, state);
        }
    }

    #[test]
    fn following_row_cannot_inherit_the_selected_background() {
        let mut d = NMLVCUSTOMDRAW::default();
        d.nmcd.uItemState = CDIS_SELECTED;
        assert!(highlight(&mut d, &PALS[1], true, true));
        assert_eq!(d.clrTextBk, PALS[1].active);
        assert!(!highlight(&mut d, &PALS[1], true, false));
        assert_eq!(d.clrTextBk, PALS[1].bg);
    }
}
