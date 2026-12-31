//! Custom rows for the Appearance section of rust-settings: the five desktop icons controlled by Windows'
//! Personalization -> Themes -> "Desktop icon settings" dialog, plus a shortcut to that dialog. The page builder in
//! `rows/pages.rs` calls `append` after the Appearance toggles.

use super::*;
use winrust_common::deskicons;

/// Opens Windows Settings' Themes page; Windows' own "Desktop icon settings" link lives there too.
/// `security::open_uri` only lets Defender links through, so open the address directly (as `default_apps::open` does).
pub(super) unsafe fn open_theme_page(hwnd: HWND) {
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    let (op, uri) = (wide("open"), wide("ms-settings:themes"));
    unsafe { ShellExecuteW(hwnd, op.as_ptr(), uri.as_ptr(), null(), null(), SW_SHOWNORMAL) };
}

pub(super) fn append(rows: &mut Vec<Row>) {
    rows.extend([
        Row::Header(tr!("rust_settings.desktop_icons").into()),
        toggle_row(tr!("rust_settings.this_pc"), deskicons::SETTINGS_KEY, deskicons::THIS_PC, 0, u32::from(deskicons::default_hidden(deskicons::THIS_PC))),
        toggle_row(tr!("rust_settings.recycle_bin"), deskicons::SETTINGS_KEY, deskicons::RECYCLE_BIN, 0, u32::from(deskicons::default_hidden(deskicons::RECYCLE_BIN))),
        toggle_row(tr!("rust_settings.user_s_files"), deskicons::SETTINGS_KEY, deskicons::USERS_FILES, 0, u32::from(deskicons::default_hidden(deskicons::USERS_FILES))),
        toggle_row(tr!("rust_settings.control_panel"), deskicons::SETTINGS_KEY, deskicons::CONTROL_PANEL, 0, u32::from(deskicons::default_hidden(deskicons::CONTROL_PANEL))),
        toggle_row(tr!("rust_settings.network"), deskicons::SETTINGS_KEY, deskicons::NETWORK, 0, u32::from(deskicons::default_hidden(deskicons::NETWORK))),
        Row::Item(tr!("rust_settings.windows_theme_settings").into(), String::new(), Cmd::ThemesPage),
    ]);
}
