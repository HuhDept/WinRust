//! File-manager switches shared with rust-explorer through `%APPDATA%\rust-explorer\*` markers.
//! Windows' `HideFileExt` is only read by rust-explorer, never changed here.

use super::*;
use std::path::{Path, PathBuf};

const DIR: &str = "rust-explorer";
const EXT_SHOW: &str = "ext-show";
const EXT_HIDE: &str = "ext-hide";
const PERMANENT_DEFAULT_NO: &str = "permanent-delete-default-no";
const SHIFT_SKIP_CONFIRM: &str = "shift-delete-no-confirm";
const DELETE_PERMANENTLY: &str = "delete-permanently";
const NO_EMPTY_CLICK_UP: &str = "no-empty-click-up";
const FULL_MENU_MARKER: &str = "full-menu";

pub(crate) const DEFAULT_YES: u8 = 0;
pub(crate) const SHIFT_NO_CONFIRM: u8 = 1;
pub(crate) const DELETE_PERM: u8 = 2;
pub(crate) const EMPTY_CLICK_UP: u8 = 3;
pub(crate) const FULL_MENU: u8 = 4;

fn marker_dir() -> Option<PathBuf> { std::env::var_os("APPDATA").map(|d| PathBuf::from(d).join(DIR)) }

/// Pure: which extension mode the two markers stand for (0 follow Windows, 1 always show, 2 always hide).
pub(crate) fn ext_choice_in(dir: &Path) -> usize {
    match (dir.join(EXT_SHOW).exists(), dir.join(EXT_HIDE).exists()) {
        (true, _) => 1,
        (_, true) => 2,
        _ => 0,
    }
}

fn set_in(dir: &Path, name: &str, on: bool) {
    let f = dir.join(name);
    let _ = if on {
        std::fs::create_dir_all(dir).and_then(|_| std::fs::write(f, "1"))
    } else if f.exists() {
        std::fs::remove_file(f)
    } else {
        Ok(())
    };
}

pub(crate) fn set_ext_choice_in(dir: &Path, i: usize) {
    set_in(dir, EXT_SHOW, i == 1);
    set_in(dir, EXT_HIDE, i == 2);
}

/// Pure: the state of one file-manager switch in `dir`, or None for an unknown id.
pub(crate) fn flag_in(dir: &Path, id: u8) -> Option<bool> {
    match id {
        DEFAULT_YES => Some(!dir.join(PERMANENT_DEFAULT_NO).exists()),
        SHIFT_NO_CONFIRM => Some(dir.join(SHIFT_SKIP_CONFIRM).exists()),
        DELETE_PERM => Some(dir.join(DELETE_PERMANENTLY).exists()),
        EMPTY_CLICK_UP => Some(!dir.join(NO_EMPTY_CLICK_UP).exists()),
        FULL_MENU => Some(dir.join(FULL_MENU_MARKER).exists()),
        _ => None,
    }
}

pub(crate) fn toggle_in(dir: &Path, id: u8) {
    let name = match id {
        DEFAULT_YES => PERMANENT_DEFAULT_NO,
        SHIFT_NO_CONFIRM => SHIFT_SKIP_CONFIRM,
        DELETE_PERM => DELETE_PERMANENTLY,
        EMPTY_CLICK_UP => NO_EMPTY_CLICK_UP,
        FULL_MENU => FULL_MENU_MARKER,
        _ => return,
    };
    let on = flag_in(dir, id).unwrap_or(false);
    // inverted markers (#4160, #5500): absent = default on, present = off
    set_in(dir, name, if matches!(id, DEFAULT_YES | EMPTY_CLICK_UP) { on } else { !on });
}

/// Tells running rust-explorer windows to re-read their options and redraw their labels.
fn broadcast() {
    static SHELL_STATE: [u16; 11] = [
        b'S' as u16, b'h' as u16, b'e' as u16, b'l' as u16, b'l' as u16,
        b'S' as u16, b't' as u16, b'a' as u16, b't' as u16, b'e' as u16, 0,
    ];
    unsafe { SendNotifyMessageW(HWND_BROADCAST, WM_SETTINGCHANGE, 0, SHELL_STATE.as_ptr() as LPARAM); }
}

pub(crate) fn flag(id: u8) -> Option<bool> { marker_dir().and_then(|d| flag_in(&d, id)) }

pub(crate) fn toggle(id: u8) {
    if let Some(d) = marker_dir() {
        toggle_in(&d, id);
        broadcast();
    }
}

pub(crate) fn extension_choices() -> (Vec<String>, Option<usize>) {
    (vec![
        tr!("rust_settings.follow_windows").into(),
        tr!("rust_settings.always_show").into(),
        tr!("rust_settings.always_hide").into(),
    ], Some(marker_dir().map_or(0, |d| ext_choice_in(&d))))
}

