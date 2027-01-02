//! rust-explorer: the subclassed edit boxes.
//! (split out of main.rs; shares its items through `super::*`).

use super::*;
use std::cell::Cell;
use winrust_common::edits::{CTRL_BACKSPACE, delete_word};

thread_local! {
    /// True while the address/search edit control lost focus to another thread/process (e.g. Win+V, Ditto, IME)
    /// rather than an internal explorer control, so external paste tools can return focus and paste into it.
    static KEEP_EDIT_OPEN: Cell<bool> = const { Cell::new(false) };
}

/// True when focus is moving outside this Explorer top-level window (null, another process via
/// `AttachThreadInput` such as Ditto, or another top-level window).
pub(crate) unsafe fn is_external_focus_target(control: HWND, next_focus: HWND) -> bool {
    if next_focus.is_null() { return true; }
    let own_root = unsafe { GetAncestor(control, GA_ROOT) };
    let next_root = unsafe { GetAncestor(next_focus, GA_ROOT) };
    own_root.is_null() || next_root != own_root
}

pub(crate) fn keep_edit_open() -> bool { KEEP_EDIT_OPEN.get() }

/// Restores focus on `WM_SETFOCUS` to the preserved address/search edit box, or to the file list otherwise.
pub(crate) unsafe fn restore_focus() {
    if let Some(se) = ui::status_take_keep_focus() {
        unsafe { SetFocus(se); }
        return;
    }
    let (list, edit) = ST.with_borrow(|st| (st.list, st.edit));
    let target = if KEEP_EDIT_OPEN.replace(false) && !edit.is_null() && unsafe { IsWindowVisible(edit) } != 0 { edit } else { list };
    if !target.is_null() { unsafe { SetFocus(target); } }
}

/// Closes an externally preserved edit box when navigating or clicking another chrome/sidebar control.
pub(crate) fn close_if_inactive() {
    if !KEEP_EDIT_OPEN.replace(false) { return; }
    let (edit, bar) = ST.with(|c| c.try_borrow().map_or((ptr::null_mut(), ptr::null_mut()), |st| (st.edit, st.tab)));
    if !edit.is_null() && unsafe { GetFocus() } != edit {
        ui::set_asking(false);
        unsafe {
            SendMessageW(edit, 0x1501, 0, w("").as_ptr() as isize);
            ShowWindow(edit, SW_HIDE);
            if !bar.is_null() { InvalidateRect(bar, ptr::null(), 0); }
        }
    }
}

/// F4 / Ctrl+L / Alt+D: the address box, its text selected.
pub(super) fn address_focus() {
    KEEP_EDIT_OPEN.set(false);
    let (edit, bar) = ST.with_borrow(|st| (st.edit, st.tab));
    if ui::asking() || ui::searching() {
        ui::set_asking(false);
        unsafe {
            SendMessageW(edit, 0x1501, 0, w("").as_ptr() as isize); // clear the search cue even if focus stays
            SetWindowTextW(edit, w(&address_text(&cur_dir())).as_ptr());
            InvalidateRect(bar, ptr::null(), 0);
        }
        ui::place_edit(bar);
    }
    unsafe {
        ShowWindow(edit, SW_SHOW);
        SetFocus(edit);
    }
    put(edit, EM_SETSEL, 0, -1);
}

/// A path being edited needs the whole address field even when results are visible.
pub(crate) fn show_search_scope() -> bool {
    if ui::asking() { return true; }
    if ui::search_bar_bottom() { return false; }
    if !ui::searching() || ui::recent() || keep_edit_open() { return false; }
    let focus = unsafe { GetFocus() };
    focus.is_null() || !ST.with(|s| s.try_borrow().is_ok_and(|st| st.edit == focus))
}

/// Updates the address box's search cue text and width for the active search scope.
pub(super) fn update_search_hint() {
    let (edit, tab) = ST.with_borrow(|st| (st.edit, st.tab));
    let hint = w(&search_hint(ui::search_scope(), &cur_dir()));
    unsafe { SendMessageW(edit, 0x1501, 1, hint.as_ptr() as isize) }; // EM_SETCUEBANNER, shown while focused too
    ui::place_edit(tab);
    unsafe { InvalidateRect(tab, ptr::null(), 0) };
}

/// Reopen the current query for editing. Recent is a virtual page, not a query.
fn search_edit_text(query: Option<&str>) -> &str {
    query.filter(|q| *q != ui::RECENT).unwrap_or_default()
}

