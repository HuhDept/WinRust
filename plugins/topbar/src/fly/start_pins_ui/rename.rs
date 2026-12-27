//! Inline editing for the title of an open pinned group.

use super::*;
use super::group::pt_in_rect;
use crate::settings::line::Line;
use windows_sys::Win32::UI::Input::Ime::{
    CFS_EXCLUDE, CFS_POINT, CANDIDATEFORM, COMPOSITIONFORM, ImmGetContext, ImmReleaseContext,
    ImmSetCandidateWindow, ImmSetCompositionWindow,
};

const NAME_LIMIT: usize = 40;

thread_local! {
    static REVISION: Cell<u64> = const { Cell::new(0) };
    static MENU_ACTIVE: Cell<bool> = const { Cell::new(false) };
}

fn next_revision() -> u64 {
    let next = REVISION.get().wrapping_add(1);
    REVISION.set(next);
    next
}

pub(in crate::fly) struct GroupRename {
    line: Line,
    capture: HWND,
    group: usize,
    revision: u64,
    composing: bool,
}

impl GroupRename {
    fn new(group: usize, name: String) -> Self {
        let mut line = Line::default();
        line.text = name;
        line.skip_brackets();
        Self { line, capture: null_mut(), group, revision: next_revision(), composing: false }
    }

    fn change<R>(&mut self, f: impl FnOnce(&mut Line) -> R) -> R {
        self.revision = next_revision();
        f(&mut self.line)
    }
}

fn inner(rect: RECT) -> RECT {
    RECT { left: rect.left + sc(10), right: rect.right - sc(10), ..rect }
}

fn title_rect() -> Option<RECT> {
    let og = OPEN_PIN_GROUP.get()?;
    let member_count = match lock_pins().items.get(og.idx)? {
        crate::start_pins::StartItem::Group { apps, .. } => apps.len(),
        _ => return None,
    };
    let (w, h) = size(Kind::Start);
    Some(group_title_rect(group_card_rect(w, h, member_count)))
}

unsafe fn with_title_dc(hw: HWND, f: impl FnOnce(HDC)) {
    let dc = GetDC(hw);
    if dc.is_null() { return }
    // Same family, size, and weight as the title font used by the group painter.
    let font = CreateFontW(-sc(15), 0, 0, 0, 600, 0, 0, 0, 1, 0, 0, 5, 0, wide(ui_face()).as_ptr());
    let old = SelectObject(dc, font);
    f(dc);
    if !font.is_null() {
        SelectObject(dc, old);
        DeleteObject(font);
    }
    ReleaseDC(hw, dc);
}

unsafe fn ensure_editor(hw: HWND) -> bool {
    if GetActiveWindow() == hw && GetFocus().is_null() { SetFocus(hw); }
    let Some(og) = OPEN_PIN_GROUP.get() else { return false };
    if GROUP_RENAME.with_borrow(|slot| slot.as_ref().is_some_and(|r| r.group == og.idx)) {
        return true;
    }
    let Some((group, name, _)) = open_group_snapshot() else { return false };
    GROUP_RENAME.set(Some(GroupRename::new(group.idx, name)));
    true
}

unsafe fn wake_caret(hw: HWND) {
    CARET_ON.set(true);
    if !hw.is_null() {
        SetTimer(hw, CARET_TIMER_ID, 530, None);
        InvalidateRect(hw, null(), 0);
    }
}

fn edit<R>(f: impl FnOnce(&mut Line) -> R) -> Option<R> {
    GROUP_RENAME.with_borrow_mut(|slot| slot.as_mut().map(|r| r.change(f)))
}

/// Clipboard and native menus can pump messages. Apply the result only to the same draft.
fn edit_detached<R>(hw: HWND, f: impl FnOnce(&mut Line) -> R) -> Option<R> {
    let (revision, mut line) = GROUP_RENAME.with_borrow(|slot| {
        let r = slot.as_ref()?;
        Some((r.revision, r.line.clone()))
    })?;
    let result = f(&mut line);
    if FH.get() == hw {
        GROUP_RENAME.with_borrow_mut(|slot| {
            if let Some(r) = slot.as_mut().filter(|r| r.revision == revision) {
                r.change(|active| *active = line);
            }
        });
    }
    Some(result)
}

pub(in crate::fly) unsafe fn start_group_rename(hw: HWND, title_rc: RECT, x: i32) {
    group_rename_press(hw, title_rc, x, GetKeyState(VK_SHIFT as i32) < 0, false);
}

