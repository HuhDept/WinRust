//! Search editing and selection in the clipboard panel.
use super::*;
use crate::settings::line::Line;

pub(in crate::hist) static IN_MENU: AtomicBool = AtomicBool::new(false);
pub(in crate::hist) static TARGET_HW: AtomicIsize = AtomicIsize::new(0);

pub(in crate::hist) unsafe fn focus(hw: HWND, search: bool) {
    let changed = PANEL.with_borrow_mut(|p| {
        p.as_mut().is_some_and(|st| std::mem::replace(&mut st.search_focus, search) != search)
    });
    if changed { InvalidateRect(hw, null(), 0); }
}

pub(in crate::hist) unsafe fn retype(hw: HWND, change: impl FnOnce(&mut Line)) {
    let Some((mut line, revision)) = PANEL.with_borrow_mut(|p| {
        let st = p.as_mut().filter(|st| st.hwnd == hw)?;
        st.edit_revision = st.edit_revision.wrapping_add(1);
        Some((st.query.clone(), st.edit_revision))
    }) else { return };
    // Clipboard operations may pump messages. A nested edit or panel close wins.
    change(&mut line);
    let changed = PANEL.with_borrow_mut(|p| {
        let st = p.as_mut().filter(|st| st.hwnd == hw && st.edit_revision == revision)?;
        let changed = line.text != st.query.text;
        st.query = line;
        if changed { (st.sel, st.scroll) = (0, 0); }
        Some(changed)
    });
    if changed == Some(true) {
        crate::hist::panel::resize_and_repaint(hw);
    } else if changed == Some(false) {
        InvalidateRect(hw, null(), 0);
    }
}

pub(in crate::hist) unsafe fn press(hw: HWND, x: i32, shift: bool, double: bool) {
    focus(hw, true);
    SetCapture(hw);
    PANEL.with_borrow_mut(|p| {
        if let Some(st) = p.as_mut() {
            st.search_drag = GetCapture() == hw;
            st.search_pressed = true;
            st.query.press(x, shift, double);
        }
    });
    InvalidateRect(hw, null(), 0);
}

pub(in crate::hist) unsafe fn drag(hw: HWND, x: i32) -> bool {
    let dragging = PANEL.with_borrow_mut(|p| {
        let Some(st) = p.as_mut().filter(|st| st.search_drag) else { return false };
        st.query.point(x, true);
        true
    });
    if dragging { InvalidateRect(hw, null(), 0); }
    dragging
}

pub(in crate::hist) unsafe fn finish_drag(hw: HWND) -> bool {
    let was = PANEL.with_borrow_mut(|p| p.as_mut().is_some_and(|st| {
        st.query.release();
        std::mem::take(&mut st.search_drag)
    }));
    if was && GetCapture() == hw { ReleaseCapture(); }
    was
}

pub(in crate::hist) unsafe fn context(hw: HWND, at: Option<POINT>) {
    if IN_MENU.swap(true, Ordering::SeqCst) { return }
    let target = TARGET_HW.load(Ordering::SeqCst) as HWND;
    focus(hw, true);
    if let Some(pt) = at {
        PANEL.with_borrow_mut(|p| {
            if let Some(st) = p.as_mut() {
                st.query.context_point(pt.x);
            }
        });
        InvalidateRect(hw, null(), 0);
    }
    retype(hw, |line| {
        let pt = at.unwrap_or_else(|| {
            let rect = crate::hist::layout::search_rect();
            line.caret_point().unwrap_or(POINT { x: rect.left, y: rect.bottom })
        });
        line.context(hw, pt, MAX_QUERY);
    });
    IN_MENU.store(false, Ordering::SeqCst);
    if PANEL_HW.load(Ordering::SeqCst) as HWND != hw { return }
    let fg = GetForegroundWindow();
    if fg == hw && !target.is_null() && IsWindow(target) != 0 {
        crate::force_fg(target);
    } else if fg != target && !fg.is_null() {
        crate::hist::panel::close_panel();
    }
    crate::hist::panel::clicked();
}
