//! What a plain text field of Windows (`EDIT`) does not do by itself.
pub mod words;

use std::cell::Cell;
use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, WPARAM},
    UI::{
        Input::KeyboardAndMouse::{GetDoubleClickTime, GetKeyState, VK_CONTROL, VK_DELETE, VK_MENU},
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::*,
    },
};

/// What Ctrl+Backspace arrives as, in a WM_CHAR. Without an answer of ours the field types it, as a small box.
pub const CTRL_BACKSPACE: usize = 0x7F;

const EM_GETSEL: u32 = 0x00B0;
const EM_SETSEL: u32 = 0x00B1;
const EM_SCROLLCARET: u32 = 0x00B7;
const EM_REPLACESEL: u32 = 0x00C2;
const EM_CANUNDO: u32 = 0x00C6;
const EM_UNDO: u32 = 0x00C7;
const EM_EMPTYUNDOBUFFER: u32 = 0x00CD;
const EM_GETPASSWORDCHAR: u32 = 0x00D2;
const GCS_RESULTSTR: LPARAM = 0x800;
const REDO: windows_sys::core::PCWSTR = windows_sys::w!("WinRust.Edit.Redo");
const COMPOSING: windows_sys::core::PCWSTR = windows_sys::w!("WinRust.Edit.Composing");
const SUBCLASS: usize = 1;

#[derive(Clone, Copy)]
struct DoubleClick {
    window: HWND,
    point: (i32, i32),
    when: u32,
}

thread_local!(static DOUBLE: Cell<Option<DoubleClick>> = const { Cell::new(None) });

fn point(lp: LPARAM) -> (i32, i32) {
    (lp as i16 as i32, (lp >> 16) as i16 as i32)
}

fn same_click_area(a: (i32, i32), b: (i32, i32)) -> bool {
    unsafe {
        a.0.abs_diff(b.0) * 2 <= GetSystemMetrics(SM_CXDOUBLECLK).max(0) as u32 &&
        a.1.abs_diff(b.1) * 2 <= GetSystemMetrics(SM_CYDOUBLECLK).max(0) as u32
    }
}

fn flag(h: HWND, name: windows_sys::core::PCWSTR) -> bool {
    unsafe { !GetPropW(h, name).is_null() }
}

/// Whether the field is composing IME text. Subclasses should forward input to the editor while it is active.
pub fn is_composing(h: HWND) -> bool { flag(h, COMPOSING) }

fn set_flag(h: HWND, name: windows_sys::core::PCWSTR, value: bool) {
    unsafe {
        if value {
            SetPropW(h, name, std::ptr::dangling_mut());
        } else {
            RemovePropW(h, name);
        }
    }
}

unsafe fn selection(h: HWND) -> (usize, usize) {
    let (mut a, mut b) = (0u32, 0u32);
    unsafe { SendMessageW(h, EM_GETSEL, (&mut a as *mut u32) as WPARAM, (&mut b as *mut u32) as LPARAM) };
    (a as usize, b as usize)
}

fn byte_at_utf16(text: &str, index: usize) -> usize {
    let mut position = 0;
    for (byte, ch) in text.char_indices() {
        position += ch.len_utf16();
        if index < position { return byte; }
    }
    text.len()
}

/// Maps a hit in a painted label to the selection units of its native edit control.
pub fn word_range_utf16(text: &[u16], index: usize) -> Option<(usize, usize)> {
    let value = String::from_utf16_lossy(text);
    let (a, b) = words::at(&value, byte_at_utf16(&value, index))?;
    Some((value[..a].encode_utf16().count(), value[..b].encode_utf16().count()))
}

fn word_edge(text: &[u16], caret: usize, forward: bool, password: bool) -> usize {
    if password {
        // Avoid decoding the password into another buffer. Move through code units of the
        // current word and adjacent spaces, preserving the existing password-edit behavior.
        let blank = |u| char::from_u32(u as u32).is_some_and(char::is_whitespace);
        if forward {
            let rest = &text[caret..];
            let word = rest.iter().take_while(|&&u| !blank(u)).count();
            return caret + word + rest[word..].iter().take_while(|&&u| blank(u)).count();
        }
        let before = &text[..caret];
        let spaces = before.iter().rev().take_while(|&&u| blank(u)).count();
        return caret - spaces - before[..caret - spaces].iter().rev().take_while(|&&u| !blank(u)).count();
    }
    let value = String::from_utf16_lossy(text);
    let byte = byte_at_utf16(&value, caret);
    let offset = if forward { words::next(&value, byte) } else { words::previous(&value, byte) };
    value[..offset].encode_utf16().count()
}

unsafe fn masked(h: HWND, style: i32) -> bool {
    style & ES_PASSWORD != 0 || unsafe { SendMessageW(h, EM_GETPASSWORDCHAR, 0, 0) != 0 }
}

