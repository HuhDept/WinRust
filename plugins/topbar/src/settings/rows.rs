//! Bar settings: section row dispatch and policy lock banner.

use super::*;

pub(super) unsafe fn rows(s: usize) -> Vec<Row> {
    let mut v = match s {
        0 => rows_look::theme_rows(),
        1 => rows_look::saved_looks_rows(),
        2 => rows_bar::position_rows(),
        3 => rows_bar::buttons_rows(),
        4 => rows_extra::windows_rows(),
        5 => rows_extra::island_rows(),
        6 => shot_rows(),
        7 => rows_extra::language_rows(),
        9 => rows_extra::barmenu_rows(),
        10 => clock_format::rows(),
        about::SECTION => about::rows(),
        _ => rows_extra::reset_rows(),
    };
    if s == 8 { v.splice(..0, snapshot::rows()); }
    if bar_settings_locked() && s != 7 && s != about::SECTION {
        v.insert(0, Row::new(tr!("topbar.bar_settings_are_locked_by_policy_nosett"), Kind::Note, |_| {}));
    }
    v
}

/// Start menu power/session button visibility switches (backed by the `Opt::HideStartPower` bitmask).
pub(super) fn start_power_rows() -> Vec<Row> {
    let mask = crate::opt(Opt::HideStartPower);
    let mut v = vec![head(tr!("topbar.start_menu_power_buttons"))];
    for &id in crate::fly::base_power_order() {
        let (_, label) = crate::fly::power_face(id);
        v.push(toggle(label, crate::start_power_shown(mask, id), move || {
            let next = crate::toggle_power_bit(crate::opt(Opt::HideStartPower), id);
            crate::set_opt(Opt::HideStartPower, next);
            crate::fly::preview_start_settings();
            unsafe { relook(false) };
        }));
    }
    v
}

pub(super) unsafe fn start_logo_row() -> Row {
    let logos = [
        (0u32, tr!("topbar.follow_theme").to_string()),
        (1, tr!("topbar.windows_10").to_string()),
        (2, tr!("topbar.windows_11").to_string()),
        (3, tr!("topbar.custom_2").to_string()),
    ];
    let cur = crate::paint::StartLogoStyle::from_opt(crate::opt(Opt::StartLogo)) as u32;
    choice(
        tr!("topbar.start_button_logo"),
        &logos,
        cur,
        |v| {
            if v == crate::paint::StartLogoStyle::Custom as u32 {
                let label = tr!("topbar.images");
                let filter = format!("{label}\0*.ico;*.png;*.bmp;*.jpg;*.jpeg;*.gif\0");
                let Some(picked) = dialogs::pick_file(WIN.get(), false, &filter, "png", "") else { return; };
                if crate::paint::start_icon::install_from(std::path::Path::new(&picked)).is_none() {
                    return;
                }
            }
            crate::set_opt(Opt::StartLogo, v);
            second::invalidate();
            relook(false);
        },
    )
}

/// The never-combine switch as a three-way choice: off (one icon-only button per app), a titled button per
/// window, or an icon-only button per window. The file keeps 0/1/2, 1 being what the old toggle wrote.
pub(super) unsafe fn combine_row() -> Row {
    choice(tr!("topbar.never_combine_taskbar_buttons"), &[
        (0u32, tr!("topbar.off_combine").to_string()),
        (1u32, tr!("topbar.titles").to_string()),
        (2u32, tr!("topbar.icons").to_string()),
    ], crate::button_mode() as u32, |v| {
        crate::set_opt(Opt::NeverCombine, v);
        refresh_buttons();
        second::invalidate();
        relook(true);
    }).hint(tr!("topbar.off_the_windows_of_one_app_share_one_ico"))
}
