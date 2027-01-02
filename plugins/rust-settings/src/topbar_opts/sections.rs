//! Topbar page sections and dropdown choice tables (`Op::BarOpt(id)`).

use super::{ClockFormat, appdata_dir, clock_format, flag_fn, island_rest, read_opt, reload_topbar, sections_more, set_clock_format, write_opt, write_opt_in};
use crate::*;

pub(super) fn sw<const ID: u8>(label: &str) -> Row { Row::Switch(label.into(), flag_fn::<ID>, Op::BarFlag(ID)) }
pub(super) fn sw_h<const ID: u8>(label: &str, hint: &str) -> Row { Row::Hint(Box::new(sw::<ID>(label)), hint.into()) }
pub(super) fn ch<const ID: u8>(label: &str) -> Row { Row::Cycle(label.into(), super::choice_value::<ID>, Op::BarOpt(ID)) }
pub(super) fn ch_h<const ID: u8>(label: &str, hint: &str) -> Row { Row::Hint(Box::new(ch::<ID>(label)), hint.into()) }
pub(super) fn preview_pair(v: &mut Vec<Row>, kind: u8) { v.push(Row::BarPreview(kind, 0)); v.push(Row::BarPreview(kind, 1)); }

fn delay_names() -> Vec<String> {
    vec![
        tr!("rust_settings.normal_2").into(),
        tr!("rust_settings.short").into(),
        tr!("rust_settings.long").into(),
    ]
}

fn power_orders() -> Vec<String> {
    let r = tr!("rust_settings.restart_2");
    let h = tr!("rust_settings.hibernate_3");
    let s = tr!("rust_settings.shut_down_3");
    [[r, h, s], [r, s, h], [h, r, s], [h, s, r], [s, h, r], [s, r, h]].iter().map(|p| p.join(" · ")).collect()
}

const APP_ICON_PX: [u32; 6] = [0, 16, 20, 24, 28, 32];
const TRAY_ICON_PX: [u32; 5] = [0, 16, 18, 20, 22];
const HIDE_DELAYS: [u32; 5] = [1, 500, 1000, 2000, 5000];
const TEXT_PCTS: [u32; 4] = [85, 100, 110, 125];
const ISLAND_SIZES: [u32; 5] = [1, 0, 2, 3, 4];
const SPACINGS: [u32; 5] = [1, 2, 0, 3, 4];
const JPG_QUALS: [u32; 6] = [60, 75, 85, 90, 95, 100];
const PREVIEW_DELAY_VALS: [u32; 4] = [3, 1, 0, 2]; // Immediately, Short, Normal, Long

pub(super) const NO_TOASTS_FILE: &str = "topbar-no-toasts.txt";
pub(super) fn preview_delay_index(raw: u32) -> usize { PREVIEW_DELAY_VALS.iter().position(|&v| v == raw).unwrap_or(2) }
pub(super) fn preview_delay_value(i: usize) -> u32 { PREVIEW_DELAY_VALS.get(i).copied().unwrap_or(0) }
fn preview_delay_choice_in(dir: Option<&std::path::Path>) -> (Vec<String>, Option<usize>) {
    let d = delay_names();
    let raw = dir.and_then(|p| super::read_opt_in(p, "topbar-preview-delay.txt")).unwrap_or(0);
    (vec![tr!("rust_settings.immediately_2").into(), d[1].clone(), d[0].clone(), d[2].clone()], Some(preview_delay_index(raw)))
}
fn choose_preview_delay_in(dir: Option<&std::path::Path>, i: usize) {
    if let Some(p) = dir { write_opt_in(p, "topbar-preview-delay.txt", preview_delay_value(i)); }
}
pub(super) fn toast_mode_index(v: u32) -> usize { match v { 0 => 0, 2 => 1, _ => 2 } }
pub(super) fn toast_mode_value(index: usize) -> u32 { match index { 0 => 0, 1 => 2, _ => 1 } }
pub(super) fn start_logo_index(raw: u32) -> usize {
    match raw { 1 => 1, 2 => 2, 3 => 3, _ => 0 }
}

