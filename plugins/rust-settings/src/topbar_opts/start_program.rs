//! The program that Start and the Win key open (#1737), the same choice as in the bar's own settings.

use crate::*;
use std::path::Path;
use winrust_common::start_program as program;

fn chosen_in(appdata: &Path) -> Option<(String, String)> {
    std::fs::read_to_string(appdata.join(program::FILE)).ok().and_then(|s| program::parse(&s))
}

pub(super) fn choices() -> (Vec<String>, Option<usize>) {
    let other = super::appdata_dir().is_some_and(|d| chosen_in(&d).is_some());
    (vec![tr!("rust_settings.winrust_s_start").into(), tr!("rust_settings.another_program").into()], Some(other as usize))
}

/// The choice, with the chosen program under it.
pub(super) fn row() -> Row {
    let row = super::sections::ch::<43>(tr!("rust_settings.start_and_the_win_key_open"));
    match super::appdata_dir().and_then(|d| chosen_in(&d)) {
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_picked_program_is_kept_and_our_start_forgets_it() {
        let dir = std::env::temp_dir().join(format!("wr_rs_start_program_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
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
}
