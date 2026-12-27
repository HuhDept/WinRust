//! A native single-line edit is shown only while placing a text annotation.

use super::*;
use std::cell::Cell;
use windows_sys::Win32::UI::Shell::{DefSubclassProc, SetWindowSubclass};

pub(super) const DONE_EDITING: u32 = WM_APP + 33;
const SUBCLASS: usize = 1;
const EM_SETMARGINS: u32 = 0xD3;
const EM_UNDO: u32 = 0xC7;
const MARGINS: usize = 3; // EC_LEFTMARGIN | EC_RIGHTMARGIN

#[derive(Clone, Copy)]
struct Editor {
    hwnd: HWND,
    font: HFONT,
    scale: f32,
    requested: (i32, i32),
}

thread_local! {
    static EDITOR: Cell<Option<Editor>> = const { Cell::new(None) };
    static COMPOSING: Cell<bool> = const { Cell::new(false) };
}

pub(super) fn active(s: &St) -> bool {
    matches!(s.active_stroke.as_ref().map(|m| &m.stroke), Some(Stroke::Text(..)))
}

pub(super) fn window() -> HWND {
    EDITOR.get().map_or(null_mut(), |edit| edit.hwnd)
}

/// Keep the draft within the selection, with room to use the caret next to an edge.
fn placement(sel: Rect, at: (i32, i32), scale: f32, font_height: i32) -> (Rect, (i32, i32), i32) {
    let pad = (3.0 * scale).round().max(2.0) as i32;
    let min_w = ((120.0 * scale).round() as i32).clamp(1, sel.w());
    let max_w = ((460.0 * scale).round() as i32).clamp(min_w, sel.w());
    let height = (font_height + 2 * pad).min(sel.h());
    let left = (at.0 - pad).clamp(sel.left, sel.right - min_w);
    let top = (at.1 - height / 2).clamp(sel.top, sel.bottom - height);
    let rect = Rect { left, top, right: (left + max_w).min(sel.right), bottom: top + height };
    (rect, (left + pad.min(rect.w() - 1), top + height / 2), pad)
}

fn draft(s: &St) -> Option<(Rect, f32, ink::Ink)> {
    Some((s.sel.filter(|r| r.w() >= 12 && r.h() >= 12)?, s.scale, s.ink))
}

pub(super) unsafe fn click(hw: HWND, pt: (i32, i32)) -> bool {
    let wanted = ST.with_borrow(|slot| {
        let s = slot.as_ref()?;
        let draft = draft(s)?;
        (s.tool == Some(Tool::Text) && draft.0.contains(pt)).then_some(draft)
    });
    let committed = finish(hw, true);
    if let Some((sel, scale, ink)) = wanted {
        begin(hw, sel, pt, scale, ink);
        true
    } else {
        committed
    }
}

unsafe fn begin(hw: HWND, sel: Rect, pt: (i32, i32), scale: f32, ink: ink::Ink) {
    let (rc, pos, pad) = placement(sel, pt, scale, font_height(ink.width, scale));
    let font = font(ink.width, scale);
    let edit = CreateWindowExW(
        0, crate::wide("EDIT").as_ptr(), null(), WS_CHILD | WS_BORDER | ES_AUTOHSCROLL as u32,
        rc.left, rc.top, rc.w(), rc.h(), hw, null_mut(), GetModuleHandleW(null()), null(),
    );
    if edit.is_null() || SetWindowSubclass(edit, Some(edit_proc), SUBCLASS, 0) == 0 {
        if !edit.is_null() { DestroyWindow(edit); }
        DeleteObject(font);
        return;
    }
    let created = ST.with_borrow_mut(|slot| {
        let Some(s) = slot.as_mut() else { return false };
        s.active_stroke = Some(ink::Mark { stroke: Stroke::Text(pos, String::new()), ink });
        true
    });
    if !created {
        DestroyWindow(edit);
        DeleteObject(font);
        return;
    }
    EDITOR.set(Some(Editor { hwnd: edit, font, scale, requested: pt }));
    winrust_common::edits::attach(edit);
    SendMessageW(edit, WM_SETFONT, font as usize, 0);
    SendMessageW(edit, EM_SETMARGINS, MARGINS, ((pad - 1) * 0x10001) as isize);
    ShowWindow(edit, SW_SHOW);
    SetFocus(edit);
}

