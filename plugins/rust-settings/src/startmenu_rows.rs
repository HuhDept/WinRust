//! Start menu card on Personalization. Size, layout and first-letter grouping are independent choices. All
//! read the shared per-user preferences live and notify topbar after each write so an open Start menu updates at once.

use super::*;
use winrust_common::startmenu::{self, StartLayout};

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

pub(super) fn rows() -> Vec<Row> {
    vec![
        Row::Header(tr!("rust_settings.start_menu").into()),
        Row::Cycle(tr!("rust_settings.start_size").into(), size_text, Op::StartSize),
        Row::Switch(tr!("rust_settings.show_all_apps_as_a_list").into(), list_on, Op::StartList),
        Row::Switch(tr!("rust_settings.group_by_the_first_letter_of_the_name").into(), group_on, Op::StartGroups),
    ]
}

pub(super) fn toggle(op: Op, hwnd: HWND) {
    let mut p = startmenu::load();
    match op {
        Op::StartList => p.toggle_list(),
        Op::StartGroups => p.toggle_group(),
        Op::StartSize => p.cycle_size(),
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
    fn sizing_is_a_separate_control_in_the_start_card() {
        assert!(rows().iter().any(|r| matches!(r, Row::Cycle(_, _, Op::StartSize))));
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