pub(super) fn search_focus() {
    if ui::search_bar_bottom() && !ui::status_edit().is_null() {
        unsafe { ui::status_focus_search(); }
        return;
    }
    KEEP_EDIT_OPEN.set(false);
    let edit = ST.with_borrow(|st| st.edit);
    if !ui::asking() {
        let query = ui::search_query();
        ui::set_asking(true);
        unsafe { SetWindowTextW(edit, w(search_edit_text(query.as_deref())).as_ptr()); }
    }
    unsafe {
        ShowWindow(edit, SW_SHOW);
        SetFocus(edit);
    }
    ui::set_asking(true); // SetFocus ran the focus handlers; the box is still taking a search
    update_search_hint();
    put(edit, EM_SETSEL, 0, -1);
}

#[test]
fn search_reentry_preserves_results_but_never_exposes_recent_marker() {
    assert_eq!(search_edit_text(Some("report 2026")), "report 2026");
    assert_eq!(search_edit_text(Some(ui::RECENT)), "");
    assert_eq!(search_edit_text(None), "");
}

#[test]
fn shared_edit_switches_between_query_and_address() {
    unsafe {
        let inst = GetModuleHandleW(ptr::null());
        let bar = CreateWindowExW(0, w("STATIC").as_ptr(), ptr::null(), WS_POPUP,
            0, 0, 900, 150, ptr::null_mut(), ptr::null_mut(), inst, ptr::null());
        let edit = CreateWindowExW(0, w("EDIT").as_ptr(), ptr::null(), WS_CHILD,
            0, 0, 100, 24, bar, ptr::null_mut(), inst, ptr::null());
        assert!(!bar.is_null() && !edit.is_null());
        let read = || {
            let mut buf = [0u16; 128];
            let n = GetWindowTextW(edit, buf.as_mut_ptr(), buf.len() as i32);
            String::from_utf16_lossy(&buf[..n as usize])
        };
        let dir = r"C:\Example";
        ST.with_borrow_mut(|st| { st.edit = edit; st.tab = bar; st.dir = dir.into(); });
        ui::set_search(Some("report".into()));
        search_focus();
        assert_eq!(read(), "report");
        SetWindowTextW(edit, w("draft").as_ptr());
        search_focus();
        assert_eq!(read(), "draft");
        address_focus();
        assert!(!ui::asking());
        assert_eq!(read(), dir);
        search_focus();
        assert_eq!(read(), "report");
        DestroyWindow(bar);
    }
}

/// Trace of the icon drags (%TEMP%\rx-drag.log), to find out where one stops working. Cheap: a few lines per drag.
pub(super) fn drag_log(s: &str) {
    use std::io::Write;
    let p = std::env::temp_dir().join("rx-drag.log");
    if let Ok(mut f) = fs::OpenOptions::new().create(true).append(true).open(p) { let _ = writeln!(f, "{s}"); }
}

/// Rename box subclass: Ctrl+Backspace, icon-view auto-expand/scroll, plus layered-desktop refresh while typing.
pub(super) unsafe extern "system" fn label_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        if m == WM_WINDOWPOSCHANGING {
            ui::clamp_rename_pos(lp);
        }
        if m == WM_MOUSEWHEEL && !desk() {
            let delta = ((wp >> 16) & 0xFFFF) as i16;
            if ui::scroll_thumb_rename(h, delta) { return 0; }
        }
        if m == WM_CHAR && wp == CTRL_BACKSPACE {
            delete_word(h);
            if desk() { desk_alpha::request_render(ST.with_borrow(|st| st.list)); }
            else { ui::sync_thumb_rename_rect(h); }
            return 0;
        }
        if m == WM_LABEL_FULL {
            // the thumbnail view shows a shortened label: replace what the list put in the box with the whole name
            let (name, sel) = wm::LABEL_FULL.take(wp);
            SetWindowTextW(h, name.as_ptr());
            if !desk() { ui::sync_thumb_rename_rect(h); }
            SendMessageW(h, EM_SETSEL, 0, sel as isize);
            SendMessageW(h, 0x00B7 /* EM_SCROLLCARET */, 0, 0);
            return 1;
        }
        if m == WM_DESTROY && !desk() {
            ui::clear_thumb_rename();
        }
        let r = CallWindowProcW(std::mem::transmute::<isize, WNDPROC>(LABEL_OLD.load(std::sync::atomic::Ordering::Relaxed)), h, m, wp, lp);
        if !desk() && matches!(m, WM_CHAR | WM_PASTE | WM_CUT | WM_CLEAR | WM_UNDO | WM_KEYUP) {
            ui::sync_thumb_rename_rect(h);
        }
        if desk() && (matches!(m, WM_CHAR | WM_KEYDOWN | WM_KEYUP | WM_PASTE | WM_CUT | WM_LBUTTONDOWN | WM_LBUTTONUP | WM_LBUTTONDBLCLK | WM_MOUSEMOVE) || m == 0x00B1 /* EM_SETSEL */) {
            HideCaret(h);
            desk_alpha::reset_blink();
            desk_alpha::request_render(ST.with_borrow(|st| st.list));
        }
        r
    }
}