unsafe fn erase_word(h: HWND, forward: bool, password: bool) {
    unsafe {
        let (mut a, mut b) = selection(h);
        if a == b {
            let mut buf = vec![0u16; GetWindowTextLengthW(h).max(0) as usize + 1];
            let len = GetWindowTextW(h, buf.as_mut_ptr(), buf.len() as i32).max(0) as usize;
            let caret = a.min(len);
            let edge = word_edge(&buf[..len], caret, forward, password);
            if password {
                for unit in &mut buf { std::ptr::write_volatile(unit, 0); }
            }
            (a, b) = (caret.min(edge), caret.max(edge));
            if a == b { return; }
            SendMessageW(h, EM_SETSEL, a, b as LPARAM);
        }
        SendMessageW(h, EM_REPLACESEL, usize::from(!password), [0u16].as_ptr() as LPARAM);
    }
}

/// Ctrl+Backspace in the field `h`: deletes the selection, or back to the start of the previous word.
///
/// # Safety
/// `h` must be an EDIT control of this thread.
pub unsafe fn delete_word(h: HWND) {
    unsafe {
        let style = GetWindowLongW(h, GWL_STYLE);
        if style & ES_READONLY == 0 { erase_word(h, false, masked(h, style)); }
    }
}

/// Adds the missing editing shortcuts to a standard, single-line EDIT control.
///
/// # Safety
/// `h` must be a live EDIT control on the current thread. If its procedure already calls
/// [handle], it does not need another subclass.
pub unsafe fn attach(h: HWND) {
    unsafe { SetWindowSubclass(h, Some(subclass), SUBCLASS, 0); }
}

unsafe extern "system" fn subclass(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM, _: usize, _: usize) -> LRESULT {
    unsafe {
        if msg == WM_NCDESTROY { RemoveWindowSubclass(h, Some(subclass), SUBCLASS); }
        handle(h, msg, wp, lp).unwrap_or_else(|| DefSubclassProc(h, msg, wp, lp))
    }
}

