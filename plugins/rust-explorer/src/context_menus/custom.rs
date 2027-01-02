//! Customizable quick context menu builder and custom-entry launcher (`%APPDATA%\WinRust\context-menu.txt`).

use super::*;
use std::process::Command;
use winrust_common::contextmenu as cm;

pub(crate) const MENU_CUSTOM_CTX_BASE: u32 = 0x9400;
pub(crate) const MENU_CUSTOM_CTX_MAX: u32 = 0x94FF;
const _: () = assert!(MENU_CUSTOM_CTX_MAX < crate::MENU_HOIST_BASE); // hoisted WinRAR / 7-Zip rows start after these
const _: () = assert!(crate::MENU_HOIST_MAX < send_to::MENU_SENDTO_BASE); // and end before Send to ids

#[derive(Clone, Debug)]
pub(crate) struct CustomChoice {
    pub id: u32,
    pub item: cm::CustomItem,
}

pub(crate) fn is_custom_id(id: u32) -> bool {
    (MENU_CUSTOM_CTX_BASE..=MENU_CUSTOM_CTX_MAX).contains(&id)
}

/// Resolves bare executable names against System32, Windows, and PATH so `current_dir(work_dir)`
/// cannot hijack execution with a same-named binary inside an untrusted folder (such as Downloads).
fn resolve_exe(exe: &str) -> PathBuf {
    if exe.contains('\\') || exe.contains('/') || exe.contains(':') {
        return PathBuf::from(exe);
    }
    let mut dirs = Vec::new();
    if let Some(root) = std::env::var_os("SystemRoot") {
        let root = PathBuf::from(root);
        dirs.push(root.join("System32"));
        dirs.push(root);
    }
    if let Some(path) = std::env::var_os("PATH") {
        dirs.extend(std::env::split_paths(&path).filter(|d| !d.as_os_str().is_empty() && d != Path::new(".")));
    }
    let has_ext = Path::new(exe).extension().is_some();
    for dir in dirs {
        let cand = dir.join(exe);
        if cand.is_file() { return cand; }
        if !has_ext {
            let cand_exe = dir.join(format!("{exe}.exe"));
            if cand_exe.is_file() { return cand_exe; }
        }
    }
    PathBuf::from(exe)
}

/// Runs a user-defined context menu entry against the selected paths without shell interpolation.
pub(crate) fn execute(h: HWND, id: u32, choices: &[CustomChoice], paths: &[PathBuf], fallback_dir: &Path) {
    let Some(choice) = choices.iter().find(|c| c.id == id) else { return };
    let per_item = choice.item.args.trim().is_empty()
        || choice.item.args.contains("{path}")
        || choice.item.args.contains("{name}")
        || (choice.item.args.contains("{dir}") && paths.iter().any(|p| p.is_dir()));
    let targets: &[PathBuf] = if per_item { &paths[..paths.len().min(MOST)] } else { &paths[..paths.len().min(1)] };
    let exe = resolve_exe(&choice.item.exe);
    for p in targets {
        let work_dir = if p.is_dir() { p.as_path() } else { p.parent().unwrap_or(fallback_dir) };
        let path_s = p.to_string_lossy();
        let dir_s = work_dir.to_string_lossy();
        let name_s = p.file_name().map(|n| n.to_string_lossy()).unwrap_or_default();
        let args = cm::expand_args(&choice.item.args, &path_s, &dir_s, &name_s);
        let mut cmd = Command::new(&exe);
        cmd.args(&args).current_dir(work_dir);
        if let Err(e) = cmd.spawn() {
            warn(h, &e.to_string());
            break;
        }
    }
}

/// Copies the WinRAR / 7-Zip rows lifted from the shell menu into the quick menu and fills `map` with
/// `(quick-menu id, shell command id)`. `next` never leaves the hoist id window.
fn add_hoisted(m: HMENU, rows: &[sh::HoistRow], map: &mut Vec<(u32, i32)>) {
    unsafe {
        let mut next = MENU_HOIST_BASE;
        for row in rows {
            if next > MENU_HOIST_MAX { break; } // the window holds MAX_ROWS ids; the rest are dropped
            if row.children.is_empty() {
                menu::item(m, next as usize, "\u{E8B7}", &row.label, false);
                map.push((next, row.shell_id));
                next += 1;
            } else {
                // a cascaded brand submenu keeps its shape inside the short menu
                let sub = CreatePopupMenu();
                if !sub.is_null() {
                    for child in &row.children {
                        if next > MENU_HOIST_MAX { break; }
                        menu::item(sub, next as usize, "\u{E8B7}", &child.label, false);
                        map.push((next, child.shell_id));
                        next += 1;
                    }
                    menu::submenu(m, "\u{E8B7}", &row.label, sub);
                }
            }
        }
    }
}

