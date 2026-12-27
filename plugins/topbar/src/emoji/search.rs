//! Search editing for the non-activating emoji picker.
use super::*;
use crate::settings::line::Line;
use std::sync::atomic::{AtomicBool, Ordering};

const LIMIT: usize = 96;
pub(super) static IN_MENU: AtomicBool = AtomicBool::new(false);

thread_local! {
    static SEARCH_FOCUS: Cell<bool> = const { Cell::new(false) };
    static SEARCH_DRAG: Cell<bool> = const { Cell::new(false) };
    static SEARCH_REVISION: Cell<u64> = const { Cell::new(0) };
}

pub(super) fn reset() {
    SEARCH_FOCUS.set(false);
    SEARCH_DRAG.set(false);
    SEARCH_REVISION.set(SEARCH_REVISION.get().wrapping_add(1));
    QUERY.set(Line::default());
}

pub(super) fn focused() -> bool { SEARCH_FOCUS.get() }

pub(super) unsafe fn focus(hw: HWND, search: bool) {
    if SEARCH_FOCUS.replace(search) != search {
        InvalidateRect(hw, null(), 0);
    }
}

pub(super) unsafe fn update(hw: HWND, edit: impl FnOnce(&mut Line)) {
    // Native menus and delayed clipboard owners can pump messages. Release the borrow first.
    let mut line = QUERY.with_borrow(Clone::clone);
    let before = line.text.clone();
    let revision = SEARCH_REVISION.get().wrapping_add(1);
    SEARCH_REVISION.set(revision);
    edit(&mut line);
    if HW.get() != hw || !super::keys::is_open() || revision != SEARCH_REVISION.get() { return }
    if line.text != before {
        SEL.set(0);
        SCROLL.set(0);
    }
    QUERY.set(line);
    InvalidateRect(hw, null(), 0);
}

pub(super) unsafe fn input(hw: HWND, vk: u16, ctrl: bool, shift: bool) {
    focus(hw, true);
    update(hw, |line| { line.input(hw, vk, ctrl, shift, LIMIT); });
}

pub(super) unsafe fn character(hw: HWND, chars: Vec<char>) {
    if chars.is_empty() { return }
    focus(hw, true);
    update(hw, |line| {
        for ch in chars.into_iter().filter(|c| !c.is_control()) {
            for unit in ch.encode_utf16(&mut [0; 2]).iter().copied() {
                line.character(unit, LIMIT);
            }
        }
    });
}

pub(super) unsafe fn press(hw: HWND, x: i32, shift: bool, double: bool) {
    focus(hw, true);
    QUERY.with_borrow_mut(|line| line.press(x, shift, double));
    SetCapture(hw);
    SEARCH_DRAG.set(GetCapture() == hw);
    InvalidateRect(hw, null(), 0);
}

pub(super) unsafe fn drag(hw: HWND, x: i32) -> bool {
    if !SEARCH_DRAG.get() { return false }
    QUERY.with_borrow_mut(|line| line.point(x, true));
    InvalidateRect(hw, null(), 0);
    true
}

pub(super) unsafe fn finish_drag(hw: HWND) -> bool {
    let was = SEARCH_DRAG.replace(false);
    if was { QUERY.with_borrow_mut(Line::release); }
    if was && GetCapture() == hw { ReleaseCapture(); }
    was
}

pub(super) unsafe fn context(hw: HWND, at: Option<POINT>) {
    if IN_MENU.swap(true, Ordering::SeqCst) { return }
    let target = TARGET.get();
    focus(hw, true);
    if let Some(pt) = at {
        QUERY.with_borrow_mut(|line| line.context_point(pt.x));
        InvalidateRect(hw, null(), 0);
    }
    update(hw, |line| {
        if let Some(pt) = at {
            line.context(hw, pt, LIMIT);
        } else {
            let pt = line.caret_point().or_else(|| HITS.with_borrow(|hits| hits.iter().find(|(_, hit)| *hit == Hit::Search).map(|(r, _)| POINT { x: r.left, y: r.bottom })));
            if let Some(pt) = pt { line.context(hw, pt, LIMIT); }
        }
    });
    IN_MENU.store(false, Ordering::SeqCst);
    if TARGET.get() != target || HW.get() != hw || !super::keys::is_open() { return }
    let foreground = GetForegroundWindow();
    if foreground == hw && !target.is_null() && IsWindow(target) != 0 {
        crate::force_fg(target);
    } else if foreground != target && !foreground.is_null() {
        close_picker();
    }
    super::input::sync_mouse_state();
}