pub(super) fn wheel_window_index(raw: u32) -> usize { match raw { 2 => 1, 1 => 2, _ => 0 } }
pub(super) fn wheel_window_value(idx: usize) -> u32 { [0, 2, 1].get(idx).copied().unwrap_or(0) }
pub(super) fn shot_autoupload_index(raw: u32) -> usize { if raw <= 4 { raw as usize } else { 0 } }
pub(super) fn shot_autoupload_value(idx: usize) -> u32 { if idx <= 4 { idx as u32 } else { 0 } }

pub(super) fn choices(id: u8) -> (Vec<String>, Option<usize>) {
    let idx = |arr: &[u32], val: u32| arr.iter().position(|&v| v == val);
    let sys_def = || tr!("rust_settings.system_default").into();
    match id {
        0 => (vec![
            tr!("rust_settings.island_floating").into(),
            tr!("rust_settings.notch_on_the_edge").into(),
        ], Some(read_opt("topbar-island-notch.txt").min(1) as usize)),
        1 => (vec![
            tr!("rust_settings.a_tiny_line").into(),
            tr!("rust_settings.nothing").into(),
            tr!("rust_settings.the_clock").into(),
        ], Some(island_rest() as usize)),
        2 => (vec!["80%", "100%", "125%", "150%", "180%"].into_iter().map(Into::into).collect(), idx(&ISLAND_SIZES, read_opt("topbar-island-alert-size.txt"))),
        3 => (vec![
            tr!("rust_settings.normal_3").into(),
            tr!("rust_settings.fast").into(),
            tr!("rust_settings.slow").into(),
        ], Some(read_opt("topbar-island-speed.txt").min(2) as usize)),
        4 => (delay_names(), Some(read_opt("topbar-island-delay.txt").min(2) as usize)),
        5 => {
            let cur = match read_opt("topbar-hide-delay.txt") { 0 => 2000, v => v };
            // 1 ms is "immediately", as in the bar's own settings (0 in the file means unset: the 2 s default)
            let mut v = vec![tr!("rust_settings.immediately_2").into()];
            v.extend(HIDE_DELAYS[1..].iter().map(|ms| format!("{} s", *ms as f32 / 1000.0)));
            (v, idx(&HIDE_DELAYS, cur))
        }
        6 => {
            let mut v = vec![tr!("rust_settings.match_icon_size").into()];
            v.extend(APP_ICON_PX[1..].iter().map(|px| format!("{px} px")));
            let cur = read_opt("topbar-navigation-icon-px.txt");
            (v, idx(&APP_ICON_PX, if APP_ICON_PX.contains(&cur) { cur } else { 0 }))
        }
        7 => {
            let mut v = vec![tr!("rust_settings.auto_3").into()];
            v.extend(TRAY_ICON_PX[1..].iter().map(|px| format!("{px} px")));
            let cur = read_opt("topbar-tray-icon-px.txt");
            (v, idx(&TRAY_ICON_PX, if TRAY_ICON_PX.contains(&cur) { cur } else { 0 }))
        }
        8 => {
            let mut v = vec![tr!("rust_settings.auto_3").into()];
            v.extend(APP_ICON_PX[1..].iter().map(|px| format!("{px} px")));
            let cur = read_opt("topbar-app-icon-px.txt");
            (v, idx(&APP_ICON_PX, if APP_ICON_PX.contains(&cur) { cur } else { 0 }))
        }
        9 => (vec![
            tr!("rust_settings.tight").into(),
            tr!("rust_settings.tighter").into(),
            tr!("rust_settings.normal_4").into(),
            tr!("rust_settings.wide").into(),
            tr!("rust_settings.very_wide").into(),
        ], idx(&SPACINGS, read_opt("topbar-spacing.txt"))),
        10 => (vec![tr!("rust_settings.steady").into(), tr!("rust_settings.blink").into(), tr!("rust_settings.off_8").into()], Some(read_opt("topbar-attention.txt").min(2) as usize)),
        11 => (vec![tr!("rust_settings.pill").into(), tr!("rust_settings.dot").into(), tr!("rust_settings.wide_2").into(), tr!("rust_settings.none_2").into()], Some(read_opt("topbar-indicator-style.txt").min(3) as usize)),
        12 => { let cur = match read_opt("topbar-font-percent.txt") { 0 => 100, v => v }; (TEXT_PCTS.iter().map(|v| format!("{v} %")).collect(), idx(&TEXT_PCTS, cur)) }
        13 => (vec![tr!("rust_settings.off_9").into(), tr!("rust_settings.percent").into(), tr!("rust_settings.graph").into()], Some(read_opt("topbar-widget-cpu.txt").min(2) as usize)),
        14 => (vec![tr!("rust_settings.off_10").into(), tr!("rust_settings.horizontal_icons").into(), tr!("rust_settings.vertical_list").into()], Some(match read_opt("topbar-start-recent.txt") { 2 => 1, 1 => 2, _ => 0 })),
        15 => (power_orders(), Some(read_opt("topbar-power-order.txt").min(5) as usize)),
        16 => preview_delay_choice_in(appdata_dir().as_deref()),
        17 => (vec![tr!("rust_settings.default_previews").into(), tr!("rust_settings.minimize").into(), tr!("rust_settings.cycle").into()], Some(read_opt("topbar-group-click.txt").min(2) as usize)),
        18 => (vec![tr!("rust_settings.close_window").into(), tr!("rust_settings.open_new_instance").into(), tr!("rust_settings.do_nothing_2").into()], Some(read_opt("topbar-mid-click.txt").min(2) as usize)),
        19 => (vec![tr!("rust_settings.right_button").into(), tr!("rust_settings.middle_button").into(), tr!("rust_settings.off_11").into()], Some(read_opt("topbar-drag-cancel.txt").min(2) as usize)),
        20 => (["HEX (#FFFFFF)", "RGB(255, 255, 255)"].into_iter().map(Into::into).collect(), Some(read_opt("topbar-shot-color-rgb.txt").min(1) as usize)),
        21 => (vec![
            tr!("rust_settings.preview").into(),
            tr!("rust_settings.brief").into(),
            tr!("rust_settings.off_12").into(),
        ], Some(match read_opt("topbar-shot-hint.txt") { 2 => 1, 1 => 2, _ => 0 })),
        22 => (["PNG", "JPG", "WEBP"].into_iter().map(Into::into).collect(), Some(read_opt("topbar-shot-format.txt").min(2) as usize)),
        23 => {
            let cur = match read_opt("topbar-shot-quality.txt") { 0 => 90, q => q };
            (JPG_QUALS.iter().map(|q| q.to_string()).collect(), idx(&JPG_QUALS, cur))
        }
        24 => (vec![sys_def(), "12 h".into(), "24 h".into()], Some(match clock_format().hour { 12 => 1, 24 => 2, _ => 0 })),
        25 => {
            let roc = tr!("rust_settings.roc_minguo").into();
            (vec![sys_def(), "Y-M-D".into(), "D/M/Y".into(), roc], Some(clock_format().date.min(3) as usize))
        }
        29 => (vec![
            tr!("rust_settings.normal_5").into(),
            tr!("rust_settings.fast_2").into(),
            tr!("rust_settings.off_13").into(),
        ], Some(super::hide_slide_index(read_opt(super::HIDE_SLIDE_FILE)))),
        30 => (vec![
            tr!("rust_settings.follow_theme").into(),
            tr!("rust_settings.windows_10").into(),
            tr!("rust_settings.windows_11").into(),
            tr!("rust_settings.custom_3").into(),
        ], Some(start_logo_index(read_opt("topbar-start-icon.txt")))),
        32 => (vec![
            tr!("rust_settings.right_3").into(),
            tr!("rust_settings.left_3").into(),
        ], Some(read_opt("topbar-notify-side.txt").min(1) as usize)),
        35 => (vec![
            tr!("rust_settings.button_mode_combine").into(),
            tr!("rust_settings.button_mode_titles").into(),
            tr!("rust_settings.button_mode_icons").into(),
        ], Some(read_opt("topbar-never-combine.txt").min(2) as usize)),
        34 => (vec![
            tr!("rust_settings.auto_4").into(),
            tr!("rust_settings.always_3").into(),
            tr!("rust_settings.off_14").into(),
        ], Some(toast_mode_index(read_opt(NO_TOASTS_FILE)))),
        37 => (vec![tr!("rust_settings.wheel_off").into(), tr!("rust_settings.wheel_minimize_original").into(), tr!("rust_settings.wheel_max_restore_min").into()], Some(wheel_window_index(read_opt("topbar-wheel-window.txt")))),
        38 => (vec![tr!("rust_settings.off_12").into(), tr!("rust_settings.k_1_hour").into(), tr!("rust_settings.k_12_hours").into(), tr!("rust_settings.k_24_hours").into(), tr!("rust_settings.k_72_hours").into()], Some(shot_autoupload_index(read_opt(super::SHOT_AUTOUPLOAD_FILE)))),
        _ => super::motion_opts::choices(id).or_else(|| super::editors::extra_choices(id)).unwrap_or((vec![], None)),
    }
}

