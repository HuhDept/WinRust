//! Left navigation pane context menu and Quick access pin persistence helpers.
use super::{cmd_label, copy_path_label, more_label, open_cmd, open_label, open_tab_label, open_term, path_text, properties_label, term_label, terminals, wt};
use crate::*;

pub(crate) fn edit_pin(h: HWND, path: &Path, action: pins::Action) {
    pins_saved(h, ui::save_pin(path, action), matches!(action, pins::Action::Pin));
}

/// A Quick access pin dragged to place `to` of the list without it.
pub(crate) fn move_pin(h: HWND, path: &Path, to: usize) {
    pins_saved(h, ui::save_pin_place(path, to), false);
}

/// After a change of the Quick access list: this pane and every other window show the new list, or the error.
/// A folder just pinned to a folded Quick access unfolds it, so the new pin is seen.
fn pins_saved(h: HWND, saved: std::io::Result<()>, unfold: bool) {
    if let Err(e) = saved {
        warn(h, &trf!("rust_explorer.couldn_t_save_quick_access", e));
        return;
    }
    if unfold && ui::section_folded(ui::Section::Quick) {
        ui::set_section_folded(ui::Section::Quick, false);
        ui::nav_refresh();
    } else {
        ui::nav_refresh_pins();
    }
    jump_list::refresh();
    let message = pins::changed_msg();
    if message != 0 { unsafe { PostMessageW(HWND_BROADCAST, message, h as usize, 0); } }
}

/// The short menu for a row of the left pane: WinRust's own, so it shows at once; the Shell's long menu is one click away.
/// Returns the picked id (0: none).
fn quick_nav_menu(h: HWND, path: &Path, pinned: bool, hide_opt: Option<ui::NavOption>, custom_terms: &[terminals::Entry], at: POINT) -> u32 {
    let real = path.is_absolute(); // no This PC / Recycle Bin: those have no folder of their own
    let portable = sh::is_portable(&path.to_path_buf());
    unsafe {
        let m = CreatePopupMenu();
        let add = |id: u32, glyph: &'static str, label: &str| menu::item(m, id as usize, glyph, label, false);
        add(MENU_OPEN, "\u{E8E5}", open_label());
        if (real || portable || is_home(path) || this_pc(path)) && !desk() { add(MENU_OPEN_TAB, "\u{E8A9}", open_tab_label()); }
        if real && super::eject::can_eject(path) { add(MENU_EJECT, "\u{E898}", super::eject::label()); }
        if pinned { add(MENU_PIN, "\u{E718}", pins::Action::Unpin.label()); }
        if let Some(opt) = hide_opt {
            add(ui::nav_vis_id(opt) as u32, ui::nav_option_glyph(opt), ui::nav_option_hide_label(opt));
        }
        let _spots = real.then(|| labels::append(m, path));
        menu::sep(m);
        if real {
            add(MENU_COPY_PATH, "\u{E71B}", copy_path_label());
            if can_make_shortcuts(&[path.to_path_buf()], path) { add(MENU_SHORTCUT_DESKTOP, "\u{E71B}", send_to_desktop_label()); }
            if wt().is_some() { add(MENU_TERM, "\u{E756}", term_label()); } else { add(MENU_CMD, "\u{E756}", cmd_label()); }
            for e in custom_terms { add(e.id, "\u{E756}", &e.terminal.label); }
            add(MENU_PROPERTIES, "\u{E946}", properties_label());
            menu::sep(m);
        } else if portable {
            add(MENU_PROPERTIES, "\u{E946}", properties_label());
            menu::sep(m);
        }
        ui::append_nav_pane_menu(m);
        if real {
            menu::sep(m);
            add(MENU_MORE, "\u{E712}", more_label());
        }
        menu::track_at(h, m, Some(at)) as u32
    }
}

/// Context menu for empty navigation pane space, section headings, Network, or Recent rows:
/// lets the user show/hide optional sidebar items (Home, OneDrive, Recent, Recycle Bin, This PC, Network).
pub(crate) fn nav_pane_menu(h: HWND, quick_hide: Option<ui::NavOption>, at: POINT) {
    let id = unsafe {
        let m = CreatePopupMenu();
        if let Some(opt) = quick_hide.filter(|&o| !ui::nav_option_hidden(o)) {
            menu::item(m, 1, ui::nav_option_glyph(opt), ui::nav_option_hide_label(opt), false);
            menu::sep(m);
        }
        ui::append_nav_vis_items(m);
        menu::track_at(h, m, Some(at)) as usize
    };
    if id == 1 {
        if let Some(opt) = quick_hide { ui::toggle_nav_option(h, opt); }
    } else {
        ui::handle_nav_vis(h, id);
    }
}

/// The Shell's own long menu for a row of the left pane (Shift, "Show more options", or a disconnected pin).
fn shell_nav_menu(h: HWND, path: &Path, pinned: bool, onedrive: Option<(u32, &str)>, custom_terms: &[terminals::Entry], at: POINT) -> windows::core::Result<sh::MenuChoice> {
    let paths = [path.to_path_buf()];
    let mut extra = vec![];
    // Windows' own item under "Send to" copies the whole folder there (#3818)
    if can_make_shortcuts(&paths, path) { extra.push((MENU_SHORTCUT_DESKTOP, send_to_desktop_label())); }
    if pinned { extra.push((MENU_PIN, pins::Action::Unpin.label())); }
    extra.extend(onedrive);
    if path.is_absolute() {
        for e in custom_terms { extra.push((e.id, e.terminal.label.as_str())); }
        extra.push((MENU_LABEL, labels::menu_label()));
    }
    sh::show(h, &paths, &extra, (!extra.is_empty()).then_some(at), false)
}