/// Builds and tracks WinRust's quick right-click menu in the user's configured order and layout options.
/// `rows` = the WinRAR / 7-Zip rows the hoist worker lifted from the shell menu, shown in the main section
/// after Zip when Zip is there, otherwise at the end of the main section. "Show more options" stays
/// available so the native Shell menu is reachable.
pub(super) fn run_quick_menu(
    h: HWND,
    paths: &[PathBuf],
    extra: &[(u32, &str)],
    shortcut: bool,
    rows: &[sh::HoistRow],
    at: Option<POINT>,
) -> (u32, Vec<share::ShareEntry>, Vec<goto::GotoEntry>, Vec<CustomChoice>, Vec<send_to::SendToEntry>, sh::QuickExtensions, Vec<(u32, i32)>) {
    let cfg = cm::load_config();
    let entries = &cfg.entries;
    let single = paths.len() == 1;
    let has_file = paths.iter().any(|p| p.is_file());
    let has_dir = paths.iter().any(|p| p.is_dir());
    let can_open = paths.len() <= MOST || paths.iter().all(|p| p.is_file());
    let link_tgt = if single { link_target(&paths[0]) } else { None };
    let (can_runas, can_edit, can_ps_run) = match paths {
        [p] if p.is_file() => {
            let (run, edit) = script_verbs(p);
            let run = run || link_tgt.as_deref().is_some_and(|t| t.is_file() && script_verbs(t).0);
            let ps = p.extension().is_some_and(|e| e.eq_ignore_ascii_case("ps1"));
            (run, edit, ps)
        }
        _ => (false, false, false),
    };
    let has_id = |id: u32| extra.iter().any(|e| e.0 == id);
    let has_wallpaper = has_id(MENU_WALLPAPER)
        || (0..WALLPAPER_SCREENS as u32).any(|i| has_id(MENU_WALLPAPER_SCREEN + i));
    let has_location = has_id(MENU_LOCATION) || has_id(MENU_LOCATION_WIN);
    let has_terminal = has_id(MENU_TERM) || has_id(MENU_CMD)
        || extra.iter().any(|&(id, _)| terminals::is_custom_term_id(id));
    let can_print = can_print_paths(paths);
    let can_rotate = !paths.is_empty() && paths.iter().all(|p| image_rotate::is_rotatable_image(p));
    let can_paste = single && has_dir && sh::can_paste();

    let applicable = |e: &cm::Entry| match e {
        cm::Entry::Sep => false,
        cm::Entry::More => true,
        cm::Entry::Custom(c) => c.scope.matches(has_file, has_dir),
        cm::Entry::Builtin(item) => match item {
            cm::Item::Open => can_open,
            cm::Item::RunAs => can_runas,
            cm::Item::Edit => can_edit,
            cm::Item::RunPs => can_ps_run,
            cm::Item::OpenTab => has_id(MENU_OPEN_TAB),
            cm::Item::OpenWith => single && paths[0].is_file(),
            cm::Item::Eject => has_id(MENU_EJECT),
            cm::Item::Wallpaper => has_wallpaper,
            cm::Item::Print => can_print,
            cm::Item::RotateLeft | cm::Item::RotateRight => can_rotate,
            cm::Item::Location => has_location,
            cm::Item::Paste => can_paste,
            cm::Item::SendTo => !paths.is_empty(),
            cm::Item::Cut | cm::Item::Copy | cm::Item::CopyPath | cm::Item::Share | cm::Item::Goto | cm::Item::Delete | cm::Item::Properties => true,
            cm::Item::Shortcut | cm::Item::SendToDesktop => shortcut,
            cm::Item::Rename => has_id(MENU_RENAME),
            cm::Item::Extract => has_id(MENU_EXTRACT),
            cm::Item::Zip => has_id(MENU_ZIP),
            cm::Item::Terminal => has_terminal,
            cm::Item::Code => has_id(MENU_CODE),
            cm::Item::Pin => has_id(MENU_PIN),
            cm::Item::StartPin => has_id(MENU_START_PIN),
            cm::Item::Label => has_id(MENU_LABEL),
            cm::Item::CalcSize => has_id(MENU_CALC_SIZE),
            cm::Item::Checksum => has_id(MENU_CHECKSUM),
        },
    };

    let visible = cm::shown(entries, applicable);
    let (mut main_vis, mut more_vis) = (Vec::new(), Vec::new());
    let mut in_more = false;
    for (idx, sep) in visible {
        if matches!(entries[idx], cm::Entry::More) {
            in_more = true;
        } else if in_more {
            more_vis.push((idx, sep));
        } else {
            main_vis.push((idx, sep));
        }
    }
    let mut pinned_props = false;
    if cfg.properties_bottom {
        for list in [&mut main_vis, &mut more_vis] {
            if let Some(pos) = list.iter().position(|&(idx, _)| matches!(entries[idx], cm::Entry::Builtin(cm::Item::Properties))) {
                let (_, had_sep) = list.remove(pos);
                if had_sep && let Some(next) = list.get_mut(pos) { next.1 = true; }
                pinned_props = true;
                break;
            }
        }
    }
    let mut share_entries = Vec::new();
    let mut goto_entries = Vec::new();
    let mut custom_choices = Vec::new();
    let mut next_custom_id = MENU_CUSTOM_CTX_BASE;
    let mut spots = Vec::new();
    let mut send_to_entries: Vec<send_to::SendToEntry> = Vec::new();
    let mut hoist_map: Vec<(u32, i32)> = Vec::new();
    let mut hoist_added = false;

    unsafe {
        let m = CreatePopupMenu();
        let mut add_items = |target: HMENU, list: &[(usize, bool)], added: &mut bool| {
            let mut pending_sep = false;
            for (idx, sep_above) in list {
                if *sep_above { pending_sep = true; }
                if matches!(entries[*idx], cm::Entry::Custom(_)) && next_custom_id > MENU_CUSTOM_CTX_MAX { continue; }
                if pending_sep && *added { menu::sep(target); }
                pending_sep = false;
                *added = true;
                let add = |id: u32, glyph: &'static str, label: &str| menu::item(target, id as usize, glyph, label, false);
                let reuse = |id: u32, glyph: &'static str| {
                    if let Some(&(_, label)) = extra.iter().find(|e| e.0 == id) { add(id, glyph, label); }
                };
                match &entries[*idx] {
                    cm::Entry::Sep | cm::Entry::More => {}
                    cm::Entry::Custom(c) => {
                        add(next_custom_id, "\u{E737}", &c.label);
                        custom_choices.push(CustomChoice { id: next_custom_id, item: c.clone() });
                        next_custom_id += 1;
                    }
                    cm::Entry::Builtin(item) => match item {
                        cm::Item::Open => add(MENU_OPEN, "\u{E8E5}", open_label()),
                        cm::Item::RunAs => add(MENU_RUNAS, "\u{E7EF}", tr!("rust_explorer.run_as_administrator")),
                        cm::Item::Edit => add(MENU_EDIT, "\u{E70F}", tr!("rust_explorer.edit_2")),
                        cm::Item::RunPs => add(MENU_PS_RUN, "\u{E756}", tr!("rust_explorer.run_with_powershell")),
                        cm::Item::OpenTab => reuse(MENU_OPEN_TAB, "\u{E8A7}"),
                        cm::Item::OpenWith => add(MENU_OPEN_WITH, "\u{E7AC}", tr!("rust_explorer.open_with")),
                        cm::Item::Eject => reuse(MENU_EJECT, "\u{E898}"),
                        cm::Item::Wallpaper => {
                            reuse(MENU_WALLPAPER, "\u{E7F4}");
                            for i in 0..WALLPAPER_SCREENS as u32 { reuse(MENU_WALLPAPER_SCREEN + i, "\u{E7F4}"); }
                        }
                        cm::Item::Print => add(MENU_PRINT, "\u{E749}", cm::Item::Print.label()),
                        cm::Item::RotateLeft => add(MENU_ROTATE_LEFT, "\u{E7A7}", cm::Item::RotateLeft.label()),
                        cm::Item::RotateRight => add(MENU_ROTATE_RIGHT, "\u{E7AD}", cm::Item::RotateRight.label()),
                        cm::Item::Location => {
                            reuse(MENU_LOCATION, "\u{E838}");
                            reuse(MENU_LOCATION_WIN, "\u{E8A7}");
                        }
                        cm::Item::Cut => add(MENU_CUT, "\u{E8C6}", tr!("rust_explorer.cut")),
                        cm::Item::Copy => add(MENU_COPY, "\u{E8C8}", tr!("rust_explorer.copy_3")),
                        cm::Item::Paste => add(MENU_PASTE, "\u{E77F}", cm::Item::Paste.label()),
                        cm::Item::CopyPath => add(MENU_COPY_PATH, "\u{E71B}", copy_path_label()),
                        cm::Item::SendTo => send_to_entries = send_to::append_submenu(target, paths),
                        cm::Item::Share => share_entries = share::append_submenu(target, paths),
                        cm::Item::Goto => goto_entries = goto::append_submenu(target, paths, None),
                        cm::Item::Shortcut => add(MENU_SHORTCUT, "\u{E71B}", create_shortcut_label()),
                        cm::Item::SendToDesktop => add(MENU_SHORTCUT_DESKTOP, "\u{E71B}", send_to_desktop_label()),
                        cm::Item::Rename => reuse(MENU_RENAME, "\u{E8AC}"),
                        cm::Item::Delete => menu::item_key(target, MENU_DELETE as usize, "\u{E74D}", delete_label(), 'D'),
                        cm::Item::Extract => reuse(MENU_EXTRACT, "\u{E896}"),
                        cm::Item::Zip => {
                            reuse(MENU_ZIP, "\u{E8B7}");
                            // top-level only: when Zip lives under More actions, the archive rows
                            // still belong in the main menu, not a submenu of a submenu
                            if target == m {
                                add_hoisted(m, rows, &mut hoist_map);
                                hoist_added = true;
                            }
                        },
                        cm::Item::Terminal => {
                            reuse(if has_id(MENU_TERM) { MENU_TERM } else { MENU_CMD }, "\u{E756}");
                            for &(id, label) in extra { if terminals::is_custom_term_id(id) { add(id, "\u{E756}", label); } }
                        }
                        cm::Item::Code => reuse(MENU_CODE, "\u{E943}"),
                        cm::Item::Pin => reuse(MENU_PIN, "\u{E718}"),
                        cm::Item::StartPin => reuse(MENU_START_PIN, "\u{E718}"),
                        cm::Item::Label => spots.push(labels::append(target, &paths[0])),
                        cm::Item::CalcSize => reuse(MENU_CALC_SIZE, "\u{E9D9}"),
                        cm::Item::Checksum => reuse(MENU_CHECKSUM, "\u{E928}"),
                        cm::Item::Properties => add(MENU_PROPERTIES, "\u{E946}", properties_label()),
                    },
                }
            }
        };
        let mut added_any = false;
        add_items(m, &main_vis, &mut added_any);
        let more_sub = CreatePopupMenu();
        let mut more_added = false;
        add_items(more_sub, &more_vis, &mut more_added);
        if more_added {
            if added_any { menu::sep(m); }
            menu::submenu(m, "\u{E712}", tr!("common_lib.ctx_more_actions"), more_sub);
            added_any = true;
        } else {
            DestroyMenu(more_sub);
        }
        let choices = cm::load_extensions();
        let extensions = sh::append_quick_extensions(h, paths, &choices, m, &mut added_any);
        // Zip hidden, or configured inside More actions: keep the archive rows at the end of the
        // main section (after extra quick-menu commands, before pinned Properties and More)
        if !hoist_added && !rows.is_empty() {
            if added_any { menu::sep(m); }
            add_hoisted(m, rows, &mut hoist_map);
            added_any = true;
        }
        if pinned_props {
            if added_any { menu::sep(m); }
            menu::item(m, MENU_PROPERTIES as usize, "\u{E946}", properties_label(), false);
            added_any = true;
        }
        if cfg.show_more_options || !added_any {
            if !pinned_props && added_any { menu::sep(m); }
            menu::item(m, MENU_MORE as usize, "\u{E712}", more_label(), false);
        }
        let picked = menu::track_at(h, m, at) as u32;
        drop(spots);
        (picked, share_entries, goto_entries, custom_choices, send_to_entries, extensions, hoist_map)
    }
}
