//! The modeless Find dialog: it stays open while searching, Enter is the next match and
//! Shift+Enter the previous one, Esc closes it and gives the focus back to the editor.
//! The search itself is `moves::search`, which always reads the active tab, so switching
//! or closing tabs with the dialog open needs no state of its own here.
use super::{moves, state::*};
use crate::{gui::*, theme};
use std::cell::Cell;
use std::ptr::null_mut;
use windows_sys::Win32::{
    UI::{
        Controls::{EM_SETLIMITTEXT, EM_SETSEL},
        Shell::{DefSubclassProc, SetWindowSubclass},
    },
};
use winrust_common::tr;

thread_local! {
    static FIND_WND: Cell<isize> = const { Cell::new(0) };
    static FIND_EDIT: Cell<isize> = const { Cell::new(0) };
}

// Next is IDOK, as in every other dialog here: Enter in the box reaches the default
// button as WM_COMMAND IDOK, and this popup has no DefDlgProc to name another default.
const NEXT: usize = IDOK as usize;
const PREVIOUS: usize = 102;

/// What a key in the find box does beyond typing; Enter and Esc belong to the dialog manager.
#[derive(PartialEq, Debug)]
enum Key {
    Again, // Ctrl+F: select the needle, ready to type over it
    Search(bool), // F3 / Shift+F3, the same as in the editor
}

fn key(vk: u16, ctrl: bool, shift: bool) -> Option<Key> {
    match vk {
        0x46 if ctrl => Some(Key::Again), // F
        x if x == VK_F3 => Some(Key::Search(shift)),
        _ => None,
    }
}

fn held(vk: VIRTUAL_KEY) -> bool {
    unsafe { GetKeyState(vk as i32) < 0 }
}

unsafe extern "system" fn edit_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _: usize, _: usize) -> LRESULT {
    if msg == WM_KEYDOWN
        && let Some(k) = key(wp as u16, held(VK_CONTROL), held(VK_SHIFT))
    {
        match k {
            Key::Again => {
                // also from the buttons, which share this subclass: focus the box itself
                let edit = FIND_EDIT.get() as HWND;
                unsafe { SetFocus(edit) };
                send(edit, EM_SETSEL, 0, -1);
            }
            Key::Search(back) => search(back),
        }
        return 0;
    }
    unsafe { DefSubclassProc(h, msg, wp, lp) }
}

/// Syncs the needle and searches; the focus stays in the find box, so Enter can repeat.
/// The match stays visible in the editor, which is created with ES_NOHIDESEL.
fn search(back: bool) {
    let edit = FIND_EDIT.get() as HWND;
    let needle = text(edit);
    if needle.is_empty() {
        return;
    }
    FIND.with_borrow_mut(|f| f.0 = needle);
    // the dialog owns the not-found box, so it is disabled while that box is up and
    // Enter cannot stack a second one; the focus guard covers a close in between
    moves::search(back, FIND_WND.get() as HWND);
    if FIND_EDIT.get() as HWND == edit && unsafe { IsWindow(edit) } != 0 {
        unsafe { SetFocus(edit) };
    }
}

fn close() {
    let h = FIND_WND.get() as HWND;
    if !h.is_null() {
        unsafe { DestroyWindow(h) }; // WM_DESTROY clears the state below
    }
    if DOCS.with_borrow(|d| !d.is_empty()) {
        unsafe { SetFocus(edit()) };
    }
}

unsafe extern "system" fn proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        // Enter in the box presses the default button; Shift+Enter is the previous match.
        WM_COMMAND if (wp & 0xffff) == NEXT => search(held(VK_SHIFT)),
        WM_COMMAND if (wp & 0xffff) == PREVIOUS => search(true),
        WM_COMMAND if (wp & 0xffff) == IDCANCEL as usize => close(),
        WM_CLOSE => close(),
        WM_DESTROY => {
            FIND_WND.set(0);
            FIND_EDIT.set(0);
            modeless_gone(h);
        }
        _ => return unsafe { DefWindowProcW(h, msg, wp, lp) },
    }
    0
}