pub(crate) fn extension_text() -> String {
    let (list, cur) = extension_choices();
    cur.and_then(|i| list.get(i).cloned()).unwrap_or_default()
}

pub(crate) fn choose_extension(i: usize) {
    if i > 2 { return; }
    if let Some(d) = marker_dir() {
        set_ext_choice_in(&d, i);
        broadcast();
    }
}

pub(crate) fn rows() -> Vec<Row> {
    vec![
        Row::Header(tr!("rust_settings.file_manager").into()),
        Row::Cycle(tr!("rust_settings.file_name_extensions").into(), extension_text, Op::ExplorerOpt(0)),
        Row::Switch(tr!("rust_settings.double_click_empty_space_goes_up").into(), || flag(EMPTY_CLICK_UP), Op::ExplorerFlag(EMPTY_CLICK_UP)),
        Row::Header(tr!("rust_settings.deletion").into()),
        Row::Switch(tr!("rust_settings.default_shift_delete_to_yes").into(), || flag(DEFAULT_YES), Op::ExplorerFlag(DEFAULT_YES)),
        Row::Switch(tr!("rust_settings.shift_delete_skips_confirmation").into(), || flag(SHIFT_NO_CONFIRM), Op::ExplorerFlag(SHIFT_NO_CONFIRM)),
        Row::Switch(tr!("rust_settings.delete_permanently_deletes").into(), || flag(DELETE_PERM), Op::ExplorerFlag(DELETE_PERM)),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn extension_mode_markers_round_trip_and_override_each_other() {
        let dir = std::env::temp_dir().join(format!("wr_ext_mode_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(ext_choice_in(&dir), 0); // absent = follow Windows
        for (i, markers) in [(1, (true, false)), (2, (false, true)), (0, (false, false))] {
            set_ext_choice_in(&dir, i);
            assert_eq!(ext_choice_in(&dir), i);
            assert_eq!((dir.join(EXT_SHOW).exists(), dir.join(EXT_HIDE).exists()), markers);
        }
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn explorer_switches_default_safe_and_sync_with_markers() {
        let dir = std::env::temp_dir().join(format!("wr_explorer_del_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(flag_in(&dir, DEFAULT_YES), Some(true)); // #4160 default
        assert_eq!(flag_in(&dir, EMPTY_CLICK_UP), Some(true)); // #5500 default
        assert_eq!(flag_in(&dir, SHIFT_NO_CONFIRM), Some(false));
        assert_eq!(flag_in(&dir, DELETE_PERM), Some(false));
        assert_eq!(flag_in(&dir, 99), None);
        toggle_in(&dir, DEFAULT_YES);
        toggle_in(&dir, EMPTY_CLICK_UP);
        assert_eq!(flag_in(&dir, DEFAULT_YES), Some(false));
        assert!(dir.join(PERMANENT_DEFAULT_NO).exists());
        assert_eq!(flag_in(&dir, EMPTY_CLICK_UP), Some(false));
        assert!(dir.join(NO_EMPTY_CLICK_UP).exists());
        toggle_in(&dir, SHIFT_NO_CONFIRM);
        toggle_in(&dir, DELETE_PERM);
        assert_eq!(flag_in(&dir, SHIFT_NO_CONFIRM), Some(true));
        assert_eq!(flag_in(&dir, DELETE_PERM), Some(true));
        toggle_in(&dir, DEFAULT_YES);
        toggle_in(&dir, EMPTY_CLICK_UP);
        toggle_in(&dir, SHIFT_NO_CONFIRM);
        toggle_in(&dir, DELETE_PERM);
        assert_eq!(flag_in(&dir, DEFAULT_YES), Some(true));
        assert!(!dir.join(PERMANENT_DEFAULT_NO).exists());
        assert_eq!(flag_in(&dir, EMPTY_CLICK_UP), Some(true));
        assert!(!dir.join(NO_EMPTY_CLICK_UP).exists());
        assert_eq!(flag_in(&dir, SHIFT_NO_CONFIRM), Some(false));
        assert_eq!(flag_in(&dir, DELETE_PERM), Some(false));
        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn rows_offer_extension_choice_and_all_four_explorer_switches() {
        let r = rows();
        assert!(r.iter().any(|row| matches!(row, Row::Cycle(_, _, Op::ExplorerOpt(0)))));
        for id in [EMPTY_CLICK_UP, DEFAULT_YES, SHIFT_NO_CONFIRM, DELETE_PERM] {
            assert!(r.iter().any(|row| matches!(row, Row::Switch(_, _, Op::ExplorerFlag(x)) if *x == id)));
        }
        assert_eq!(extension_choices().0.len(), 3);
    }
}
