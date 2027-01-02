//! The rows shown on Personalization only while the Caelestia style is on. They edit `caelestia.ini`.
use crate::{APP, Op, PERSONAL_PAGE, Row, note};
use winrust_common::style::{self as st, caelestia_ini};

/// The values of `mode=`, in the order of the list.
const MODES: [&str; 3] = ["auto", "light", "dark"];

fn labels() -> [&'static str; 3] {
    [
        tr!("rust_settings.auto"),
        tr!("rust_settings.light"),
        tr!("rust_settings.dark"),
    ]
}

/// Read from the file every time, so a choice shows at once.
fn current() -> usize {
    let text = caelestia_ini::path().and_then(|p| std::fs::read_to_string(p).ok()).unwrap_or_default();
    let mode = caelestia_ini::value(&text, "mode");
    MODES.iter().position(|m| Some(*m) == mode.as_deref()).unwrap_or(0)
}

fn mode_name() -> String {
    labels()[current()].into()
}

pub(crate) fn choices() -> (Vec<String>, Option<usize>) {
    (labels().map(String::from).to_vec(), Some(current()))
}

pub(crate) fn choose(i: usize) {
    // every program showing the style sees the file change and recolors; the bar switches Windows too
    if MODES.get(i).is_some_and(|m| caelestia_ini::try_set("mode", m).is_err()) {
        note(tr!("rust_settings.could_not_save_caelestia_ini").into());
    }
}

fn row() -> Row {
    Row::Hint(
        Box::new(Row::Cycle(tr!("rust_settings.dynamic_color_scheme").into(), mode_name, Op::CaelestiaMode)),
        tr!("rust_settings.auto_follows_the_wallpaper_with_the_bar").into(),
    )
}

fn ours(r: &Row) -> bool {
    matches!(r, Row::Hint(inner, _) if matches!(inner.as_ref(), Row::Cycle(_, _, Op::CaelestiaMode)))
}

/// Adds or removes the row to match the style, right after the appearance rows.
fn set(rows: &mut Vec<Row>, on: bool) -> bool {
    let at = rows.iter().position(ours);
    match (on, at) {
        (true, None) => {
            let after = rows.iter().position(|r| matches!(r, Row::Slider(_, crate::Dial::Surface(super::levels::Level::Adaptation), _)));
            let Some(after) = after else { return false };
            rows.insert(after + 1, row());
        }
        (false, Some(i)) => {
            rows.remove(i);
        }
        _ => return false,
    }
    true
}

/// For a page being built.
pub(crate) fn sync_rows(rows: &mut Vec<Row>) {
    set(rows, st::caelestia());
}

/// Brings the page up to date. `true` = rows were added or removed.
pub(crate) fn sync() -> bool {
    let on = st::caelestia();
    APP.with_borrow_mut(|a| {
        if !a.pages.get_mut(PERSONAL_PAGE).is_some_and(|p| set(&mut p.rows, on)) { return false; }
        if a.home || a.page != PERSONAL_PAGE { return false; }
        // the rows below have moved
        (a.hover, a.keyed, a.pick, a.found, a.armed) = (None, None, None, None, None);
        true
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_row_is_added_once_and_removed() {
        let mut rows = super::super::appearance_rows();
        let len = rows.len();
        assert!(set(&mut rows, true));
        assert!(!set(&mut rows, true));
        assert_eq!(rows.len(), len + 1);
        assert!(set(&mut rows, false));
        assert_eq!(rows.len(), len);
    }
}