/// Handles additional editing behavior in an EDIT control that is already subclassed.
/// Forward unhandled messages to the field's existing procedure.
///
/// # Safety
/// `h` must be a live EDIT control on the current thread, and the arguments must be the current message.
pub unsafe fn handle(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> Option<LRESULT> {
    unsafe {
        if matches!(msg, WM_CANCELMODE | WM_KEYDOWN | WM_KILLFOCUS | WM_NCDESTROY | WM_RBUTTONDOWN)
            && DOUBLE.get().is_some_and(|click| click.window == h) {
            DOUBLE.set(None);
        }
        match msg {
            WM_NCDESTROY => { set_flag(h, REDO, false); set_flag(h, COMPOSING, false); return None; }
            WM_KILLFOCUS | WM_IME_ENDCOMPOSITION => { set_flag(h, COMPOSING, false); return None; }
            WM_IME_STARTCOMPOSITION => { set_flag(h, COMPOSING, true); return None; }
            WM_IME_COMPOSITION if lp & GCS_RESULTSTR != 0 => { set_flag(h, REDO, false); return None; }
            WM_SETTEXT | EM_REPLACESEL | EM_EMPTYUNDOBUFFER | WM_PASTE | WM_CUT | WM_CLEAR => {
                set_flag(h, REDO, false);
                return None;
            }
            WM_CHAR | WM_KEYDOWN | WM_LBUTTONDOWN | WM_LBUTTONDBLCLK | WM_LBUTTONUP | WM_MOUSEMOVE | WM_UNDO | EM_UNDO => {}
            _ => return None,
        }
        let style = GetWindowLongW(h, GWL_STYLE);
        if is_composing(h) { return None; }
        let writable = style & ES_READONLY == 0;
        if msg == WM_CHAR && wp == CTRL_BACKSPACE && writable {
            delete_word(h);
            return Some(0);
        }
        if style & ES_MULTILINE != 0 { return None; }
        match msg {
            WM_LBUTTONDBLCLK if wp & (4 | 8) == 0 => {
                DOUBLE.set(Some(DoubleClick { window: h, point: point(lp), when: GetMessageTime() as u32 }));
                // EDIT selects the word and handles a drag directly.
            }
            WM_LBUTTONDOWN => {
                let double = DOUBLE.take();
                if wp & (4 | 8) == 0 && double.is_some_and(|click| click.window == h
                    && (GetMessageTime() as u32).wrapping_sub(click.when) <= GetDoubleClickTime()
                    && same_click_area(click.point, point(lp))) {
                    SendMessageW(h, EM_SETSEL, 0, -1);
                    SendMessageW(h, EM_SCROLLCARET, 0, 0);
                    return Some(0);
                }
            }
            WM_LBUTTONUP | WM_MOUSEMOVE if msg == WM_LBUTTONUP || wp & 1 != 0 => {
                if DOUBLE.get().is_some_and(|click| click.window == h && !same_click_area(click.point, point(lp))) {
                    DOUBLE.set(None);
                }
            }
            WM_CHAR if wp == 1 => {
                SendMessageW(h, EM_SETSEL, 0, -1);
                SendMessageW(h, EM_SCROLLCARET, 0, 0);
                return Some(0);
            }
            WM_KEYDOWN if wp == VK_DELETE as usize && writable => {
                if GetKeyState(VK_CONTROL as i32) < 0 && GetKeyState(VK_MENU as i32) >= 0 {
                    erase_word(h, true, masked(h, style));
                    return Some(0);
                }
                set_flag(h, REDO, false);
            }
            WM_CHAR if matches!(wp, 25 | 26) && !masked(h, style) => {
                use windows_sys::Win32::UI::Input::KeyboardAndMouse::VK_SHIFT;
                let redo = wp == 25 || GetKeyState(VK_SHIFT as i32) < 0;
                if writable && lp & (1 << 30) == 0 && (!redo || flag(h, REDO)) && SendMessageW(h, EM_CANUNDO, 0, 0) != 0 {
                    SendMessageW(h, EM_UNDO, 0, 0);
                }
                return Some(0);
            }
            WM_CHAR if matches!(wp, 8 | 22 | 24) || wp >= 32 => set_flag(h, REDO, false),
            WM_UNDO if writable && !masked(h, style) => return Some(SendMessageW(h, EM_UNDO, 0, 0)),
            EM_UNDO if writable && !masked(h, style) && SendMessageW(h, EM_CANUNDO, 0, 0) != 0 => {
                set_flag(h, REDO, !flag(h, REDO));
            }
            _ => {}
        }
        None
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_word_goes_with_the_spaces_after_it() {
        let text: Vec<u16> = "one two  ".encode_utf16().collect();
        for (caret, start) in [(9, 4), (7, 4), (5, 4), (4, 0), (2, 0), (0, 0)] {
            assert_eq!(word_edge(&text, caret, false, false), start, "{caret}");
        }
    }

    #[test]
    fn word_edges_preserve_utf16_boundaries() {
        let text: Vec<u16> = "one два🐱  last".encode_utf16().collect();
        assert_eq!(word_edge(&text, 7, true, false), 11);
        assert_eq!(word_edge(&text, 9, false, false), 7);
        assert_eq!(word_edge(&text, 7, false, false), 4);
    }

    fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }

    unsafe fn control(style: i32) -> HWND {
        let h = unsafe {
            CreateWindowExW(0, wide("EDIT").as_ptr(), std::ptr::null(), WS_CHILD | style as u32,
                0, 0, 140, 28, HWND_MESSAGE, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null())
        };
        assert!(!h.is_null());
        h
    }

    unsafe fn value(h: HWND) -> String {
        let mut buf = [0u16; 64];
        let len = unsafe { GetWindowTextW(h, buf.as_mut_ptr(), buf.len() as i32) }.max(0) as usize;
        String::from_utf16_lossy(&buf[..len])
    }

    #[test]
    fn ctrl_backspace_in_a_real_field() {
        unsafe {
            let h = control(0);
            let after = |a: usize, b: isize| {
                SetWindowTextW(h, wide("one two three").as_ptr());
                SendMessageW(h, EM_SETSEL, a, b);
                delete_word(h);
                value(h)
            };
            assert_eq!(after(13, 13), "one two ");
            assert_eq!(after(4, 4), "two three");
            assert_eq!(after(0, 8), "three", "only the selection");
            assert_eq!(after(0, 0), "one two three");
            DestroyWindow(h);
        }
    }

    #[test]
    fn native_edit_undo_redo_and_triple_click() {
        unsafe {
            let h = control(0);
            attach(h);
            SetWindowTextW(h, wide("one two").as_ptr());
            SendMessageW(h, WM_CHAR, 1, 0);
            assert_eq!(selection(h), (0, 7));
            SendMessageW(h, EM_REPLACESEL, 1, wide("new").as_ptr() as LPARAM);
            SendMessageW(h, WM_CHAR, 25, 0);
            assert_eq!(value(h), "new", "redo before undo is a no-op");
            SendMessageW(h, WM_UNDO, 0, 0);
            assert_eq!(value(h), "one two");
            SendMessageW(h, WM_CHAR, 25, 0);
            assert_eq!(value(h), "new");
            SetWindowTextW(h, wide("one two").as_ptr());
            let click = 3 | (4 << 16);
            SendMessageW(h, WM_LBUTTONDBLCLK, 1, click);
            SendMessageW(h, WM_LBUTTONUP, 0, click);
            SendMessageW(h, WM_LBUTTONDOWN, 1, click);
            assert_eq!(selection(h), (0, 7));
            DestroyWindow(h);
        }
    }
}