/// Ctrl+F: opens the dialog, or brings the open one forward with the needle selected.
/// A selected word in the editor becomes the needle, as the old modal prompt did.
pub(super) fn open() {
    let needle = moves::selected_words(edit()).unwrap_or_else(|| FIND.with_borrow(|f| f.0.clone()));
    let open_wnd = FIND_WND.get() as HWND;
    if !open_wnd.is_null() && unsafe { IsWindow(open_wnd) } != 0 {
        set_text(FIND_EDIT.get() as HWND, &needle);
        unsafe {
            SetForegroundWindow(open_wnd);
            SetFocus(FIND_EDIT.get() as HWND);
        }
        send(FIND_EDIT.get() as HWND, EM_SETSEL, 0, -1);
        return;
    }
    // wide enough for the longest button labels ("Rechercher le précédent") unclipped
    let h = window("wintools-find", tr!("wintools.find"), 560, 140, proc, WS_POPUP | WS_CAPTION | WS_SYSMENU, WS_EX_DLGMODALFRAME);
    // owned by the editor window: it stays above it and is destroyed with it
    unsafe { SetWindowLongPtrW(h, GWLP_HWNDPARENT, main_h() as isize) };
    let edit = ctl(h, "EDIT", "", WS_TABSTOP | ES_AUTOHSCROLL as u32, WS_EX_CLIENTEDGE, 100);
    if edit.is_null() {
        unsafe { DestroyWindow(h) };
        return;
    }
    send(edit, EM_SETLIMITTEXT, 0, 0);
    unsafe { SetWindowSubclass(edit, Some(edit_proc), 1, 0) };
    set_text(edit, &needle);
    // the menu labels carry their shortcut after a tab; the buttons want the words alone
    let next = ctl(h, "BUTTON", tr!("wintools.find_next_f3").split('\t').next().unwrap_or_default(), WS_TABSTOP | BS_DEFPUSHBUTTON as u32, 0, NEXT);
    let previous = ctl(h, "BUTTON", tr!("wintools.find_previous_shift_f3").split('\t').next().unwrap_or_default(), WS_TABSTOP, 0, PREVIOUS);
    let shut = ctl(h, "BUTTON", tr!("wintools.close"), WS_TABSTOP, 0, IDCANCEL as usize);
    // Ctrl+F and F3 work from the buttons too, not only from the box
    for b in [previous, next, shut] {
        unsafe { SetWindowSubclass(b, Some(edit_proc), 1, 0) };
    }
    let (cx, cy) = client(h);
    place(edit, px(12), px(16), cx - px(24), px(24));
    place(previous, cx - px(412), cy - px(40), px(150), px(28));
    place(next, cx - px(256), cy - px(40), px(150), px(28));
    place(shut, cx - px(100), cy - px(40), px(90), px(28));
    theme::attach(h);
    FIND_WND.set(h as isize);
    FIND_EDIT.set(edit as isize);
    modeless(h);
    unsafe {
        let mut r: RECT = std::mem::zeroed();
        GetWindowRect(main_h(), &mut r);
        SetWindowPos(h, null_mut(), r.left + px(80), r.top + px(80), 0, 0, SWP_NOSIZE | SWP_NOZORDER);
        crate::anim::open(h);
        ShowWindow(h, SW_SHOW);
        SetFocus(edit);
    }
    send(edit, EM_SETSEL, 0, -1);
}

#[cfg(test)]
mod tests {
    use super::{Key, key};
    use crate::gui::VK_F3;

    #[test]
    fn find_box_keys() {
        assert_eq!(key(b'F' as u16, true, false), Some(Key::Again));
        assert_eq!(key(b'F' as u16, false, false), None); // typing the letter
        assert_eq!(key(VK_F3, false, false), Some(Key::Search(false)));
        assert_eq!(key(VK_F3, false, true), Some(Key::Search(true)));
        assert_eq!(key(b'A' as u16, true, false), None); // Ctrl+A stays the box's own select-all
    }
}