/// Address bar subclass: Enter / Esc go to the main window, everything else is the normal edit control.
pub(super) unsafe extern "system" fn edit_proc(h: HWND, m: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    unsafe {
        if m == WM_SETFOCUS { KEEP_EDIT_OPEN.set(false); }
        if m == WM_KILLFOCUS { KEEP_EDIT_OPEN.set(is_external_focus_target(h, wp as HWND)); }
        if matches!(wp, 13 | 27) && matches!(m, WM_KEYDOWN | WM_CHAR) {
            if m == WM_KEYDOWN { PostMessageW(GetAncestor(h, GA_ROOT), WM_GO, wp, 0); }
            return 0; // WM_CHAR swallowed so there is no beep
        }
        if m == WM_CHAR && wp == CTRL_BACKSPACE { delete_word(h); return 0; }
        CallWindowProcW(std::mem::transmute::<isize, WNDPROC>(EDIT_OLD.load(std::sync::atomic::Ordering::Relaxed)), h, m, wp, lp)
    }
}

#[cfg(test)]
mod external_focus_tests {
    use super::*;

    #[test]
    fn external_killfocus_preserves_edit_box_and_internal_killfocus_closes_it() {
        unsafe {
            let inst = GetModuleHandleW(ptr::null());
            let bar = CreateWindowExW(0, w("STATIC").as_ptr(), ptr::null(), WS_POPUP, 0, 0, 600, 100, ptr::null_mut(), ptr::null_mut(), inst, ptr::null());
            let edit = CreateWindowExW(0, w("EDIT").as_ptr(), ptr::null(), WS_CHILD | WS_VISIBLE, 0, 0, 400, 24, bar, ptr::null_mut(), inst, ptr::null());
            let other = CreateWindowExW(0, w("STATIC").as_ptr(), ptr::null(), WS_CHILD, 0, 30, 100, 24, bar, ptr::null_mut(), inst, ptr::null());
            let foreign = CreateWindowExW(0, w("STATIC").as_ptr(), ptr::null(), WS_POPUP, 0, 0, 200, 100, ptr::null_mut(), ptr::null_mut(), inst, ptr::null());
            let foreign_child = CreateWindowExW(0, w("LISTBOX").as_ptr(), ptr::null(), WS_CHILD, 0, 0, 180, 80, foreign, ptr::null_mut(), inst, ptr::null());
            EDIT_OLD.store(SetWindowLongPtrW(edit, GWLP_WNDPROC, edit_proc as *const () as isize), std::sync::atomic::Ordering::Relaxed);
            ST.with_borrow_mut(|st| { st.edit = edit; st.tab = bar; });

            SendMessageW(edit, WM_KILLFOCUS, 0, 0);
            assert!(keep_edit_open(), "external process (Win+V/Ditto) with null wParam must preserve edit box");
            SendMessageW(edit, WM_KILLFOCUS, other as usize, 0);
            assert!(!keep_edit_open(), "internal focus change must close edit box");
            SendMessageW(edit, WM_KILLFOCUS, foreign as usize, 0);
            assert!(keep_edit_open(), "external top-level window via AttachThreadInput must preserve edit box");
            SendMessageW(edit, WM_KILLFOCUS, other as usize, 0);
            assert!(!keep_edit_open());
            SendMessageW(edit, WM_KILLFOCUS, foreign_child as usize, 0);
            assert!(keep_edit_open(), "external child control via AttachThreadInput (e.g. Ditto list) must preserve edit box");
            close_if_inactive();
            assert!(!keep_edit_open());
            assert_eq!(IsWindowVisible(edit), 0);

            DestroyWindow(foreign);
            DestroyWindow(bar);
        }
    }
}