pub(super) fn choose(owner: HWND, id: u8, i: usize) {
    match id {
        0 => write_opt("topbar-island-notch.txt", i.min(1) as u32, 0),
        1 => {
            if let Some(d) = appdata_dir() {
                write_opt_in(&d, "topbar-island-rest.txt", i.min(2) as u32);
                write_opt_in(&d, "topbar-island-slim.txt", 0);
                write_opt_in(&d, "topbar-island-keep-open.txt", 0);
            }
            reload_topbar(0);
        }
        2 => if let Some(&v) = ISLAND_SIZES.get(i) { write_opt("topbar-island-alert-size.txt", v, 1); },
        3 => write_opt("topbar-island-speed.txt", i.min(2) as u32, 0),
        4 => write_opt("topbar-island-delay.txt", i.min(2) as u32, 0),
        5 => if let Some(&ms) = HIDE_DELAYS.get(i) { write_opt("topbar-hide-delay.txt", if ms == 2000 { 0 } else { ms }, 0); },
        6 => if let Some(&px) = APP_ICON_PX.get(i) { write_opt("topbar-navigation-icon-px.txt", px, 0); },
        7 => if let Some(&px) = TRAY_ICON_PX.get(i) { write_opt("topbar-tray-icon-px.txt", px, 0); },
        8 => if let Some(&px) = APP_ICON_PX.get(i) { write_opt("topbar-app-icon-px.txt", px, 0); },
        9 => if let Some(&v) = SPACINGS.get(i) { write_opt("topbar-spacing.txt", v, 0); },
        10 => write_opt("topbar-attention.txt", i.min(2) as u32, 0),
        11 => write_opt("topbar-indicator-style.txt", i.min(3) as u32, 0),
        12 => if let Some(&v) = TEXT_PCTS.get(i) { write_opt("topbar-font-percent.txt", if v == 100 { 0 } else { v }, 0); },
        13 => write_opt("topbar-widget-cpu.txt", i.min(2) as u32, 0),
        14 => write_opt("topbar-start-recent.txt", [0, 2, 1].get(i).copied().unwrap_or(0), 0),
        15 => write_opt("topbar-power-order.txt", i.min(5) as u32, 0),
        16 => { choose_preview_delay_in(appdata_dir().as_deref(), i); reload_topbar(0); }
        17 => write_opt("topbar-group-click.txt", i.min(2) as u32, 0),
        18 => write_opt("topbar-mid-click.txt", i.min(2) as u32, 0),
        19 => write_opt("topbar-drag-cancel.txt", i.min(2) as u32, 0),
        20 => write_opt("topbar-shot-color-rgb.txt", i.min(1) as u32, 0),
        21 => write_opt("topbar-shot-hint.txt", [0, 2, 1].get(i).copied().unwrap_or(0), 0),
        22 => write_opt("topbar-shot-format.txt", i.min(2) as u32, 0),
        23 => if let Some(&q) = JPG_QUALS.get(i) { write_opt("topbar-shot-quality.txt", q, 0); },
        24 => { let f = clock_format(); set_clock_format(ClockFormat { hour: [0, 12, 24].get(i).copied().unwrap_or(0), ..f }); }
        25 => { let f = clock_format(); set_clock_format(ClockFormat { date: i.min(3) as u8, ..f }); }
        29 => write_opt(super::HIDE_SLIDE_FILE, if i <= 2 { i as u32 } else { 0 }, 0),
        30 => if i == 3 { super::start_icon::pick_and_apply(owner); } else { write_opt("topbar-start-icon.txt", match i { 1 => 1, 2 => 2, _ => 0 }, 0); },
        32 => write_opt("topbar-notify-side.txt", i.min(1) as u32, 0),
        34 => write_opt(NO_TOASTS_FILE, toast_mode_value(i), 0),
        35 => write_opt("topbar-never-combine.txt", i.min(2) as u32, 0),
        37 => write_opt("topbar-wheel-window.txt", wheel_window_value(i), 0),
        38 => { if let Some(d) = appdata_dir() { super::set_shot_autoupload_in(&d, shot_autoupload_value(i)); } reload_topbar(0); }
        _ => if !super::motion_opts::choose(id, i) { super::editors::extra_choose(id, i); }
    }
}

