//! Inline pin group title renaming (keyboard, mouse selection, clipboard, IME).

use super::*;
use super::group::{group_rename_hit_byte, reset_caret_timer, stop_caret_timer};
use winrust_common::text_field::TextField;

pub(in crate::fly) unsafe fn start_group_rename(hw: HWND, title_rc: RECT, x: i32) {
    let existing = GROUP_RENAME.with_borrow(|slot| slot.as_ref().map(|r| (r.field.text.clone(), r.field.caret)));
    if let Some((buf, cur)) = existing {
        let hit = group_rename_hit_byte(hw, title_rc, &buf, Some(cur), x);
        GROUP_RENAME.with_borrow_mut(|slot| {
            if let Some(r) = slot.as_mut() {
                r.field.set_position(hit, false);
                r.dragging = true;
            }
        });
        reset_caret_timer(hw);
        SetCapture(hw);
        return;
    }
    if let Some((_, name, _)) = open_group_snapshot() {
        let hit = group_rename_hit_byte(hw, title_rc, &name, None, x);
        let mut field = TextField::from_parts(name, None);
        field.set_position(hit, false);
        GROUP_RENAME.set(Some(GroupRename { field, dragging: true }));
        reset_caret_timer(hw);
        SetCapture(hw);
    }
}

pub(super) unsafe fn cancel_group_rename(hw: HWND) {
    end_group_rename_drag();
    GROUP_RENAME.set(None);
    stop_caret_timer(hw);
}

pub(in crate::fly) unsafe fn commit_group_rename(hw: HWND) {
    end_group_rename_drag();
    stop_caret_timer(hw);
    let Some(mut r) = GROUP_RENAME.take() else { return };
    r.field.cancel_preedit();
    let Some(og) = OPEN_PIN_GROUP.get() else { return };
    let mut layout = lock_pins();
    if layout.rename_group(og.idx, &r.field.text) {
        save_pins(&layout);
    }
}

pub(in crate::fly) unsafe fn handle_group_rename_move(hw: HWND, wp: WPARAM, x: i32) {
    if !GROUP_RENAME.with_borrow(|slot| slot.as_ref().is_some_and(|r| r.dragging)) {
        return;
    }
    if (wp & 1) == 0 /* MK_LBUTTON */ {
        end_group_rename_drag();
    } else if let Some((_, _, members)) = open_group_snapshot() {
        let (fw, sh) = size(Kind::Start);
        let sw = phone::content_w(fw);
        let title_rc = group_title_rect(group_card_rect(sw, sh, members.len()));
        let (buf, cur) = GROUP_RENAME.with_borrow(|slot| slot.as_ref().map(|r| (r.field.text.clone(), r.field.caret)).unwrap_or_default());
        let hit = group_rename_hit_byte(hw, title_rc, &buf, Some(cur), x);
        GROUP_RENAME.with_borrow_mut(|slot| {
            if let Some(r) = slot.as_mut() {
                r.field.set_position(hit, true);
            }
        });
        InvalidateRect(hw, null(), 0);
    }
}

pub(in crate::fly) unsafe fn handle_group_rename_key(hw: HWND, wp: usize) -> bool {
    let vk = wp as u16;
    let ctrl = ime::ctrl_down();
    let shift = ime::shift_down();
    let pasted = (ctrl && vk == VK_V)
        .then(|| crate::hist::get_text_capped(hw, ime::GROUP_RENAME_LIMIT))
        .flatten()
        .map(|s| ime::sanitize_group_name(&s));
    let copy_txt = (ctrl && matches!(vk, VK_C | VK_X))
        .then(|| GROUP_RENAME.with_borrow(|slot| slot.as_ref().map(|r| r.field.selected_text().to_string())))
        .flatten()
        .filter(|s| !s.is_empty());
    let copied = copy_txt.as_deref().is_some_and(|s| crate::hist::set_text(hw, s));
    let action = GROUP_RENAME.with_borrow_mut(|slot| {
        let Some(r) = slot.as_mut() else { return ime::KeyAction::Unhandled };
        ime::field_key(&mut r.field, vk, ctrl, shift, ime::GROUP_RENAME_LIMIT, pasted.as_deref(), |_| copied)
    });
    let handled = action != ime::KeyAction::Unhandled;
    if handled {
        reset_caret_timer(hw);
    }
    handled
}

pub(in crate::fly) unsafe fn handle_group_rename_char(hw: HWND, unit: u16) {
    if unit == 13 {
        commit_group_rename(hw);
        return;
    }
    if unit == b'[' as u16 || unit == b']' as u16 {
        return;
    }
    let changed = GROUP_RENAME.with_borrow_mut(|slot| {
        slot.as_mut().is_some_and(|r| r.field.push_utf16(unit, ime::GROUP_RENAME_LIMIT))
    });
    if changed {
        reset_caret_timer(hw);
    }
}