pub(in crate::fly) unsafe fn group_rename_press(hw: HWND, title_rc: RECT, x: i32, shift: bool, double: bool) {
    if !ensure_editor(hw) { return }
    with_title_dc(hw, |dc| {
        let _ = edit(|line| {
            line.place(dc, inner(title_rc), true);
            line.press(x, shift, double);
        });
    });
    SetCapture(hw);
    if GetCapture() == hw {
        GROUP_RENAME.with_borrow_mut(|slot| {
            if let Some(r) = slot.as_mut() { r.capture = hw; }
        });
    }
    wake_caret(hw);
}

pub(in crate::fly) unsafe fn end_group_rename_drag() {
    let capture = GROUP_RENAME.with_borrow_mut(|slot| {
        let Some(r) = slot.as_mut() else { return null_mut() };
        r.line.release();
        std::mem::replace(&mut r.capture, null_mut())
    });
    if !capture.is_null() && GetCapture() == capture { ReleaseCapture(); }
}

pub(in crate::fly) unsafe fn handle_group_rename_move(hw: HWND, wp: WPARAM, x: i32) {
    if !GROUP_RENAME.with_borrow(|slot| slot.as_ref().is_some_and(|r| !r.capture.is_null() && r.capture == hw)) {
        return;
    }
    if wp & 1 == 0 { // MK_LBUTTON
        end_group_rename_drag();
    } else {
        let _ = edit(|line| line.point(x, true));
        InvalidateRect(hw, null(), 0);
    }
}

unsafe fn finish(hw: HWND) -> Option<GroupRename> {
    end_group_rename_drag();
    if !hw.is_null() { KillTimer(hw, CARET_TIMER_ID); }
    CARET_ON.set(true);
    GROUP_RENAME.take()
}

pub(super) unsafe fn cancel_group_rename(hw: HWND) {
    let _ = finish(hw);
}

pub(in crate::fly) unsafe fn commit_group_rename(hw: HWND) {
    let Some(draft) = finish(hw) else { return };
    let Some(og) = OPEN_PIN_GROUP.get().filter(|og| og.idx == draft.group) else { return };
    let mut layout = lock_pins();
    if layout.rename_group(og.idx, &draft.line.text) {
        save_pins(&layout);
    }
}

pub(in crate::fly) fn group_rename_menu_active() -> bool { MENU_ACTIVE.get() }

pub(in crate::fly) unsafe fn group_rename_context(hw: HWND, click: Option<(RECT, POINT)>) -> bool {
    if MENU_ACTIVE.get() { return false }
    let pt = if let Some((rect, pt)) = click {
        if !ensure_editor(hw) { return false }
        with_title_dc(hw, |dc| {
            let _ = edit(|line| {
                line.place(dc, inner(rect), true);
                line.context_point(pt.x);
            });
        });
        pt
    } else {
        if !GROUP_RENAME.with_borrow(Option::is_some) { return false }
        let Some(rect) = title_rect() else { return false };
        GROUP_RENAME.with_borrow(|slot| slot.as_ref().and_then(|r| r.line.caret_point()))
            .unwrap_or(POINT { x: rect.left + sc(10), y: rect.bottom })
    };
    end_group_rename_drag();
    InvalidateRect(hw, null(), 0);
    let foreground = GetForegroundWindow();
    MENU_ACTIVE.set(true);
    let _ = edit_detached(hw, |line| line.context(hw, pt, NAME_LIMIT));
    MENU_ACTIVE.set(false);
    let active = GetForegroundWindow();
    if active != foreground && active != hw {
        crate::fly::wnd::on_external_foreground();
    }
    if FH.get() == hw && GROUP_RENAME.with_borrow(Option::is_some) { wake_caret(hw); }
    true
}

pub(in crate::fly) unsafe fn group_rename_cursor(hw: HWND) -> bool {
    let picking = GROUP_RENAME.with_borrow(|slot| slot.as_ref().is_some_and(|r| r.capture == hw));
    if !picking {
        let Some(rect) = title_rect() else { return false };
        let mut pt = POINT::default();
        if GetCursorPos(&mut pt) == 0 || ScreenToClient(hw, &mut pt) == 0 || !pt_in_rect(rect, pt.x, pt.y) {
            return false;
        }
    }
    SetCursor(LoadCursorW(null_mut(), IDC_IBEAM));
    true
}

pub(in crate::fly) unsafe fn handle_group_rename_key(hw: HWND, wp: usize) -> bool {
    let vk = wp as u16;
    let shift = GetKeyState(VK_SHIFT as i32) < 0;
    let ctrl = GetKeyState(VK_CONTROL as i32) < 0 && GetKeyState(VK_MENU as i32) >= 0;
    if vk == VK_APPS || vk == VK_F10 && shift {
        return group_rename_context(hw, None);
    }
    let input = |line: &mut Line| line.input(hw, vk, ctrl, shift, NAME_LIMIT);
    let handled = if Line::uses_clipboard(vk, ctrl, shift) { edit_detached(hw, input) } else { edit(input) };
    if handled == Some(true) && FH.get() == hw { wake_caret(hw); }
    handled == Some(true)
}