unsafe extern "system" fn edit_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _: usize, _: usize) -> LRESULT {
    match msg {
        WM_IME_STARTCOMPOSITION => COMPOSING.set(true),
        WM_IME_ENDCOMPOSITION | WM_KILLFOCUS => COMPOSING.set(false),
        // WM_CHAR is only generated for Enter/Esc outside the IME's candidate handling.
        WM_CHAR if !COMPOSING.get() && matches!(wp as u16, VK_RETURN | VK_ESCAPE) => {
            PostMessageW(GetParent(h), DONE_EDITING, h as usize, isize::from(wp as u16 == VK_RETURN));
            return 0;
        }
        WM_CHAR if wp == VK_TAB as usize => return 0,
        _ => {}
    }
    DefSubclassProc(h, msg, wp, lp)
}

pub(super) unsafe fn colors(dc: HDC) -> LRESULT {
    let ink = ST.with_borrow(|slot| slot.as_ref().map_or(STROKE_COLOR, |s| s.ink.color));
    let linear = |shift: u32| {
        let c = ((ink >> shift) & 255u32) as f32 / 255.0;
        if c <= 0.04045 { c / 12.92 } else { ((c + 0.055) / 1.055).powf(2.4) }
    };
    let black = 0.2126 * linear(0) + 0.7152 * linear(8) + 0.0722 * linear(16) > 0.179;
    SetTextColor(dc, ink);
    SetBkColor(dc, if black { 0 } else { 0xFFFFFF });
    // The EDIT paints its own selection and caret over the contrasting solid background.
    GetStockObject(if black { BLACK_BRUSH } else { WHITE_BRUSH }) as LRESULT
}

pub(super) unsafe fn update_ink() {
    let Some(mut edit) = EDITOR.get() else { return };
    let Some((sel, _, ink)) = ST.with_borrow(|slot| slot.as_ref().and_then(draft)) else { return };
    let (rc, pos, pad) = placement(sel, edit.requested, edit.scale, font_height(ink.width, edit.scale));
    let updated = ST.with_borrow_mut(|slot| {
        if let Some(mark) = slot.as_mut().and_then(|s| s.active_stroke.as_mut())
            && let Stroke::Text(at, _) = &mut mark.stroke
        {
            mark.ink = ink;
            *at = pos;
            true
        } else {
            false
        }
    });
    if !updated { return }
    let font = font(ink.width, edit.scale);
    if !font.is_null() {
        SendMessageW(edit.hwnd, WM_SETFONT, font as usize, 0);
        DeleteObject(edit.font);
        edit.font = font;
        EDITOR.set(Some(edit));
    }
    SendMessageW(edit.hwnd, EM_SETMARGINS, MARGINS, ((pad - 1) * 0x10001) as isize);
    SetWindowPos(edit.hwnd, null_mut(), rc.left, rc.top, rc.w(), rc.h(), SWP_NOZORDER | SWP_NOACTIVATE);
    InvalidateRect(edit.hwnd, null(), 1);
    SetFocus(edit.hwnd);
}

pub(super) unsafe fn undo() -> bool {
    let h = window();
    if h.is_null() { return false }
    SendMessageW(h, EM_UNDO, 0, 0);
    SetFocus(h);
    true
}

fn committed_mark(mark: ink::Mark, text: String) -> Option<ink::Mark> {
    let Stroke::Text(pos, _) = mark.stroke else { return None };
    (!text.trim().is_empty()).then_some(ink::Mark { stroke: Stroke::Text(pos, text), ink: mark.ink })
}

