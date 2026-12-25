//! The folder's own menus, painted in our colours: the WinRust menu in `winrust_common::menu`, shared with veloce.
//! Only the glyphs of rust-explorer's own commands in a themed Shell menu live here.
pub use winrust_common::menu::*;
use windows_sys::Win32::UI::WindowsAndMessaging::HMENU;

fn glyph(id: u32) -> &'static str {
    match id {
        crate::MENU_ZIP => "\u{E8B7}",
        crate::MENU_EXTRACT => "\u{E896}",
        crate::MENU_PIN => "\u{E718}",
        crate::MENU_RENAME => "\u{E8AC}",
        crate::MENU_CMD | crate::MENU_TERM => "\u{E756}",
        crate::MENU_CODE => "\u{E943}",
        _ => "",
    }
}

/// Called after the Shell's WM_INITMENUPOPUP so it can finish the menu before we restyle its ordinary rows.
pub unsafe fn init_shell_popup(m: HMENU) {
    unsafe { winrust_common::menu::init_shell_popup(m, glyph) }
}
