//! What a plain text field of Windows (`EDIT`) does not do by itself.

use windows_sys::Win32::{
    Foundation::{HWND, LPARAM, LRESULT, RECT, WPARAM},
    Graphics::Gdi::{InvalidateRect, RDW_FRAME, RDW_INVALIDATE, RedrawWindow},
    UI::{
        Input::KeyboardAndMouse::{GetKeyState, VK_CONTROL, VK_ESCAPE, VK_MENU, VK_RETURN, VK_TAB},
        Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass},
        WindowsAndMessaging::{
            GetWindowTextLengthW, GetWindowTextW, HTCLIENT, SendMessageW, WM_CHAR, WM_CLEAR,
            WM_CUT, WM_KEYDOWN, WM_KILLFOCUS, WM_NCCALCSIZE, WM_NCDESTROY, WM_NCHITTEST,
            WM_NCPAINT, WM_PASTE, WM_SETFOCUS, WM_SETTEXT, WM_SIZE, WM_UNDO,
        },
    },
};

/// What Ctrl+Backspace arrives as, in a WM_CHAR. Without an answer of ours the field types it, as a small box.
pub const CTRL_BACKSPACE: usize = 0x7F;

/// `EM_SETCUEBANNER`: sets placeholder text on a single-line `EDIT`.
pub const EM_SETCUEBANNER: u32 = 0x1501;

const EM_GETSEL: u32 = 0x00B0; // kept local so winrust-common does not pull in Win32_UI_Controls
const EM_SETSEL: u32 = 0x00B1;
const EM_REPLACESEL: u32 = 0x00C2;
const SUBCLASS_ID: usize = 0x5752_4544; // "WRED"

/// Opt-in behaviors for a native `EDIT` control.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EditFlags(u8);

impl EditFlags {
    pub const NONE: Self = Self(0);
    /// Swallow Enter (`VK_RETURN` / `13`) and Esc (`VK_ESCAPE` / `27`), forwarding `WM_KEYDOWN` to `on_key`.
    pub const FORWARD_ENTER_ESC: Self = Self(1 << 0);
    /// Swallow Tab (`VK_TAB` / `9`), forwarding `WM_KEYDOWN` to `on_key`.
    pub const FORWARD_TAB: Self = Self(1 << 1);
    /// Select all on Ctrl+A (`WM_KEYDOWN` `'A'` without Alt, and `WM_CHAR` `0x01`) without beeping.
    pub const CTRL_A: Self = Self(1 << 2);
    /// Delete the selection or previous word on Ctrl+Backspace (`WM_CHAR` `0x7F`).
    pub const CTRL_BACKSPACE: Self = Self(1 << 3);

    pub const fn union(self, other: Self) -> Self { Self(self.0 | other.0) }
    pub const fn contains(self, other: Self) -> bool { self.0 & other.0 == other.0 }
}

impl std::ops::BitOr for EditFlags {
    type Output = Self;
    fn bitor(self, rhs: Self) -> Self { self.union(rhs) }
}

/// Optional custom non-client frame hooks for a native `EDIT`.
#[derive(Clone, Copy, Default)]
pub struct FrameHooks {
    /// Adjusts the window rect into the client rect during `WM_NCCALCSIZE`.
    pub calc_size: Option<unsafe fn(HWND, &mut RECT)>,
    /// Paints the non-client frame during `WM_NCPAINT` and after focus changes.
    pub paint: Option<unsafe fn(HWND)>,
}

/// Configuration for [`subclass`].
#[derive(Clone, Copy, Default)]
pub struct EditOptions<'a> {
    pub flags: EditFlags,
    /// Called for flagged `WM_KEYDOWN` keys (Enter/Esc/Tab). Return `true` to suppress default handling.
    pub on_key: Option<unsafe fn(HWND, u16) -> bool>,
    /// Optional custom `WM_NCCALCSIZE` / `WM_NCPAINT` frame callbacks.
    pub frame: FrameHooks,
    /// Optional hook run before default subclass processing. Return `Some(result)` to intercept.
    pub on_msg: Option<unsafe fn(HWND, u32, WPARAM, LPARAM) -> Option<LRESULT>>,
    /// Invalidate when an edit message flips the control between empty and non-empty.
    pub invalidate_on_empty: bool,
    /// Optional cue banner `(text, show_when_focused)` applied when attaching.
    pub cue_banner: Option<(&'a str, bool)>,
}