fn type_character(line: &mut Line, c: u32) {
    let Some(c) = char::from_u32(c).filter(|c| !c.is_control()) else { return };
    for &unit in c.encode_utf16(&mut [0; 2]).iter() {
        line.character(unit, NAME_LIMIT);
    }
}

pub(in crate::fly) unsafe fn handle_group_rename_char(hw: HWND, c: u32) {
    if c == 13 {
        if !group_rename_composing() { commit_group_rename(hw); }
    } else {
        // Navigation and clipboard keys have already been handled at WM_KEYDOWN.
        let _ = edit(|line| type_character(line, c));
        wake_caret(hw);
    }
}

fn group_rename_composing() -> bool {
    GROUP_RENAME.with_borrow(|slot| slot.as_ref().is_some_and(|r| r.composing))
}

pub(in crate::fly) unsafe fn group_rename_ime(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    match msg {
        WM_SETFOCUS => { CreateCaret(hwnd, null_mut(), 1, sc(18)); }
        WM_CANCELMODE => end_group_rename_drag(),
        WM_IME_STARTCOMPOSITION | WM_IME_ENDCOMPOSITION | WM_KILLFOCUS => {
            GROUP_RENAME.with_borrow_mut(|slot| {
                if let Some(r) = slot.as_mut() { r.composing = msg == WM_IME_STARTCOMPOSITION; }
            });
            if msg == WM_KILLFOCUS { DestroyCaret(); }
        }
        WM_KEYDOWN | WM_SYSKEYDOWN | WM_CONTEXTMENU if group_rename_composing() => {
            return Some(DefWindowProcW(hwnd, msg, wp, lp));
        }
        _ => {}
    }
    None
}

unsafe fn position_ime(hwnd: HWND, point: POINT, bounds: RECT) {
    if hwnd.is_null() || GetFocus() != hwnd { return }
    let pt = POINT { x: point.x, y: (bounds.top + bounds.bottom) / 2 - sc(9) };
    SetCaretPos(pt.x, pt.y);
    let ctx = ImmGetContext(hwnd);
    if ctx.is_null() { return }
    ImmSetCompositionWindow(ctx, &COMPOSITIONFORM { dwStyle: CFS_POINT, ptCurrentPos: pt, rcArea: bounds });
    ImmSetCandidateWindow(ctx, &CANDIDATEFORM { dwIndex: 0, dwStyle: CFS_EXCLUDE, ptCurrentPos: pt, rcArea: bounds });
    ImmReleaseContext(hwnd, ctx);
}

pub(in crate::fly) unsafe fn paint_group_rename(dc: HDC, rect: RECT) {
    let bounds = inner(rect);
    let caret = GROUP_RENAME.with_borrow_mut(|slot| {
        let r = slot.as_mut()?;
        let show_caret = CARET_ON.get() || r.line.has_selection();
        r.line.draw_centered(dc, bounds, show_caret);
        r.line.caret_point()
    });
    if let Some(pt) = caret { position_ime(FH.get(), pt, bounds); }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_group_name_uses_the_same_undo_and_edit_keys_as_other_fields() {
        let mut r = GroupRename::new(0, "Работа".to_string());
        unsafe { r.line.input(null_mut(), VK_A, true, false, NAME_LIMIT); }
        type_character(&mut r.line, '[' as u32);
        assert_eq!(r.line.text, "Работа");
        type_character(&mut r.line, '🦀' as u32);
        assert_eq!(r.line.text, "🦀");
        unsafe { r.line.input(null_mut(), VK_Z, true, false, NAME_LIMIT); }
        assert_eq!(r.line.text, "Работа");
        unsafe { r.line.input(null_mut(), VK_Y, true, false, NAME_LIMIT); }
        assert_eq!(r.line.text, "🦀");
    }

    #[test]
    fn a_group_name_retains_its_character_limit() {
        let mut r = GroupRename::new(0, "я".repeat(NAME_LIMIT - 1));
        unsafe { r.line.input(null_mut(), VK_END, false, false, NAME_LIMIT); }
        type_character(&mut r.line, '🦀' as u32);
        type_character(&mut r.line, 'x' as u32);
        assert!(r.line.text.ends_with('🦀'));
        assert_eq!(r.line.text.chars().count(), NAME_LIMIT);
    }
}
