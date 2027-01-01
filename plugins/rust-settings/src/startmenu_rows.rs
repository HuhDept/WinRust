//! Start menu card on Personalization. Size, layout and first-letter grouping are independent choices. All
//! read the shared per-user preferences live and notify topbar after each write so an open Start menu updates at once.

use super::*;
use winrust_common::startmenu::{self, StartLayout};
use winrust_common::style::{bar_style, Style};

pub(super) fn list_on() -> Option<bool> { Some(startmenu::load().layout == StartLayout::List) }

/// Grouping is independent of layout: in a grid it adds letter headings and starts each group on a new tile row.
pub(super) fn group_on() -> Option<bool> { Some(startmenu::load().group_by_initial) }

fn size_text() -> String {
    use startmenu::StartSize;
    match startmenu::load().size {
        StartSize::Default => tr!("rust_settings.start_size_default").into(),
        StartSize::FitPins => tr!("rust_settings.start_fit_six").into(),
        StartSize::WidePins => tr!("rust_settings.start_fit_eight").into(),
    }
}

// The bar can use the Windows 7 Start menu independently of the desktop style.
fn supports_size(style: Style, win7_start: bool) -> bool {
    !win7_start && !style.is_win7() && style != Style::Mac
}

fn size_available() -> bool {
    supports_size(bar_style(), topbar_opts::read_opt("topbar-start-win7.txt") != 0)
}

fn set_size_row(rows: &mut Vec<Row>, show: bool) -> bool {
    match (show, rows.iter().position(|r| matches!(r, Row::Cycle(_, _, Op::StartSize)))) {
        (true, None) => {
            let Some(i) = rows.iter().position(|r| matches!(r, Row::Switch(_, _, Op::StartList))) else { return false };
            rows.insert(i, Row::Cycle(tr!("rust_settings.start_size").into(), size_text, Op::StartSize));
        }
        (false, Some(i)) => { rows.remove(i); }
        _ => return false,
    }
    true
}

pub(super) fn rows() -> Vec<Row> {
    let mut rows = vec![
        Row::Header(tr!("rust_settings.start_menu").into()),
        Row::Switch(tr!("rust_settings.show_all_apps_as_a_list").into(), list_on, Op::StartList),
        Row::Switch(tr!("rust_settings.group_by_the_first_letter_of_the_name").into(), group_on, Op::StartGroups),
    ];
    set_size_row(&mut rows, size_available());
    rows
}

/// Keep the preference intact when switching to a style with its own menu.
pub(super) fn sync() -> bool {
    let show = size_available();
    APP.with_borrow_mut(|a| {
        if !a.pages.get_mut(PERSONAL_PAGE).is_some_and(|p| set_size_row(&mut p.rows, show)) { return false; }
        a.nav_hover = None;
        if a.home || a.page != PERSONAL_PAGE { return false; }
        (a.hover, a.keyed, a.pick, a.found, a.armed) = (None, None, None, None, None);
        true
    })
}

pub(super) fn toggle(op: Op, hwnd: HWND) {
    let mut p = startmenu::load();
    match op {
        Op::StartList => p.toggle_list(),
        Op::StartGroups => p.toggle_group(),
        Op::StartSize if size_available() => p.cycle_size(),
        _ => return,
    }
    let saved = startmenu::save(p);
    if saved {
        startmenu::broadcast();
        // Our own displayed switches are read live from the file.
        unsafe { InvalidateRect(hwnd, std::ptr::null(), 0) };
    } else {
        crate::note(tr!("rust_settings.could_not_save_the_start_menu_settings").to_string());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sizing_follows_the_active_start_layout() {
        assert!(supports_size(Style::Normal, false));
        assert!(!supports_size(Style::Normal, true));
        for style in [Style::Win7, Style::Win7Dark, Style::Mac] {
            assert!(!supports_size(style, false));
        }
        let mut card = rows();
        set_size_row(&mut card, false);
        assert!(matches!(card.as_slice(), [Row::Header(_), Row::Switch(_, _, Op::StartList), Row::Switch(_, _, Op::StartGroups)]));
        assert!(set_size_row(&mut card, true));
        assert!(!set_size_row(&mut card, true));
        assert!(matches!(card[1], Row::Cycle(_, _, Op::StartSize)));
        assert!(set_size_row(&mut card, false));
        assert!(!set_size_row(&mut card, false));
    }

    #[test]
    fn grouping_toggles_in_grid_without_changing_layout() {
        let mut p = winrust_common::startmenu::StartPrefs { layout: StartLayout::Grid, group_by_initial: true, ..Default::default() };
        p.toggle_group();
        assert!(!p.group_by_initial);
        assert_eq!(p.layout, StartLayout::Grid);
        p.toggle_group();
        assert!(p.group_by_initial);
        assert_eq!(p.layout, StartLayout::Grid);
        p.toggle_list();
        assert_eq!(p.layout, StartLayout::List);
        assert!(p.group_by_initial, "switching layout preserves the saved grouping choice");
    }
}