struct SubclassData {
    flags: EditFlags,
    on_key: Option<unsafe fn(HWND, u16) -> bool>,
    frame: FrameHooks,
    on_msg: Option<unsafe fn(HWND, u32, WPARAM, LPARAM) -> Option<LRESULT>>,
    invalidate_on_empty: bool,
}

/// Where the word before `caret` starts; the spaces after it belong to it.
fn word_start(text: &[u16], caret: usize) -> usize {
    let mut i = caret.min(text.len());
    while i > 0 && text[i - 1] == b' ' as u16 { i -= 1; }
    while i > 0 && text[i - 1] != b' ' as u16 { i -= 1; }
    i
}

/// Ctrl without Alt: AltGr is Ctrl+Alt and types letters.
fn ctrl_no_alt() -> bool {
    unsafe { GetKeyState(VK_CONTROL as i32) < 0 && GetKeyState(VK_MENU as i32) >= 0 }
}

/// Sets the placeholder cue banner on a single-line `EDIT` control.
///
/// # Safety
/// `h` must be an `EDIT` control of this thread.
pub unsafe fn set_cue_banner(h: HWND, text: &str, show_when_focused: bool) {
    let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
    unsafe { SendMessageW(h, EM_SETCUEBANNER, show_when_focused as usize, wide.as_ptr() as isize) };
}

/// Ctrl+Backspace in the field `h`: deletes the selection, or back to the start of the previous word.
///
/// # Safety
/// `h` must be an EDIT control of this thread.
pub unsafe fn delete_word(h: HWND) {
    unsafe {
        let (mut a, mut b) = (0u32, 0u32);
        SendMessageW(h, EM_GETSEL, &mut a as *mut u32 as usize, &mut b as *mut u32 as isize);
        if a == 0 && b == 0 {
            return; // avoid a spurious EN_CHANGE when there is nothing to delete
        }
        if a == b {
            let mut buf = vec![0u16; GetWindowTextLengthW(h).max(0) as usize + 1];
            let n = GetWindowTextW(h, buf.as_mut_ptr(), buf.len() as i32).max(0) as usize;
            SendMessageW(h, EM_SETSEL, word_start(&buf[..n], a as usize), a as isize);
            buf.fill(0); // it may be a password
        }
        SendMessageW(h, EM_REPLACESEL, 1, [0u16].as_ptr() as isize);
    }
}

/// Handles opted-in single-line `EDIT` key and beep messages, returning `Some(lresult)` when handled.
///
/// # Safety
/// `h` must be an `EDIT` control of this thread.
pub unsafe fn handle_msg(
    h: HWND,
    msg: u32,
    wp: WPARAM,
    _lp: LPARAM,
    flags: EditFlags,
    on_key: Option<unsafe fn(HWND, u16) -> bool>,
) -> Option<LRESULT> {
    unsafe {
        match msg {
            WM_KEYDOWN => {
                let vk = wp as u16;
                if flags.contains(EditFlags::CTRL_A) && vk == b'A' as u16 && ctrl_no_alt() {
                    SendMessageW(h, EM_SETSEL, 0, -1);
                    return Some(0);
                }
                let forward = (flags.contains(EditFlags::FORWARD_ENTER_ESC)
                    && matches!(vk, VK_RETURN | VK_ESCAPE))
                    || (flags.contains(EditFlags::FORWARD_TAB) && vk == VK_TAB);
                if forward {
                    let handled = match on_key {
                        Some(cb) => cb(h, vk),
                        None => true,
                    };
                    if handled {
                        return Some(0);
                    }
                }
            }
            WM_CHAR => {
                if flags.contains(EditFlags::FORWARD_ENTER_ESC) && matches!(wp, 13 | 27) {
                    return Some(0);
                }
                if flags.contains(EditFlags::FORWARD_TAB) && wp == 9 {
                    return Some(0);
                }
                if flags.contains(EditFlags::CTRL_A) && wp == 1 {
                    SendMessageW(h, EM_SETSEL, 0, -1);
                    return Some(0);
                }
                if flags.contains(EditFlags::CTRL_BACKSPACE) && wp == CTRL_BACKSPACE {
                    delete_word(h);
                    return Some(0);
                }
            }
            _ => {}
        }
        None
    }
}

