#![allow(unsafe_op_in_unsafe_fn)]
//! Per-item visibility toggles and right-click context dispatch for the left navigation pane.
use super::*;
use super::super::nav_pins::NAV;
use std::cell::Cell;

/// Optional items/sections of the left navigation pane that the user can show or hide.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum NavOption { Home, OneDrive, Recent, RecycleBin, ThisPc, Network }

pub const NAV_VIS_FIRST: usize = 710;
pub const NAV_VIS_LAST: usize = 715;

const ALL_NAV_OPTIONS: [NavOption; 6] = [
    NavOption::Home,
    NavOption::OneDrive,
    NavOption::Recent,
    NavOption::RecycleBin,
    NavOption::ThisPc,
    NavOption::Network,
];

thread_local! {
    pub(crate) static NAV_VIS_MASK: Cell<u8> = const { Cell::new(0) };
}

pub fn nav_vis_id(opt: NavOption) -> usize {
    NAV_VIS_FIRST + opt as usize
}

pub fn nav_option_for_id(id: usize) -> Option<NavOption> {
    (NAV_VIS_FIRST..=NAV_VIS_LAST).contains(&id).then(|| ALL_NAV_OPTIONS[id - NAV_VIS_FIRST])
}

fn nav_option_marker(opt: NavOption) -> PathBuf {
    if opt == NavOption::OneDrive { return onedrive_marker(); }
    let file = match opt {
        NavOption::Home => r"WinRust\nav-hide-home.txt",
        NavOption::OneDrive => unreachable!(),
        NavOption::Recent => r"WinRust\nav-hide-recent.txt",
        NavOption::RecycleBin => r"WinRust\nav-hide-bin.txt",
        NavOption::ThisPc => r"WinRust\nav-hide-thispc.txt",
        NavOption::Network => r"WinRust\nav-hide-network.txt",
    };
    PathBuf::from(env::var_os("APPDATA").unwrap_or_default()).join(file)
}

pub fn nav_option_hidden(opt: NavOption) -> bool {
    nav_option_marker(opt).exists()
}

pub fn set_nav_option_hidden(opt: NavOption, hide: bool) -> std::io::Result<()> {
    if opt == NavOption::OneDrive { return set_onedrive_hidden(hide); }
    let m = nav_option_marker(opt);
    if hide {
        if let Some(d) = m.parent() { std::fs::create_dir_all(d)?; }
        std::fs::write(&m, "hidden\r\n")?;
    } else if m.exists() {
        std::fs::remove_file(&m)?;
    }
    nav_refresh();
    Ok(())
}

pub fn toggle_nav_option(h: HWND, opt: NavOption) {
    let hide = !nav_option_hidden(opt);
    if let Err(e) = set_nav_option_hidden(opt, hide) {
        crate::warn(h, &trf!("rust_explorer.nav_save_failed", e));
    }
    let message = pins::changed_msg();
    if message != 0 { unsafe { PostMessageW(HWND_BROADCAST, message, h as usize, 0); } }
}

pub fn handle_nav_vis(h: HWND, id: usize) -> bool {
    let Some(opt) = nav_option_for_id(id) else { return false; };
    toggle_nav_option(h, opt);
    true
}

pub fn nav_pane_label() -> &'static str {
    tr!("rust_explorer.nav_pane")
}

pub fn nav_option_glyph(opt: NavOption) -> &'static str {
    match opt {
        NavOption::Home => "\u{E80F}",
        NavOption::OneDrive => ONEDRIVE_GLYPH,
        NavOption::Recent => "\u{E823}",
        NavOption::RecycleBin => "\u{E74D}",
        NavOption::ThisPc => "\u{E7F4}",
        NavOption::Network => "\u{E968}",
    }
}

pub fn nav_option_label(opt: NavOption) -> &'static str {
    match opt {
        NavOption::Home => tr!("rust_explorer.nav_show_home"),
        NavOption::OneDrive => tr!("rust_explorer.nav_show_onedrive"),
        NavOption::Recent => tr!("rust_explorer.nav_show_recent"),
        NavOption::RecycleBin => tr!("rust_explorer.nav_show_recycle_bin"),
        NavOption::ThisPc => tr!("rust_explorer.nav_show_this_pc"),
        NavOption::Network => tr!("rust_explorer.nav_show_network"),
    }
}

pub fn nav_option_hide_label(opt: NavOption) -> &'static str {
    match opt {
        NavOption::Home => tr!("rust_explorer.nav_hide_home"),
        NavOption::OneDrive => tr!("rust_explorer.nav_hide_onedrive"),
        NavOption::Recent => tr!("rust_explorer.nav_hide_recent"),
        NavOption::RecycleBin => tr!("rust_explorer.nav_hide_recycle_bin"),
        NavOption::ThisPc => tr!("rust_explorer.nav_hide_this_pc"),
        NavOption::Network => tr!("rust_explorer.nav_hide_network"),
    }
}

pub unsafe fn append_nav_vis_items(m: HMENU) {
    for opt in ALL_NAV_OPTIONS {
        if opt == NavOption::OneDrive && onedrive_roots().is_empty() { continue; }
        if opt == NavOption::Recent && !recent_allowed() { continue; }
        crate::menu::item(m, nav_vis_id(opt), nav_option_glyph(opt), nav_option_label(opt), !nav_option_hidden(opt));
    }
}

pub unsafe fn append_nav_pane_menu(m: HMENU) {
    let sub = CreatePopupMenu();
    append_nav_vis_items(sub);
    crate::menu::submenu(m, "\u{E8A0}", nav_pane_label(), sub);
}

pub(crate) fn nav_vis_mask() -> u8 {
    let mut mask = 0u8;
    for (bit_i, opt) in ALL_NAV_OPTIONS.iter().enumerate() {
        if !nav_option_hidden(*opt) { mask |= 1 << bit_i; }
    }
    if !onedrive_roots().is_empty() { mask |= 1 << 6; }
    if recent_allowed() { mask |= 1 << 7; }
    mask
}

/// Dispatches right-click on any row, section heading, or empty area of the navigation pane.
pub(crate) unsafe fn nav_rclick(h: HWND, x: i32, y: i32) {
    let mut at = POINT { x, y };
    ClientToScreen(h, &mut at);
    let row_info = nav_row_at(y).and_then(|i| NAV.with_borrow(|n| n.get(i).map(|it| (i, it.path.clone(), it.sec))));
    match row_info {
        Some((i, path, None)) if !path.as_os_str().is_empty() && !command_row(&path) && !crate::is_network(&path) => {
            crate::nav_menu(GetParent(h), path, is_pin(i), i, at);
        }
        Some((_, path, sec)) => {
            let hide = if sec == Some(Section::Network) || crate::is_network(&path) || path.as_os_str() == MAPDRIVE || path.as_os_str() == SAVENET {
                Some(NavOption::Network)
            } else if path.as_os_str() == RECENT {
                Some(NavOption::Recent)
            } else {
                None
            };
            crate::nav_pane_menu(GetParent(h), hide, at);
        }
        None => crate::nav_pane_menu(GetParent(h), None, at),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nav_visibility_ids_roundtrip_and_stay_in_range() {
        for opt in ALL_NAV_OPTIONS {
            let id = nav_vis_id(opt);
            assert!((NAV_VIS_FIRST..=NAV_VIS_LAST).contains(&id));
            assert_eq!(nav_option_for_id(id), Some(opt));
        }
        assert_eq!(nav_option_for_id(NAV_VIS_FIRST - 1), None);
        assert_eq!(nav_option_for_id(NAV_VIS_LAST + 1), None);
    }
}