pub(super) fn rows_for(view: super::cards::TopbarView) -> Vec<Row> {
    use super::cards::TopbarView as V;
    use winrust_common::style as st;
    match view {
        V::Home => Vec::new(),
        V::Taskbar => look::topbar_core_rows(),
        V::Island => {
            let mut v = Vec::new();
            preview_pair(&mut v, 1);
            v.extend([
                Row::Header(tr!("rust_settings.general").into()),
                sw_h::<0>(tr!("rust_settings.show_at_the_top_of_the_screen"), tr!("rust_settings.hover_top_edge_to_open_click_holds_10_s")),
                ch::<0>(tr!("rust_settings.shape")),
                ch_h::<1>(tr!("rust_settings.when_idle"), tr!("rust_settings.what_the_collapsed_pill_shows")),
                ch_h::<36>(tr!("rust_settings.island_size"), tr!("rust_settings.scale_of_the_pill_and_expanded_panel")),
                ch_h::<31>(tr!("rust_settings.island_opacity"), tr!("rust_settings.independent_of_taskbar_opacity")),
                ch_h::<40>(tr!("rust_settings.seek_bar_style"), tr!("rust_settings.seek_bar_style_hint")),
                Row::Reveal(41, read_opt("topbar-seek-style.txt").min(2) == 2, Box::new(ch::<41>(tr!("rust_settings.zigzag_height")))),
                Row::Reveal(42, read_opt("topbar-seek-style.txt").min(2) == 2, Box::new(ch::<42>(tr!("rust_settings.zigzag_density")))),
                Row::Header(tr!("rust_settings.alerts_stats").into()),
                sw_h::<1>(tr!("rust_settings.brief_system_alerts"), tr!("rust_settings.volume_brightness_lock_keys_media_works")),
                ch_h::<2>(tr!("rust_settings.alert_size"), tr!("rust_settings.previews_live_on_screen_when_changed")),
                sw::<2>(tr!("rust_settings.show_cpu_memory_and_network")),
                Row::Header(tr!("rust_settings.behavior").into()),
                ch::<3>(tr!("rust_settings.animation_speed")),
                ch::<4>(tr!("rust_settings.hover_delay_to_open")),
                sw::<3>(tr!("rust_settings.show_over_full_screen_apps")),
            ]);
            v
        }
        V::Position => {
            let mut v = Vec::new();
            preview_pair(&mut v, 2);
            v.push(Row::Header(tr!("rust_settings.size_spacing").into()));
            if st::autohide() {
                v.push(ch::<5>(tr!("rust_settings.auto_hide_delay")));
                v.push(ch::<29>(tr!("rust_settings.slide_animation")));
            }
            if matches!(st::side(), st::Side::Left | st::Side::Right) {
                v.push(sw_h::<4>(tr!("rust_settings.window_titles_on_the_side_bar"), tr!("rust_settings.the_bar_gets_wider_each_window_gets_its")));
            }
            v.extend([
                sw_h::<5>(tr!("rust_settings.shrink_bar_to_fit_icons"), tr!("rust_settings.dock_style_width_instead_of_spanning_the")),
                ch::<9>(tr!("rust_settings.space_between_icons")),
                ch_h::<12>(tr!("rust_settings.bar_text_size"), tr!("rust_settings.clock_window_titles_and_widgets")),
                Row::Header(tr!("rust_settings.icons_indicators").into()),
                ch_h::<6>(tr!("rust_settings.navigation_button_icons"),
                    tr!("rust_settings.start_search_and_task_view_buttons")),
                ch_h::<30>(tr!("rust_settings.start_button_logo"),
                    tr!("rust_settings.changes_only_the_button_artwork_start_me")),
                ch::<7>(tr!("rust_settings.tray_icons")),
                ch_h::<8>(tr!("rust_settings.app_icon_size"),
                    tr!("rust_settings.overrides_running_and_pinned_app_icons_a")),
                Row::Header(tr!("rust_settings.icon_hover").into()),
                sw_h::<117>(tr!("rust_settings.magnify_icons_on_hover"),
                    tr!("rust_settings.icons_grow_under_the_pointer")),
                Row::Reveal(39, read_opt("topbar-icon-hover.txt") != 0, Box::new(ch::<39>(tr!("rust_settings.hover_size")))),
                Row::Header(tr!("rust_settings.animation_effects").into()),
                sw_h::<118>(tr!("rust_settings.animations"),
                    tr!("rust_settings.animations_hint")),
                sw_h::<6>(tr!("rust_settings.icon_contrast_correction"),
                    tr!("rust_settings.adjusts_single_color_icons_only")),
                ch_h::<10>(tr!("rust_settings.flashing_app_alerts"),
                    tr!("rust_settings.how_a_button_highlights_when_a_window_re")),
                ch_h::<11>(tr!("rust_settings.running_app_mark"),
                    tr!("rust_settings.indicator_shown_under_open_apps")),
                sw::<7>(tr!("rust_settings.animate_the_battery_while_charging")),
            ]);
            if (!matches!(st::style(), st::Style::Dock | st::Style::Mac) && st::side() == st::Side::Bottom) || (matches!(st::style(), st::Style::Dock) && !st::autohide()) {
                v.push(Row::Header(tr!("rust_settings.floating_dock").into()));
            }
            if st::autohide() && !matches!(st::style(), st::Style::Dock | st::Style::Mac) {
                v.push(sw::<64>(tr!("rust_settings.floating_bar")));
            }
            if !matches!(st::style(), st::Style::Dock | st::Style::Mac) && st::side() == st::Side::Bottom {
                v.push(sw::<8>(tr!("rust_settings.float_over_full_screen_windows")));
            }
            if matches!(st::style(), st::Style::Dock) && !st::autohide() {
                v.push(sw::<9>(tr!("rust_settings.windows_stop_above_the_floating_dock")));
            }
            v
        }
        other => sections_more::rows_for(other),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn preview_delay_choice_round_trips_and_defaults_to_normal() {
        let dir = std::env::temp_dir().join(format!("wr_preview_delay_opt_test_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let (labels, sel) = preview_delay_choice_in(Some(&dir));
        assert_eq!(labels, ["Сразу", "Короткая", "Обычная", "Длинная"]);
        assert_eq!(sel, Some(2)); // missing file defaults to Normal
        for (i, raw) in [(0, Some(3u32)), (1, Some(1)), (3, Some(2)), (2, None)] {
            choose_preview_delay_in(Some(&dir), i);
            assert_eq!(super::super::read_opt_in(&dir, "topbar-preview-delay.txt"), raw);
            assert_eq!(preview_delay_choice_in(Some(&dir)).1, Some(i));
        }
        assert!(!dir.join("topbar-preview-delay.txt").exists());
        write_opt_in(&dir, "topbar-preview-delay.txt", 99);
        assert_eq!(preview_delay_choice_in(Some(&dir)).1, Some(2));
        choose_preview_delay_in(Some(&dir), 99);
        assert_eq!(super::super::read_opt_in(&dir, "topbar-preview-delay.txt"), None);
        let _ = std::fs::remove_dir_all(&dir);
        assert_eq!(super::super::choices(16).0, labels);
        assert!(include_str!("editors.rs").contains("\"topbar-preview-delay.txt\""));
    }
}
