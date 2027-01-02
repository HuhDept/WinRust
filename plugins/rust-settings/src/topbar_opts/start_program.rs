//! The program that Start and the Win key open (#1737), and what the Win key opens on its own: the same choices as in the
//! bar's own settings.

use crate::*;
use std::path::Path;
use winrust_common::{start_program as program, startmenu::{self, WIN_KEY_FILE, WIN_PROGRAM_FILE, WinKey}};

fn chosen_in(appdata: &Path, file: &str) -> Option<(String, String)> {
    std::fs::read_to_string(appdata.join(file)).ok().and_then(|s| program::parse(&s))
}

pub(super) fn choices() -> (Vec<String>, Option<usize>) {
    let other = super::appdata_dir().is_some_and(|d| chosen_in(&d, program::FILE).is_some());
    (vec![tr!("rust_settings.winrust_s_start").into(), tr!("rust_settings.another_program").into()], Some(other as usize))
}

/// The choice, with the chosen program under it.
pub(super) fn row() -> Row {
    let row = super::sections::ch::<43>(tr!("rust_settings.start_and_the_win_key_open"));
    match super::appdata_dir().and_then(|d| chosen_in(&d, program::FILE)) {
        Some((exe, args)) => Row::Hint(Box::new(row), format!("{exe} {args}").trim_end().into()),
        None => row,
    }
}

/// `exe` None = WinRust's own Start.
fn set_in(appdata: &Path, exe: Option<&str>) {
    let file = appdata.join(program::FILE);
    let _ = match exe {
        Some(exe) => std::fs::write(file, program::line_for(exe)),
        None => std::fs::remove_file(file),
    };
}

pub(super) fn choose(owner: HWND, i: usize) {
    let Some(dir) = super::appdata_dir() else { return };
    if i == 0 {
        set_in(&dir, None);
    } else {
        let Some(exe) = sys::pick_file(owner, "*.exe\0*.exe") else { return };
        set_in(&dir, Some(&exe));
    }
    super::reload_topbar(0);
}

pub(super) fn win_key_choices() -> (Vec<String>, Option<usize>) {
    (WinKey::ALL.map(|k| k.label().to_string()).into(), Some(win_key() as usize))
}

fn win_key() -> WinKey { WinKey::from_opt(super::read_opt(WIN_KEY_FILE)) }

/// What the Win key opens on its own, with the chosen program under it.
pub(super) fn win_key_row() -> Row {
    let program = super::appdata_dir().filter(|_| win_key() == WinKey::Program).and_then(|d| chosen_in(&d, WIN_PROGRAM_FILE));
    let hint = program.map_or_else(|| startmenu::win_key_hint().to_string(), |(exe, args)| format!("{exe} {args}").trim_end().into());
    Row::Hint(Box::new(super::sections::ch::<46>(startmenu::win_key_label())), hint)
}

pub(super) fn choose_win_key(owner: HWND, i: usize) {
    if i == WinKey::Program as usize {
        let (Some(dir), Some(exe)) = (super::appdata_dir(), sys::pick_file(owner, "*.exe\0*.exe")) else { return };
        if std::fs::write(dir.join(WIN_PROGRAM_FILE), program::line_for(&exe)).is_err() { return; }
    }
    super::write_opt(WIN_KEY_FILE, i as u32, 0);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picked_program_is_kept_and_our_start_forgets_it() {
        let dir = std::env::temp_dir().join(format!("wr_rs_start_program_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let chosen_in = |dir: &Path| chosen_in(dir, program::FILE);
        assert_eq!(chosen_in(&dir), None);
        set_in(&dir, Some(r"C:\Program Files\Open-Shell\StartMenu.exe"));
        assert_eq!(chosen_in(&dir), Some((r"C:\Program Files\Open-Shell\StartMenu.exe".into(), "-toggle".into())));
        set_in(&dir, None);
        assert_eq!(chosen_in(&dir), None);
        assert!(!dir.join(program::FILE).exists());
        std::fs::remove_dir_all(&dir).unwrap();
    }

    #[test]
    fn the_choice_is_on_the_buttons_page() {
        let rows = super::super::sections::rows_for(super::super::cards::TopbarView::Buttons);
        let is = |r: &Row| matches!(r, Row::Cycle(label, _, Op::BarOpt(43)) if label == tr!("rust_settings.start_and_the_win_key_open"));
        assert!(rows.iter().any(|r| match r { Row::Hint(inner, _) => is(inner), r => is(r) }));
        assert_eq!(super::super::choices(43).0.len(), 2);
    }

    #[test]
    fn the_win_key_has_its_choice_under_the_one_of_start() {
        let rows = super::super::sections::rows_for(super::super::cards::TopbarView::Buttons);
        let place = |id: u8| rows.iter().position(|r| {
            let inner = if let Row::Hint(inner, _) = r { inner } else { r };
            matches!(inner, Row::Cycle(_, _, Op::BarOpt(n)) if *n == id)
        });
        assert_eq!(place(46).unwrap(), place(43).unwrap() + 1);
        assert_eq!(super::super::choices(46).0, WinKey::ALL.map(WinKey::label));
    }
}