fn open_nav(h: HWND, path: &Path) {
    if is_bin(path) { unsafe { activate(h, path.to_path_buf(), true) }; }
    else { go(h, path.to_path_buf()); }
}

pub(crate) fn nav_menu(h: HWND, path: PathBuf, pinned_row: bool, row: usize, at: POINT) {
    if is_network(&path) { return; }
    let hide_opt = if is_home(&path) {
        Some(ui::NavOption::Home)
    } else if this_pc(&path) {
        Some(ui::NavOption::ThisPc)
    } else if is_bin(&path) {
        Some(ui::NavOption::RecycleBin)
    } else if !pinned_row && !ui::onedrive_hidden() && ui::is_automatic_onedrive_row(row) {
        Some(ui::NavOption::OneDrive)
    } else {
        None
    };
    let onedrive = if hide_opt == Some(ui::NavOption::OneDrive) {
        Some((MENU_HIDE_ONEDRIVE, ui::nav_option_hide_label(ui::NavOption::OneDrive)))
    } else if is_home(&path) && ui::onedrive_hidden() && !ui::onedrive_roots().is_empty() {
        Some((MENU_SHOW_ONEDRIVE, tr!("rust_explorer.show_onedrive_in_quick_access")))
    } else {
        None
    };
    // Windows' menu waits for every extension it has. Ours shows at once; Shift asks the Shell for its extended verbs.
    // The full menu at once (#1425) is for real folders: the Shell may have none for the other rows.
    let custom_terms = if path.is_absolute() { terminals::load_entries() } else { Vec::new() };
    let picked = if (unsafe { GetKeyState(0x10) } < 0 && path.is_absolute()) || (path.is_absolute() && full_menu_marker().exists()) {
        shell_nav_menu(h, &path, pinned_row, onedrive, &custom_terms, at)
    } else {
        match quick_nav_menu(h, &path, pinned_row, hide_opt, &custom_terms, at) {
            0 => return,
            MENU_MORE => shell_nav_menu(h, &path, pinned_row, onedrive, &custom_terms, at),
            id if ui::handle_nav_vis(h, id as usize) => return,
            id => Ok(sh::MenuChoice::Custom(id)),
        }
    };
    match picked {
        Ok(sh::MenuChoice::Custom(MENU_OPEN)) => open_nav(h, &path),
        Ok(sh::MenuChoice::Custom(MENU_OPEN_TAB)) => tab_open(path.clone()),
        Ok(sh::MenuChoice::Custom(MENU_EJECT)) => super::eject::eject(h, &path),
        Ok(sh::MenuChoice::Custom(MENU_LABEL)) => labels::ask(h, &path, Some(at)),
        Ok(sh::MenuChoice::Custom(id)) if labels::is_color(id) => labels::pick(h, &path, id),
        Ok(sh::MenuChoice::Custom(MENU_PIN)) => edit_pin(h, &path, pins::Action::Unpin),
        Ok(sh::MenuChoice::Custom(c @ (MENU_HIDE_ONEDRIVE | MENU_SHOW_ONEDRIVE))) => {
            if let Err(e) = ui::set_onedrive_hidden(c == MENU_HIDE_ONEDRIVE) {
                warn(h, &trf!("rust_explorer.couldn_t_save_quick_access", e));
            }
            let message = pins::changed_msg(); // other windows rebuild their pane now, not only when activated
            if message != 0 { unsafe { PostMessageW(HWND_BROADCAST, message, h as usize, 0); } }
        }
        Ok(sh::MenuChoice::Custom(MENU_COPY_PATH)) => if let Err(e) = sh::clip_text(h, &path_text(std::slice::from_ref(&path))) { warn(h, &e.message()) },
        Ok(sh::MenuChoice::Custom(MENU_SHORTCUT_DESKTOP)) => shortcuts_on_desktop(h, std::slice::from_ref(&path)),
        Ok(sh::MenuChoice::Custom(MENU_TERM)) => open_term(h, &path),
        Ok(sh::MenuChoice::Custom(id)) if terminals::handle_id(h, id, &custom_terms, &path) => {},
        Ok(sh::MenuChoice::Custom(MENU_CMD)) => open_cmd(&path),
        Ok(sh::MenuChoice::Custom(MENU_PROPERTIES)) => properties(&path),
        Ok(sh::MenuChoice::EmptyBin) => recycle::empty_from_menu(h),
        Ok(_) => ui::nav_refresh(), // e.g. a drive was ejected
        Err(_) if pinned_row => unsafe {
            // The Shell may not have a menu for a disconnected folder. Its shortcut can still be removed.
            let menu = CreatePopupMenu();
            AppendMenuW(menu, MF_STRING, MENU_PIN as usize, w(pins::Action::Unpin.label()).as_ptr());
            let picked = TrackPopupMenu(menu, TPM_RETURNCMD | TPM_RIGHTBUTTON, at.x, at.y, 0, h, ptr::null());
            DestroyMenu(menu);
            if picked == MENU_PIN as i32 { edit_pin(h, &path, pins::Action::Unpin); }
        },
        _ => {}
    }
}