pub(super) unsafe fn finish(hw: HWND, accept: bool) -> bool {
    let Some(edit) = EDITOR.take() else { return false };
    let text = if accept {
        let mut units = vec![0u16; GetWindowTextLengthW(edit.hwnd).max(0) as usize + 1];
        let n = GetWindowTextW(edit.hwnd, units.as_mut_ptr(), units.len() as i32).max(0) as usize;
        String::from_utf16_lossy(&units[..n])
    } else {
        String::new()
    };
    ST.with_borrow_mut(|slot| {
        if let Some(s) = slot.as_mut() && active(s)
            && let Some(mark) = s.active_stroke.take().and_then(|mark| committed_mark(mark, text))
        {
            s.undone.clear();
            s.strokes.push(mark);
        }
    });
    let restore_focus = GetFocus() == edit.hwnd;
    COMPOSING.set(false);
    DestroyWindow(edit.hwnd);
    DeleteObject(edit.font);
    if restore_focus { SetFocus(hw); }
    InvalidateRect(hw, null(), 0);
    true
}

pub(super) unsafe fn close() {
    if let Some(edit) = EDITOR.take() {
        DestroyWindow(edit.hwnd);
        DeleteObject(edit.font);
    }
    COMPOSING.set(false);
}

fn font_height(width: f32, scale: f32) -> i32 {
    let base = if width <= 1.8 { 16.0 } else if width <= 3.5 { 22.0 } else { 32.0 };
    (base * scale.max(1.0)).round().max(12.0) as i32
}

unsafe fn font(width: f32, scale: f32) -> HFONT {
    CreateFontW(-font_height(width, scale), 0, 0, 0, 600, 0, 0, 0, 1, 0, 0, 5, 0, crate::wide(ui_face()).as_ptr())
}

pub(super) unsafe fn draw(dc: HDC, pos: (i32, i32), text: &str, ox: i32, oy: i32, scale: f32, ink: ink::Ink) {
    if text.is_empty() { return }
    let font = font(ink.width, scale);
    if font.is_null() { return }
    let old = SelectObject(dc, font);
    let prev_bk = SetBkMode(dc, TRANSPARENT as i32);
    let prev_col = SetTextColor(dc, ink.color);
    let h = font_height(ink.width, scale);
    let (x, y) = (pos.0 - ox, pos.1 - oy - h / 2);
    let w = crate::wide(text);
    let mut tr = RECT { left: x, top: y, right: x, bottom: y + h };
    DrawTextW(dc, w.as_ptr(), w.len().saturating_sub(1) as i32, &mut tr, DT_LEFT | DT_TOP | DT_SINGLELINE | DT_NOPREFIX | DT_NOCLIP);
    SetTextColor(dc, prev_col);
    SetBkMode(dc, prev_bk);
    SelectObject(dc, old);
    DeleteObject(font);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn editor_stays_in_the_selection_at_all_edges() {
        let sel = Rect { left: 100, top: 200, right: 650, bottom: 500 };
        for at in [(100, 200), (375, 350), (649, 499)] {
            let (field, pos, _) = placement(sel, at, 1.5, 33);
            assert!(sel.contains((field.left, field.top)));
            assert!(sel.contains((field.right - 1, field.bottom - 1)));
            assert!(field.contains(pos));
            assert!(field.w() >= 180);
        }
        assert_eq!(placement(sel, (375, 350), 1.5, 33).1, (375, 350));
    }

    #[test]
    fn commits_only_nonblank_annotations_and_keeps_unicode() {
        let make = || ink::Mark { stroke: Stroke::Text((20, 30), String::new()), ink: ink::Ink::default() };
        assert!(committed_mark(make(), " \t".into()).is_none());
        let mark = committed_mark(make(), "Текст 🌍".into()).unwrap();
        assert!(matches!(mark.stroke, Stroke::Text((20, 30), text) if text == "Текст 🌍"));
    }

    #[test]
    fn font_height_scales_with_ink_width_and_dpi() {
        assert!(font_height(1.5, 1.0) < font_height(2.5, 1.0));
        assert!(font_height(2.5, 1.0) < font_height(5.0, 1.0));
        assert_eq!(font_height(2.5, 2.0), font_height(2.5, 1.0) * 2);
    }
}
