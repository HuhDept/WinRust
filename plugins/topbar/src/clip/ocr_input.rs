//! OCR overlay mouse selection, keyboard shortcuts, action bar clicks, and clipboard copy.

use std::cell::Cell;
use super::*;
use super::draw::sel_bounds;
use super::ocr_ui::{OcrAction, OcrState, action_bar_layout, hit_action_bar};

thread_local! {
    static DRAGGING: Cell<bool> = const { Cell::new(false) };
}

pub(super) fn active() -> bool {
    ST.with_borrow(|slot| slot.as_ref().is_some_and(|s| s.ocr.is_some()))
}

pub(super) unsafe fn exit(hw: HWND) {
    DRAGGING.set(false);
    text::cancel_overlay();
    if GetCapture() == hw && !wnd::rbtn_cancel_armed() {
        ReleaseCapture();
    }
    ST.with_borrow_mut(|slot| {
        if let Some(s) = slot.as_mut() {
            s.ocr = None;
            s.cursor = IDC_CROSS;
        }
    });
    set_pointer(IDC_CROSS);
    InvalidateRect(hw, null(), 0);
}

unsafe fn copy_and_close(hw: HWND, all: bool) {
    DRAGGING.set(false);
    let text = ST.with_borrow(|slot| {
        let ocr = slot.as_ref()?.ocr.as_ref()?;
        if all { ocr.all_text() } else { ocr.selected_text().or_else(|| ocr.all_text()) }
    });
    let bar = crate::BAR.load(Relaxed) as HWND;
    text::cancel_overlay();
    DestroyWindow(hw);
    if let Some(txt) = text {
        let ok = crate::hist::set_text(bar, &txt);
        text::post_copied(bar, ok);
    }
}

pub(super) unsafe fn on_lbutton_down(hw: HWND, lp: LPARAM) -> LRESULT {
    let pt = ((lp & 0xffff) as i16 as i32, ((lp >> 16) & 0xffff) as i16 as i32);
    let top_hit = ST.with_borrow(|slot| {
        slot.as_ref().and_then(|s| {
            let tb = current_top_bar(s);
            tb.bar.contains(pt).then(|| ui::hit_top_bar(&tb, pt))
        })
    });
    if let Some(hit) = top_hit {
        if hit == Some(TopAction::Close) {
            DestroyWindow(hw);
        }
        return 0;
    }
    let (mut act, mut changed, mut need_capture) = (None, false, false);
    ST.with_borrow_mut(|slot| {
        let (Some(s), Some(sel)) = (slot.as_mut(), slot.as_ref().and_then(|s| s.sel)) else { return };
        let (bounds, keep) = sel_bounds(s, sel);
        let Some(ocr) = s.ocr.as_mut() else { return };
        if ocr.is_loading() {
            return;
        }
        let bar = action_bar_layout(sel, bounds, keep, s.scale);
        if bar.bar.contains(pt) {
            act = hit_action_bar(&bar, pt);
            return;
        }
        let prev = ocr.selection_range();
        let hit = ocr.click_at(sel, pt);
        changed = ocr.selection_range() != prev;
        if hit {
            need_capture = true;
            DRAGGING.set(true);
        }
    });
    if let Some(a) = act {
        match a {
            OcrAction::CopyAll => copy_and_close(hw, true),
            OcrAction::Copy => copy_and_close(hw, false),
            OcrAction::Back => exit(hw),
        }
        return 0;
    }
    if need_capture { SetCapture(hw); }
    if changed { InvalidateRect(hw, null(), 0); }
    0
}

pub(super) unsafe fn on_mouse_move(hw: HWND, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let pt = ((lp & 0xffff) as i16 as i32, ((lp >> 16) & 0xffff) as i16 as i32);
    let (mut cursor, mut changed) = (IDC_ARROW, false);
    ST.with_borrow_mut(|slot| {
        let (Some(s), Some(sel)) = (slot.as_mut(), slot.as_ref().and_then(|s| s.sel)) else { return };
        let (bounds, keep) = sel_bounds(s, sel);
        let tb = current_top_bar(s);
        let Some(ocr) = s.ocr.as_mut() else { return };
        if ocr.is_loading() {
            cursor = IDC_WAIT;
            s.cursor = cursor;
            return;
        }
        if DRAGGING.get() && wp & 1 != 0 {
            let prev = ocr.selection_range();
            if ocr.drag_to(sel, pt) && ocr.selection_range() != prev {
                changed = true;
            }
            cursor = IDC_IBEAM;
            s.cursor = cursor;
            return;
        }
        let bar = action_bar_layout(sel, bounds, keep, s.scale);
        let over_bar = bar.bar.contains(pt);
        let hover = over_bar.then(|| hit_action_bar(&bar, pt)).flatten();
        if hover != ocr.hover_action {
            ocr.hover_action = hover;
            changed = true;
        }
        let over_top_close = tb.bar.contains(pt) && ui::hit_top_bar(&tb, pt) == Some(TopAction::Close);
        cursor = if hover.is_some() || over_top_close {
            IDC_HAND
        } else if over_bar || tb.bar.contains(pt) {
            IDC_ARROW
        } else if ocr.hit_word(sel, pt).is_some() {
            IDC_IBEAM
        } else {
            IDC_ARROW
        };
        s.cursor = cursor;
    });
    set_pointer(cursor);
    if changed { InvalidateRect(hw, null(), 0); }
    0
}

pub(super) unsafe fn on_lbutton_up(hw: HWND) -> LRESULT {
    DRAGGING.set(false);
    if !wnd::rbtn_cancel_armed() && GetCapture() == hw {
        ReleaseCapture();
    }
    0
}

pub(super) unsafe fn on_keydown(hw: HWND, wp: WPARAM) -> LRESULT {
    let ctrl = GetKeyState(VK_CONTROL as i32) < 0;
    let shift = GetKeyState(VK_SHIFT as i32) < 0;
    let alt = GetKeyState(VK_MENU as i32) < 0;
    let (loading, has_sel) = ST.with_borrow(|slot| {
        slot.as_ref().and_then(|s| s.ocr.as_ref()).map_or((false, false), |o| (o.is_loading(), o.has_selection()))
    });
    if wp == VK_ESCAPE as usize {
        if !loading && has_sel {
            ST.with_borrow_mut(|slot| if let Some(ocr) = slot.as_mut().and_then(|s| s.ocr.as_mut()) { ocr.clear_selection(); });
            InvalidateRect(hw, null(), 0);
        } else {
            exit(hw);
        }
        return 0;
    }
    if loading {
        return 0;
    }
    if ctrl && !shift && !alt && wp == b'A' as usize {
        let changed = ST.with_borrow_mut(|slot| {
            let ocr = slot.as_mut()?.ocr.as_mut()?;
            let prev = ocr.selection_range();
            ocr.select_all();
            Some(ocr.selection_range() != prev)
        });
        if changed == Some(true) { InvalidateRect(hw, null(), 0); }
    } else if (ctrl && !shift && !alt && wp == b'C' as usize) || (!ctrl && !shift && !alt && wp == VK_RETURN as usize) {
        copy_and_close(hw, false);
    }
    0
}
