//! Non-activating keyboard routing and input handling for the emoji picker.

use super::*;
use std::sync::atomic::{AtomicIsize, Ordering};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{
    GetKeyState, GetKeyboardLayout, ToUnicodeEx, VK_BACK, VK_CAPITAL, VK_CONTROL, VK_MENU, VK_RMENU, VK_SHIFT,
    VK_SPACE,
};
use windows_sys::Win32::UI::WindowsAndMessaging::GetWindowThreadProcessId;

pub(super) const KEY: u32 = WM_APP + 1;
pub(super) static OPEN_HW: AtomicIsize = AtomicIsize::new(0);
pub(super) static TARGET_HW: AtomicIsize = AtomicIsize::new(0);

/// True while the non-activating picker is visible; the keyboard hook checks this before forwarding keys.
pub fn is_open() -> bool {
    OPEN_HW.load(Ordering::SeqCst) != 0
}

/// Keys the emoji picker owns while open (navigation, dismiss, and search typing).
pub fn wants_key(vk: u16, ctrl: bool, shift: bool) -> bool {
    if ctrl {
        return matches!(vk, VK_BACK | VK_DELETE | VK_LEFT | VK_RIGHT | VK_HOME | VK_END | VK_INSERT
            | VK_A | VK_C | VK_X | VK_V | VK_Z | VK_Y);
    }
    matches!(
        vk,
        VK_ESCAPE | VK_RETURN | VK_DELETE | VK_BACK
            | VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN | VK_SPACE | VK_HOME | VK_END | VK_TAB | VK_APPS
            | 0x30..=0x39 | 0x41..=0x5A | 0x60..=0x6F | 0xBA..=0xC0 | 0xDB..=0xDF | 0xE2
    ) || shift && matches!(vk, VK_F10 | VK_INSERT)
}

/// Forward a key press from the low-level keyboard hook to the non-activating picker window.
pub unsafe fn forward_key(vk: u16, scan: u16, ctrl: bool, shift: bool, altgr: bool) -> bool {
    let hw = OPEN_HW.load(Ordering::SeqCst) as HWND;
    if hw.is_null() || super::search::IN_MENU.load(Ordering::SeqCst)
        || GetForegroundWindow() as isize != TARGET_HW.load(Ordering::SeqCst) {
        return false;
    }
    let mods = (ctrl as isize) | ((shift as isize) << 1) | ((altgr as isize) << 2);
    PostMessageW(hw, KEY, vk as usize, (scan as isize) | (mods << 16)) != 0
}

unsafe fn translate_key(vk: u16, scan: u16, shift: bool, altgr: bool) -> Vec<char> {
    let mut ks = [0u8; 256];
    if shift {
        ks[VK_SHIFT as usize] = 0x80;
    }
    if altgr {
        ks[VK_CONTROL as usize] = 0x80;
        ks[VK_MENU as usize] = 0x80;
        ks[VK_RMENU as usize] = 0x80;
    }
    if GetKeyState(VK_CAPITAL as i32) & 1 != 0 {
        ks[VK_CAPITAL as usize] = 0x01;
    }
    let target = TARGET.get();
    let tid = if !target.is_null() && IsWindow(target) != 0 {
        GetWindowThreadProcessId(target, null_mut())
    } else {
        0
    };
    let hkl = GetKeyboardLayout(tid);
    let mut buf = [0u16; 8];
    // Flag 0x4 (Windows 10 1607+): do not modify keyboard state (preserves dead keys).
    let n = ToUnicodeEx(vk as u32, scan as u32, ks.as_ptr(), buf.as_mut_ptr(), buf.len() as i32, 0x4, hkl);
    if n > 0 {
        char::decode_utf16(buf[..n as usize].iter().copied()).filter_map(Result::ok).collect()
    } else {
        Vec::new()
    }
}

pub(super) unsafe fn on_forwarded_key(hw: HWND, wp: WPARAM, lp: LPARAM) {
    let vk = wp as u16;
    let scan = (lp & 0xFFFF) as u16;
    let mods = ((lp >> 16) & 0xFF) as u8;
    let (ctrl, shift, altgr) = (mods & 1 != 0, mods & 2 != 0, mods & 4 != 0);
    use super::search;
    match action(vk, ctrl, shift, search::focused()) {
        Action::Command => on_keydown(hw, vk),
        Action::Toggle => search::focus(hw, !search::focused()),
        Action::Edit => search::input(hw, vk, ctrl, shift),
        Action::Menu => super::input::at_scale(|| search::context(hw, None)),
        Action::Type => search::character(hw, translate_key(vk, scan, shift, altgr)),
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Action { Command, Toggle, Edit, Menu, Type }

fn action(vk: u16, ctrl: bool, shift: bool, search: bool) -> Action {
    match vk {
        VK_TAB => Action::Toggle,
        VK_APPS => Action::Menu,
        VK_F10 if shift => Action::Menu,
        VK_ESCAPE | VK_RETURN | VK_UP | VK_DOWN => Action::Command,
        VK_LEFT | VK_RIGHT | VK_HOME | VK_END if !search && !ctrl && !shift => Action::Command,
        VK_LEFT | VK_RIGHT | VK_HOME | VK_END | VK_BACK | VK_DELETE | VK_INSERT => Action::Edit,
        _ if ctrl => Action::Edit,
        _ => Action::Type,
    }
}

pub(super) unsafe fn on_keydown(hw: HWND, vk: u16) {
    let items = current_items();
    let n = items.len();
    match vk {
        VK_ESCAPE => close_picker(),
        VK_RETURN if n > 0 => {
            let idx = SEL.get().min(n - 1);
            pick_char(items[idx]);
        }
        VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN | VK_HOME | VK_END if n > 0 => {
            super::search::focus(hw, false);
            let (sel, scroll) = match vk {
                VK_HOME => (0, 0),
                VK_END => (n - 1, n.div_ceil(COLS).saturating_sub(VISIBLE_ROWS.get())),
                _ => arrow(vk, SEL.get(), SCROLL.get(), VISIBLE_ROWS.get(), n),
            };
            SEL.set(sel);
            SCROLL.set(scroll);
            InvalidateRect(hw, null(), 0);
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn wants_key_accepts_nav_and_typing_but_leaves_unrelated_keys() {
        for vk in [VK_ESCAPE, VK_RETURN, VK_DELETE, VK_BACK, VK_LEFT, VK_RIGHT, VK_UP, VK_DOWN, VK_SPACE, b'A' as u16, b'0' as u16] {
            assert!(wants_key(vk, false, false));
        }
        assert!(wants_key(VK_BACK, true, false));
        assert!(wants_key(VK_A, true, false));
        assert!(wants_key(VK_C, true, false));
        assert!(wants_key(VK_INSERT, false, true));
        assert!(!wants_key(VK_F1, false, false));
        assert!(!wants_key(VK_P, true, false));
    }

    #[test]
    fn arrows_edit_the_search_or_move_between_tiles() {
        assert_eq!(action(VK_LEFT, false, false, false), Action::Command);
        assert_eq!(action(VK_LEFT, false, false, true), Action::Edit);
        assert_eq!(action(VK_LEFT, true, true, false), Action::Edit);
        assert_eq!(action(VK_UP, false, false, true), Action::Command);
        assert_eq!(action(VK_F10, false, true, true), Action::Menu);
        assert_eq!(action(VK_TAB, false, true, true), Action::Toggle);
    }
}
