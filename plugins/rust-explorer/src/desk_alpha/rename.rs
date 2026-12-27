//! The desktop's inline rename box in live layered mode: SysListView32's EDIT control is a child of the layered
//! desktop list and the compositor draws its text itself. The box follows the desktop label's own wrap width and
//! GDI font (the same `wrap_label` / label mask code), wraps the whole name instead of forcing one line, and is
//! centred on the icon; pointer selection uses those same wrapped lines, and the EDIT still owns keyboard input.
#![allow(unsafe_op_in_unsafe_fn)]
use super::*;
use super::font::desktop_logfont;
use super::edit_box;
use crate::w;
use std::{cell::{Cell, RefCell}, ptr};

thread_local! {
    /// The EDIT control's font (same face/size as the drawn desktop labels); replaced on the next rename.
    static EDIT_FONT: Cell<isize> = const { Cell::new(0) };
    /// The drawn/client rect of the rename box: the list view may move its EDIT child while typing, so the
    /// compositor draws the box at this fixed rect and puts the native EDIT back on it.
    static BOX: RefCell<Option<RECT>> = const { RefCell::new(None) };
    /// (icon centre x, label top, label wrap width, desktop width) of the item being renamed.
    static ANCHOR: RefCell<Option<(i32, i32, i32, i32)>> = const { RefCell::new(None) };
    static BLINK_ON: Cell<bool> = const { Cell::new(true) };
    static BLINK_TIMER: Cell<bool> = const { Cell::new(false) };
    static MOUSE_SELECTION: Cell<Option<DragSelection>> = const { Cell::new(None) };
    static REVERSE_SELECTION: Cell<Option<(HWND, usize, usize)>> = const { Cell::new(None) };
}

#[derive(Clone, Copy)]
struct DragSelection { edit: HWND, anchor: usize, word_end: Option<usize> }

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
    ANCHOR.with_borrow_mut(|a| *a = None);
}

unsafe fn box_for(lines: i32, line_h: i32) -> Option<RECT> {
    let (cx, lbl_top, max_lbl_w, cw) = ANCHOR.with_borrow(|a| *a)?;
    let (pad_x, pad_y) = edit_box::padding();
    let box_w = (max_lbl_w + pad_x * 2).max(crate::ui::sc(64));
    let box_h = (line_h * lines.max(1) + pad_y * 2).max(crate::ui::sc(24));
    let left = (cx - box_w / 2).clamp(crate::ui::sc(4), (cw - box_w - crate::ui::sc(4)).max(crate::ui::sc(4)));
    let top = (lbl_top - pad_y).max(crate::ui::sc(2));
    let r = RECT { left, top, right: left + box_w, bottom: top + box_h };
    BOX.with_borrow_mut(|b| *b = Some(r));
    Some(r)
}

/// Recomputes the box for the current text (it grows by a line when the name wraps further) and returns it.
pub(super) unsafe fn box_for_text(text: &str) -> Option<RECT> {
    let (_, _, max_lbl_w, _) = ANCHOR.with_borrow(|a| *a)?;
    let (pad_x, _) = edit_box::padding();
    let wrap_w = max_lbl_w.max(crate::ui::sc(64) - 2 * pad_x);
    let layout = edit_box::layout_edit_text(text, wrap_w)?;
    box_for(layout.lines.len() as i32, layout.line_h)
}