/// Installs the opt-in `EDIT` subclass on `h`. Returns `true` on success.
///
/// # Safety
/// `h` must be a valid `EDIT` control created on the current thread.
pub unsafe fn subclass(h: HWND, opts: EditOptions<'_>) -> bool {
    if let Some((text, show_when_focused)) = opts.cue_banner {
        unsafe { set_cue_banner(h, text, show_when_focused) };
    }
    let raw = Box::into_raw(Box::new(SubclassData {
        flags: opts.flags,
        on_key: opts.on_key,
        frame: opts.frame,
        on_msg: opts.on_msg,
        invalidate_on_empty: opts.invalidate_on_empty,
    }));
    let ok = unsafe { SetWindowSubclass(h, Some(edit_subclass_proc), SUBCLASS_ID, raw as usize) };
    if ok == 0 {
        unsafe { drop(Box::from_raw(raw)) };
        return false;
    }
    true
}

unsafe extern "system" fn edit_subclass_proc(
    h: HWND,
    msg: u32,
    wp: WPARAM,
    lp: LPARAM,
    id: usize,
    data_ptr: usize,
) -> LRESULT {
    unsafe {
        let data = &*(data_ptr as *const SubclassData);
        if let Some(on_msg) = data.on_msg
            && let Some(res) = on_msg(h, msg, wp, lp)
        {
            return res;
        }
        if msg == WM_NCDESTROY {
            let _ = RemoveWindowSubclass(h, Some(edit_subclass_proc), id);
            drop(Box::from_raw(data_ptr as *mut SubclassData));
            return DefSubclassProc(h, msg, wp, lp);
        }
        match msg {
            WM_NCCALCSIZE => {
                if let Some(calc) = data.frame.calc_size {
                    let r = &mut *(lp as *mut RECT);
                    calc(h, r);
                    return 0;
                }
            }
            WM_NCPAINT => {
                if let Some(paint) = data.frame.paint {
                    paint(h);
                    return 0;
                }
            }
            WM_NCHITTEST if data.frame.calc_size.is_some() => return HTCLIENT as LRESULT,
            _ => {}
        }
        let track_empty = data.invalidate_on_empty
            && matches!(msg, WM_CHAR | WM_KEYDOWN | WM_SETTEXT | WM_PASTE | WM_CUT | WM_CLEAR | WM_UNDO);
        let was_empty = track_empty && GetWindowTextLengthW(h) == 0;
        let res = match handle_msg(h, msg, wp, lp, data.flags, data.on_key) {
            Some(r) => r,
            None => {
                let r = DefSubclassProc(h, msg, wp, lp);
                match msg {
                    WM_SETFOCUS | WM_KILLFOCUS => {
                        if let Some(paint) = data.frame.paint {
                            paint(h);
                        }
                    }
                    WM_SIZE if data.frame.paint.is_some() => {
                        RedrawWindow(h, std::ptr::null(), std::ptr::null_mut(), RDW_FRAME | RDW_INVALIDATE);
                    }
                    _ => {}
                }
                r
            }
        };
        if track_empty && was_empty != (GetWindowTextLengthW(h) == 0) {
            InvalidateRect(h, std::ptr::null(), 1);
        }
        res
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU16, Ordering};

    static LAST_KEY: AtomicU16 = AtomicU16::new(0);

    unsafe fn record_key(_h: HWND, vk: u16) -> bool {
        LAST_KEY.store(vk, Ordering::Relaxed);
        true
    }

    #[test]
    fn a_word_goes_with_the_spaces_after_it() {
        let text: Vec<u16> = "one two  ".encode_utf16().collect();
        for (caret, start) in [(9, 4), (7, 4), (5, 4), (4, 0), (2, 0), (0, 0), (99, 4)] {
            assert_eq!(word_start(&text, caret), start, "{caret}");
        }
    }

    #[test]
    fn ctrl_backspace_in_a_real_field() {
        use windows_sys::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, HWND_MESSAGE, SetWindowTextW, WS_CHILD};
        let w = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
        unsafe {
            let h = CreateWindowExW(0, w("EDIT").as_ptr(), std::ptr::null(), WS_CHILD, 0, 0, 100, 20, HWND_MESSAGE, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null());
            assert!(!h.is_null());
            let after = |a: usize, b: isize| {
                SetWindowTextW(h, w("one two three").as_ptr());
                SendMessageW(h, EM_SETSEL, a, b);
                delete_word(h);
                let mut buf = [0u16; 32];
                let n = GetWindowTextW(h, buf.as_mut_ptr(), 32) as usize;
                String::from_utf16_lossy(&buf[..n])
            };
            assert_eq!(after(13, 13), "one two ");
            assert_eq!(after(4, 4), "two three");
            assert_eq!(after(0, 8), "three", "only the selection");
            assert_eq!(after(0, 0), "one two three");
            DestroyWindow(h);
        }
    }

    #[test]
    fn subclass_handles_ctrl_a_ctrl_backspace_and_swallows_beeps() {
        use windows_sys::Win32::UI::WindowsAndMessaging::{CreateWindowExW, DestroyWindow, HWND_MESSAGE, SetWindowTextW, WS_CHILD};
        let w = |s: &str| s.encode_utf16().chain([0]).collect::<Vec<u16>>();
        unsafe {
            let h = CreateWindowExW(0, w("EDIT").as_ptr(), std::ptr::null(), WS_CHILD, 0, 0, 120, 24, HWND_MESSAGE, std::ptr::null_mut(), std::ptr::null_mut(), std::ptr::null());
            assert!(!h.is_null());
            assert!(subclass(h, EditOptions {
                flags: EditFlags::FORWARD_ENTER_ESC | EditFlags::FORWARD_TAB | EditFlags::CTRL_A | EditFlags::CTRL_BACKSPACE,
                on_key: Some(record_key),
                ..Default::default()
            }));

            LAST_KEY.store(0, Ordering::Relaxed);
            assert_eq!(SendMessageW(h, WM_KEYDOWN, VK_RETURN as usize, 0), 0);
            assert_eq!(LAST_KEY.load(Ordering::Relaxed), VK_RETURN);
            assert_eq!(SendMessageW(h, WM_KEYDOWN, VK_ESCAPE as usize, 0), 0);
            assert_eq!(LAST_KEY.load(Ordering::Relaxed), VK_ESCAPE);
            assert_eq!(SendMessageW(h, WM_KEYDOWN, VK_TAB as usize, 0), 0);
            assert_eq!(LAST_KEY.load(Ordering::Relaxed), VK_TAB);

            SetWindowTextW(h, w("alpha beta").as_ptr());
            SendMessageW(h, WM_CHAR, 13, 0);
            SendMessageW(h, WM_CHAR, 27, 0);
            SendMessageW(h, WM_CHAR, 9, 0);
            let mut buf = [0u16; 32];
            let n = GetWindowTextW(h, buf.as_mut_ptr(), 32) as usize;
            assert_eq!(String::from_utf16_lossy(&buf[..n]), "alpha beta");

            SendMessageW(h, EM_SETSEL, 10, 10);
            SendMessageW(h, WM_CHAR, CTRL_BACKSPACE, 0);
            let n = GetWindowTextW(h, buf.as_mut_ptr(), 32) as usize;
            assert_eq!(String::from_utf16_lossy(&buf[..n]), "alpha ");

            SendMessageW(h, WM_CHAR, 1, 0); // Ctrl+A
            SendMessageW(h, WM_CHAR, b'z' as usize, 0);
            let n = GetWindowTextW(h, buf.as_mut_ptr(), 32) as usize;
            assert_eq!(String::from_utf16_lossy(&buf[..n]), "z");

            DestroyWindow(h);
        }
    }
}
