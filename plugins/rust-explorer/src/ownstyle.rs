//! rust-explorer: the file manager's own theme (#1426), "Theme" in the View menu. As the bar unless chosen otherwise.

use super::*;
use winrust_common::style::{self, ALL, OwnStyle};

/// Menu ids: `FIRST` as the bar, then as Windows' apps, then the styles.
pub(super) const FIRST: usize = 250;
pub(super) const LAST: usize = FIRST + 1 + ALL.len();

/// The choice, for every window of this user; no file = as the bar.
fn file() -> PathBuf { icons_marker().with_file_name("folder-style.txt") }
fn saved() -> OwnStyle { OwnStyle::parse(&fs::read_to_string(file()).unwrap_or_default()) }

/// Takes the saved choice: at the start, and when a window (this one too) broadcasts a new look.
pub(super) fn load() { style::set_own_style(saved()); }

fn choice(id: usize) -> OwnStyle {
    match id.checked_sub(FIRST) {
        Some(1) => OwnStyle::Windows,
        Some(i @ 2..) => ALL.get(i - 2).map_or(OwnStyle::Bar, |&s| OwnStyle::Fixed(s)),
        _ => OwnStyle::Bar,
    }
}

/// Adds the "Theme" submenu to menu `m`, the choice in use ticked.
pub(super) unsafe fn append(m: HMENU) {
    let now = saved();
    unsafe {
        let sub = CreatePopupMenu();
        for id in FIRST..=LAST {
            let label = match choice(id) {
                OwnStyle::Bar => tr!("rust_explorer.same_as_the_bar"),
                OwnStyle::Windows => tr!("rust_explorer.like_windows_apps_light_or_dark"),
                OwnStyle::Fixed(s) => s.title(),
            };
            if id == FIRST + 2 { menu::sep(sub); }
            menu::item(sub, id, "", label, choice(id) == now);
        }
        menu::submenu(m, "\u{E790}", tr!("rust_explorer.theme"), sub);
    }
}

/// The theme picked as menu id `id`: saved, then every window takes it on the broadcast.
pub(super) fn pick(h: HWND, id: usize) {
    let (f, own) = (file(), choice(id));
    if let Some(d) = f.parent() { let _ = fs::create_dir_all(d); }
    match style::write_atomic_bytes(&f, own.name().as_bytes()) {
        Ok(()) => style::broadcast(),
        Err(e) => warn(h, &e.to_string()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_choice_has_one_menu_id() {
        let all: Vec<OwnStyle> = (FIRST..=LAST).map(choice).collect();
        assert_eq!(all[..2], [OwnStyle::Bar, OwnStyle::Windows]);
        assert_eq!(all[2..], ALL.map(OwnStyle::Fixed));
        assert_eq!((choice(FIRST - 1), choice(LAST + 1)), (OwnStyle::Bar, OwnStyle::Bar));
    }
}