/// Places the rename EDIT control over the desktop label: full displayed name, centred on the icon, wrapped to the
/// label's own width (like the label), and remembers its rect so the list view cannot shrink or move it while typing.
pub(crate) unsafe fn begin_rename(list: HWND, edit: HWND, item: usize, is_dir: bool, name: &str) {
    MOUSE_SELECTION.set(None);
    REVERSE_SELECTION.set(None);
    let shown = crate::shown_name(name, true);
    let (cw, anchor) = STATE.with_borrow(|s| {
        (s.cw.max(1), s.items.iter().find(|it| it.idx == item).map(|it| (it.cx, it.lbl_top, it.max_lbl_w)))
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
    let (cx, lbl_top, max_lbl_w) = match anchor {
        Some((cx, top, w)) => (cx, top, w.max(24)),
        None => {
            let mut r = RECT { left: LVIR_ICON as i32, ..std::mem::zeroed() };
            if SendMessageW(list, LVM_GETITEMRECT, item, &mut r as *mut _ as isize) == 0 {
                (cw / 2, crate::ui::sc(40), crate::ui::sc(160))
            } else {
                ((r.left + r.right) / 2, r.bottom + crate::ui::sc(4), crate::ui::sc(160))
            }
        }
    };
    ANCHOR.with_borrow_mut(|a| *a = Some((cx, lbl_top, max_lbl_w, cw)));
    let Some(er) = box_for_text(&shown) else { return; };
    reset_blink();
    crate::ui::EDIT_ROW.set(item as isize);
    crate::ui::EDIT_RECT.set(er);
    let style = GetWindowLongPtrW(edit, GWL_STYLE);
    SetWindowLongPtrW(edit, GWL_STYLE, style & !(WS_BORDER as isize));
    let pad_x = crate::ui::sc(8).max(6);
    SendMessageW(edit, 0x00D3, 0x0003, ((pad_x & 0xFFFF) | ((pad_x & 0xFFFF) << 16)) as isize);
    SetWindowPos(edit, ptr::null_mut(), er.left, er.top, er.right - er.left, er.bottom - er.top,
        SWP_NOZORDER | SWP_NOACTIVATE | SWP_FRAMECHANGED);
    // Select only the stem of the *displayed* name, after the list view has filled the box: for `a.b.c.R` that is
    // `a.b.c` (last dot only); a name without an extension (or a folder) is selected whole.
    let stem = crate::ui::stem_utf16_len(&shown, is_dir);
    let _ = crate::wm::LABEL_FULL.post(edit as isize, (w(&shown), stem));
    HideCaret(edit);
}

/// Which end of the range the native keyboard caret is at. EM_GETSEL alone returns sorted offsets.
unsafe fn caret_end(edit: HWND, a: usize, b: usize) -> usize {
    if a == b || GetFocus() != edit { return b; }
    let mut pt = POINT::default();
    if GetCaretPos(&mut pt) == 0 { return b; }
    let xy = (pt.x as u16 as u32) | ((pt.y as u16 as u32) << 16);
    let at = SendMessageW(edit, EM_CHARFROMPOS, 0, xy as LPARAM) as u16 as usize;
    if at.abs_diff(a) < at.abs_diff(b) { a } else { b }
}

pub(super) unsafe fn selection_ends(edit: HWND) -> (usize, usize) {
    let (mut lo, mut hi) = (0u32, 0u32);
    SendMessageW(edit, EM_GETSEL, &mut lo as *mut u32 as WPARAM, &mut hi as *mut u32 as LPARAM);
    let (lo, hi) = (lo as usize, hi as usize);
    if REVERSE_SELECTION.get() == Some((edit, hi, lo)) || caret_end(edit, lo, hi) == lo {
        (hi, lo)
    } else {
        (lo, hi)
    }
}

fn mouse_range(drag: DragSelection, at: usize, word: Option<(usize, usize)>) -> (usize, usize) {
    if let Some(end) = drag.word_end {
        let (left, right) = word.unwrap_or((at, at));
        if left < drag.anchor { (end, left) } else { (drag.anchor, end.max(right)) }
    } else {
        (drag.anchor, at)
    }
}

unsafe fn set_mouse_range(edit: HWND, anchor: usize, caret: usize) {
    SendMessageW(edit, EM_SETSEL, anchor, caret as LPARAM);
    // EDIT can move its caret to the high end of a programmatic selection.
    // The drawn caret and subsequent Shift-click follow the pointer.
    REVERSE_SELECTION.set((anchor > caret).then_some((edit, anchor, caret)));
}

/// The EDIT is invisible on the layered desktop. Its own coordinate map cannot
/// follow the drawn box's centring and wrapping, so use the composited layout.
pub(crate) unsafe fn rename_mouse(edit: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    if matches!(msg, WM_KILLFOCUS | WM_NCDESTROY | WM_SETTEXT | EM_SETSEL | EM_REPLACESEL | EM_UNDO)
        || msg == WM_CHAR && wp != 3 // Ctrl+C leaves the range alone.
        || msg == WM_KEYDOWN && matches!(wp as u16, VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN | VK_HOME | VK_END | VK_BACK | VK_DELETE)
    {
        REVERSE_SELECTION.set(None);
    }
    if matches!(msg, WM_CAPTURECHANGED | WM_CANCELMODE | WM_KILLFOCUS | WM_NCDESTROY) {
        if MOUSE_SELECTION.get().is_some_and(|state| state.edit == edit) {
            MOUSE_SELECTION.set(None);
            if msg != WM_CAPTURECHANGED && GetCapture() == edit { ReleaseCapture(); }
        }
        return None;
    }
    if !LIVE_MODE.get() || winrust_common::edits::is_composing(edit) { return None; }
    let held = MOUSE_SELECTION.get().filter(|state| state.edit == edit);
    let press = matches!(msg, WM_LBUTTONDOWN | WM_LBUTTONDBLCLK);
    if !press && !(matches!(msg, WM_MOUSEMOVE | WM_LBUTTONUP) && held.is_some()) { return None; }
    let box_rect = box_rect()?;
    let len = GetWindowTextLengthW(edit).max(0) as usize;
    let mut units = vec![0; len + 1];
    let count = GetWindowTextW(edit, units.as_mut_ptr(), units.len() as i32).max(0) as usize;
    let units = &units[..count];
    let text = String::from_utf16_lossy(units);
    let pt = POINT { x: lp as i16 as i32, y: (lp >> 16) as i16 as i32 };
    let (at, under) = edit_box::hit_text(&text, box_rect.right - box_rect.left, pt)?;
    let word = || under.and_then(|i| winrust_common::edits::word_range_utf16(units, i));
    if press {
        let mut state = DragSelection { edit, anchor: at, word_end: None };
        if wp & 4 != 0 { // MK_SHIFT
            state.anchor = selection_ends(edit).0;
        } else if (msg == WM_LBUTTONDBLCLK || wp & 8 != 0) && let Some((a, b)) = word() {
            state.anchor = a;
            state.word_end = Some(b);
        }
        let (a, b) = mouse_range(state, at, state.word_end.and_then(|_| word()));
        set_mouse_range(edit, a, b);
        SetCapture(edit);
        MOUSE_SELECTION.set((GetCapture() == edit).then_some(state));
    } else if let Some(state) = held {
        let (a, b) = mouse_range(state, at, state.word_end.and_then(|_| word()));
        set_mouse_range(edit, a, b);
        if msg == WM_LBUTTONUP || wp & 1 == 0 {
            MOUSE_SELECTION.set(None);
            if GetCapture() == edit { ReleaseCapture(); }
        }
    }
    Some(0)
}
/// One blink of the caret: only the box is painted again.
pub(super) unsafe fn blink_tick(list: HWND) {
    blink_toggle();
    let dirty = box_rect().map(|r| RECT { left: r.left - 2, top: r.top - 2, right: r.right + 2, bottom: r.bottom + 2 });
    super::render::render_core(list, dirty, None);
}
