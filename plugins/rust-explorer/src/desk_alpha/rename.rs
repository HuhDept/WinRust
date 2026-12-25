//! The desktop's inline rename box in live layered mode: SysListView32's EDIT control is a child of the layered
//! desktop list and the compositor draws its text itself, so the box is widened to fit the whole name and aligned
//! with the label instead of the list's narrow icon cell.
#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use super::font::desktop_logfont;
use std::{cell::{Cell, RefCell}, ptr};

thread_local! {
    /// The EDIT control's font (same face/size as the drawn desktop labels); replaced on the next rename.
    static EDIT_FONT: Cell<isize> = const { Cell::new(0) };
    /// The drawn/client rect of the rename box: the list view may move its EDIT child while typing, so the
    /// compositor draws the box at this fixed rect and puts the native EDIT back on it.
    static BOX: RefCell<Option<RECT>> = const { RefCell::new(None) };
    static BLINK_ON: Cell<bool> = const { Cell::new(true) };
    static BLINK_TIMER: Cell<bool> = const { Cell::new(false) };
}

pub(super) const BLINK_TIMER_ID: usize = 0x0D57;
const BLINK_MS: u32 = 530;

pub(super) fn box_rect() -> Option<RECT> { BOX.with_borrow(|b| *b) }
pub(super) fn blink_on() -> bool { BLINK_ON.get() }
pub(super) fn blink_toggle() { BLINK_ON.set(!BLINK_ON.get()); }
pub(crate) fn reset_blink() { BLINK_ON.set(true); }
pub(super) unsafe fn blink_start(list: HWND) {
    if !BLINK_TIMER.replace(true) {
        BLINK_ON.set(true);
        SetTimer(list, BLINK_TIMER_ID, BLINK_MS, None);
    }
}
pub(super) unsafe fn blink_stop(list: HWND) {
    if BLINK_TIMER.replace(false) { KillTimer(list, BLINK_TIMER_ID); }
    BOX.with_borrow_mut(|b| *b = None);
}

/// Places the rename EDIT control over the desktop label: full displayed name, centred on the icon, sized to the
/// text, and remembers its rect so the list view cannot shrink it while typing.
pub(crate) unsafe fn begin_rename(list: HWND, edit: HWND, item: usize, is_dir: bool, name: &str) {
    let shown = crate::shown_name(name, true);
    let (cw, anchor) = STATE.with_borrow(|s| {
        (s.cw.max(1), s.items.iter().find(|it| it.idx == item).map(|it| (it.cx, it.lbl_top)))
    });
    let lf = desktop_logfont();
    let hf = CreateFontIndirectW(&lf);
    if hf.is_null() {
        crate::ui::select_rename_stem(edit, is_dir, name);
        return;
    }
    let old = EDIT_FONT.replace(hf as isize);
    SendMessageW(edit, WM_SETFONT, hf as usize, 1);
    if old != 0 && old != hf as isize { DeleteObject(old as HGDIOBJ); }
    let dc = GetDC(edit);
    let oldf = SelectObject(dc, hf as HGDIOBJ);
    let mut tm: TEXTMETRICW = std::mem::zeroed();
    GetTextMetricsW(dc, &mut tm);
    let line_h = (tm.tmHeight + tm.tmExternalLeading).max(1);
    let u: Vec<u16> = shown.encode_utf16().collect();
    let mut sz: SIZE = std::mem::zeroed();
    GetTextExtentPoint32W(dc, u.as_ptr(), u.len() as i32, &mut sz);
    SelectObject(dc, oldf);
    ReleaseDC(edit, dc);

    let (pad_x, pad_y) = (crate::ui::sc(8).max(6), crate::ui::sc(4).max(2));
    let min_w = crate::ui::sc(120);
    let max_w = (cw - crate::ui::sc(16)).max(min_w);
    // extra room for a few more typed characters; capped to the desktop width
    let box_w = (sz.cx + pad_x * 2 + crate::ui::sc(16)).max(min_w).min(max_w);
    let box_h = (line_h + pad_y * 2).max(crate::ui::sc(24));
    let (cx, lbl_top) = match anchor {
        Some((cx, top)) => (cx, top),
        None => {
            let mut r = RECT { left: LVIR_ICON as i32, ..std::mem::zeroed() };
            if SendMessageW(list, LVM_GETITEMRECT, item, &mut r as *mut _ as isize) == 0 { (cw / 2, crate::ui::sc(40)) }
            else { ((r.left + r.right) / 2, r.bottom + crate::ui::sc(4)) }
        }
    };
    let left = (cx - box_w / 2).clamp(crate::ui::sc(4), (cw - box_w - crate::ui::sc(4)).max(crate::ui::sc(4)));
    let top = (lbl_top - crate::ui::sc(4)).max(crate::ui::sc(2));
    let er = RECT { left, top, right: left + box_w, bottom: top + box_h };
    BOX.with_borrow_mut(|b| *b = Some(er));
    reset_blink();
    crate::ui::EDIT_ROW.set(item as isize);
    crate::ui::EDIT_RECT.set(er);
    let style = GetWindowLongPtrW(edit, GWL_STYLE);
    SetWindowLongPtrW(edit, GWL_STYLE, style & !(WS_BORDER as isize));
    // EC_LEFTMARGIN | EC_RIGHTMARGIN, both margins in pixels
    SendMessageW(edit, 0x00D3, 0x0003, ((pad_x & 0xFFFF) | ((pad_x & 0xFFFF) << 16)) as isize);
    SetWindowPos(edit, ptr::null_mut(), er.left, er.top, er.right - er.left, er.bottom - er.top,
        SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
    let stem = crate::ui::stem_utf16_len(name, is_dir);
    PostMessageW(edit, EM_SETSEL, 0, stem as isize);
    HideCaret(edit);
}