//! Remaining Topbar page sections: buttons, widgets, windows/notifications, screenshots, clock, and links.

use super::{clock_format, preview, read_opt, sections::{ch, ch_h, preview_pair, sw, sw_h}};
use crate::*;

pub(super) fn rows_for(view: super::cards::TopbarView) -> Vec<Row> {
    use super::cards::TopbarView as V;
    match view {
        V::Enhancements => super::enhancements::rows(),
        V::Buttons => buttons_rows(),
        V::Windows => windows_rows(),
        V::Shots => shot_rows(),
        V::Clock => clock_rows(),
        V::More => more_rows(),
        V::BarMenu => super::barmenu_ui::rows(),
        _ => Vec::new(),
    }
}

fn head(s: &str) -> Row { Row::Header(s.into()) }

fn can_hibernate() -> bool {
    static HIB: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *HIB.get_or_init(winrust_common::power::can_hibernate)
}

fn has_other_accounts() -> bool {
    static OTHER: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *OTHER.get_or_init(|| {
        use winrust_common::reg::{get_dword, subkeys};
        let people = subkeys(r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\ProfileList")
            .iter()
            .filter(|s| (s.starts_with("S-1-5-21-") || s.starts_with("S-1-12-1-")) && !s.ends_with(".bak"))
            .count();
        people > 1 && get_dword(r"HKLM\SOFTWARE\Microsoft\Windows\CurrentVersion\Policies\System", "HideFastUserSwitching") != Some(1)
    })
}

fn buttons_rows() -> Vec<Row> {
    let mut v = Vec::new();
    preview_pair(&mut v, 3);
    v.extend([
        head(tr!("rust_settings.layout")),
        sw::<10>(tr!("rust_settings.start_before_search_and_task_view")),
        ch_h::<35>(tr!("rust_settings.never_combine_buttons"),
            tr!("rust_settings.off_the_windows_of_one_app_share_one_ico")),
        sw_h::<99>(tr!("rust_settings.other_copies_of_a_pinned_program_join_it"),
            tr!("rust_settings.for_example_the_installed_program_and_a")),
        head(tr!("rust_settings.start_menu_2")),
        sw_h::<12>(tr!("rust_settings.hide_empty_search_box_in_start"),
            tr!("rust_settings.appears_automatically_when_you_start_typ")),
        sw::<13>(tr!("rust_settings.pinned_apps_in_start")),
        sw::<17>(tr!("rust_settings.mod_store_banner_in_start")),
        sw_h::<18>(tr!("rust_settings.start_as_a_grid_windows_11_style"),
            tr!("rust_settings.grid_layout_for_pinned_apps_instead_of_a")),
        ch_h::<14>(tr!("rust_settings.recent_apps_in_start"),
            tr!("rust_settings.only_apps_launched_from_winrust_start_tu")),
        sw_h::<19>(tr!("rust_settings.app_list_like_windows_start"),
            tr!("rust_settings.hides_extra_start_folders_manuals_and_un")),
        head(tr!("rust_settings.start_menu_power_buttons")),
        sw::<90>(tr!("rust_settings.lock")),
    ]);
    if has_other_accounts() {
        v.push(sw::<96>(tr!("rust_settings.switch_user")));
    }
    v.extend([
        sw::<95>(tr!("rust_settings.sign_out")),
        sw::<91>(tr!("rust_settings.sleep_2")),
    ]);
    if can_hibernate() {
        v.push(sw::<94>(tr!("rust_settings.hibernate_4")));
    }
    v.extend([
        sw::<92>(tr!("rust_settings.restart_3")),
        sw::<93>(tr!("rust_settings.shut_down_4")),
        head(tr!("rust_settings.taskbar_buttons")),
        sw::<14>(tr!("rust_settings.search_2")),
    ]);
    if read_opt("topbar-no-search.txt") == 0 {
        v.push(sw::<15>(tr!("rust_settings.wide_search_field")));
    }
    v.extend([
        sw::<16>(tr!("rust_settings.task_view")),
        sw_h::<67>(tr!("rust_settings.restart_and_shut_down_buttons"),
            tr!("rust_settings.show_power_buttons_on_the_taskbar_restar")),
        sw::<98>(tr!("rust_settings.hibernate_button_on_the_bar")),
        Row::PowerOrder,
        sw_h::<87>(tr!("rust_settings.confirm_power_actions"),
            tr!("rust_settings.ask_before_shut_down_restart_sleep_and_h")),
        sw::<25>(tr!("rust_settings.recycle_bin_button")),
        sw_h::<26>(tr!("rust_settings.shortcut_hints_in_bar_menu"),
            tr!("rust_settings.shows_win_d_and_others_inside_the_bar_ri")),
        head(tr!("rust_settings.system_tray")),
        sw::<20>(tr!("rust_settings.discord_s_unread_count")),
        sw::<21>(tr!("rust_settings.touch_keyboard")),
        sw_h::<22>(tr!("rust_settings.keyboard_layout_label_eng_deu"),
            tr!("rust_settings.show_the_input_language_switcher_on_the")),
    ]);
    let both_off = read_opt("topbar-no-network.txt") != 0 && read_opt("topbar-no-sound.txt") != 0;
    let qhint = if both_off {
        tr!("rust_settings.both_hidden_quick_settings_stays_in_bar")
    } else {
        tr!("rust_settings.the_other_icon_still_opens_quick_setting")
    };
    v.extend([
        sw_h::<23>(tr!("rust_settings.network_icon"), qhint),
        sw_h::<58>(tr!("rust_settings.sound_icon"), qhint),
        sw::<106>(tr!("rust_settings.battery_percentage")),
        sw_h::<79>(tr!("rust_settings.connected_device_batteries"),
            tr!("rust_settings.bluetooth_mice_headphones_keyboards_cont")),
        sw_h::<88>(tr!("rust_settings.separate_volume_network_flyouts_windows"),
            tr!("rust_settings.volume_opens_a_compact_slider_network_op")),
    ]);
    v.extend([
        sw_h::<24>(tr!("rust_settings.settings_gear"),
            tr!("rust_settings.also_available_from_right_click_on_the_b")),
        sw::<62>(tr!("rust_settings.every_tray_icon_on_the_bar")),
        Row::Hint(Box::new(Row::Item(tr!("rust_settings.hidden_tray_icons").into(), String::new(), Cmd::BarAction(3))),
            tr!("rust_settings.one_exe_name_or_guid_per_line_topbar_hid").into()),
        head(tr!("rust_settings.shortcuts_defaults")),
        sw::<65>(tr!("rust_settings.win_i_opens_windows_settings")),
        sw::<66>(tr!("rust_settings.win_d_primary_monitor_only")),
        head(tr!("rust_settings.performance_widgets")),
        ch::<13>(tr!("rust_settings.processor_load")),
        sw::<27>(tr!("rust_settings.memory_in_use")),
        sw::<28>(tr!("rust_settings.graphics_card_load")),
        sw::<116>(tr!("rust_settings.npu_load")),
        sw::<107>(tr!("rust_settings.graphics_card_memory")),
        ch::<28>(tr!("rust_settings.network_speed")),
        sw_h::<30>(tr!("rust_settings.compact_cpu_and_ram"),
            tr!("rust_settings.one_button_cpu_stacked_over_ram")),
        sw_h::<117>(tr!("rust_settings.compact_gpu_and_npu"),
            tr!("rust_settings.one_button_gpu_stacked_over_npu")),
    ]);
    hide_missing(&mut v, winrust_common::devices::has_gpu(), winrust_common::devices::has_npu());
    v
}

/// The graphics card and NPU rows stand only on a PC that has one; the shared pill needs both.
fn hide_missing(rows: &mut Vec<Row>, gpu: bool, npu: bool) {
    rows.retain(|r| {
        let r = if let Row::Hint(inner, _) = r { inner } else { r };
        match r {
            Row::Switch(_, _, Op::BarFlag(28 | 107)) => gpu,
            Row::Switch(_, _, Op::BarFlag(116)) => npu,
            Row::Switch(_, _, Op::BarFlag(117)) => gpu && npu,
            _ => true,
        }
    });
}

fn windows_rows() -> Vec<Row> {
    let mut v = vec![
        head(tr!("rust_settings.windows_snapping")),
        sw::<31>(tr!("rust_settings.drag_a_window_to_an_edge_to_snap_it")),
        sw::<105>(tr!("rust_settings.use_windows_snapping")),
        sw::<69>(tr!("rust_settings.snap_to_screen_edges_and_to_each_other")),
        sw::<108>(tr!("rust_settings.coloured_border_on_always_on_top_windows")),
        sw_h::<78>(tr!("rust_settings.built_in_emoji_picker_win"),
            tr!("rust_settings.turn_off_to_use_windows_built_in_emoji_p")),
        sw_h::<85>(tr!("rust_settings.the_bar_handles_the_volume_keys"),
            tr!("rust_settings.turn_off_to_let_volume2_and_other_progra")),
        sw_h::<112>(winrust_common::startmenu::ignore_double_win_label(), winrust_common::startmenu::ignore_double_win_hint()),
        sw_h::<100>(tr!("rust_settings.win_1_9_open_the_bar_s_apps"),
            tr!("rust_settings.turn_off_to_let_komorebi_and_other_progr")),
        head(tr!("rust_settings.multiple_monitors")),
        ch::<33>(tr!("rust_settings.bar_s_monitor")),
        sw::<68>(tr!("rust_settings.a_bar_on_every_monitor")),
        sw::<32>(tr!("rust_settings.each_bar_shows_only_its_monitor_s_window")),
        sw::<33>(tr!("rust_settings.start_button_on_other_monitors")),
        sw::<101>(tr!("rust_settings.search_button_on_other_monitors")),
        sw::<34>(tr!("rust_settings.unopened_pinned_apps_on_other_monitors")),
        sw::<35>(tr!("rust_settings.tray_overflow_on_other_monitors")),
        sw::<36>(tr!("rust_settings.clock_on_other_monitors")),
        head(tr!("rust_settings.clicks_mouse")),
        ch::<17>(tr!("rust_settings.grouped_icon_click")),
        sw_h::<37>(tr!("rust_settings.clicking_a_multi_window_button_shows_pre"),
            tr!("rust_settings.applies_when_grouped_icon_click_is_defau")),
        ch::<16>(tr!("rust_settings.delay_before_previews_and_tips")),
        ch::<18>(tr!("rust_settings.middle_click_on_a_button")),
        sw::<38>(tr!("rust_settings.wheel_over_button_minimizes_maximizes")),
        sw::<86>(tr!("rust_settings.wheel_changes_the_volume_only_over_the_s")),
        sw_h::<104>(tr!("rust_settings.wheel_on_the_left_half_of_the_bar_change"),
            tr!("rust_settings.right_half_adjusts_volume_on_a_vertical")),
        ch_h::<19>(tr!("rust_settings.cancel_a_drag"),
            tr!("rust_settings.while_dragging_an_item_over_the_taskbar")),
        sw::<39>(tr!("rust_settings.end_process_in_the_app_menu")),
        sw_h::<115>(winrust_common::barmenu::end_confirm_label(), winrust_common::barmenu::end_confirm_hint()),
        head("Alt+Tab"),
        sw::<63>(tr!("rust_settings.alt_tab_shows_only_its_monitor_s_windows")),
        sw::<40>(tr!("rust_settings.large_alt_tab_cards")),
        sw::<41>(tr!("rust_settings.hovering_picks_a_window_in_alt_tab")),
        head(tr!("rust_settings.notifications")),
        ch_h::<34>(tr!("rust_settings.winrust_notification_banners"),
            tr!("rust_settings.auto_pauses_banners_while_explorer_or_wi")),
    ];
    if super::sections::toast_mode_index(read_opt(super::sections::NO_TOASTS_FILE)) != 2 {
        v.push(ch_h::<32>(tr!("rust_settings.notification_position"),
            tr!("rust_settings.screen_side_notifications_appear_on_stan")));
    }
    if super::sections::toast_mode_index(read_opt(super::sections::NO_TOASTS_FILE)) != 2 && preview::has_battery() {
        v.push(sw_h::<43>(tr!("rust_settings.warn_when_the_battery_is_low"),
            tr!("rust_settings.at_15_and_10_when_explorer_isn_t_running")));
    }
    v
}

fn shot_rows() -> Vec<Row> {
    let mut v = vec![
        head(tr!("rust_settings.capture")),
        sw_h::<44>(tr!("rust_settings.intercept_screenshots"),
            tr!("rust_settings.uses_winrust_s_built_in_snip_overlay")),
        sw_h::<45>(tr!("rust_settings.pixel_magnifier"),
            tr!("rust_settings.zoomed_loupe_while_selecting_a_region")),
        ch_h::<20>(tr!("rust_settings.color_copied_by_c"),
            tr!("rust_settings.format_copied_when_pressing_c_inside_the")),
        ch::<21>(tr!("rust_settings.after_taking_a_screenshot")),
        sw_h::<89>(tr!("rust_settings.automatically_copy_screenshots"),
            tr!("rust_settings.copy_screenshots_to_the_clipboard_immedi")),
        sw_h::<46>(tr!("rust_settings.prtsc_under_explorer_too"),
            tr!("rust_settings.overrides_windows_built_in_print_screen")),
        sw_h::<47>(tr!("rust_settings.prtsc_captures_a_region"),
            tr!("rust_settings.also_applies_to_the_dynamic_island_butto")),
        sw_h::<113>(tr!("rust_settings.prtsc_captures_the_primary_display_only"),
            tr!("rust_settings.windows_primary_display_not_the_monitor")),
        sw_h::<48>(tr!("rust_settings.prtsc_opens_windows_snipping_tool"),
            tr!("rust_settings.also_applies_to_the_dynamic_island_butto")),
        head(tr!("rust_settings.save_format")),
        sw_h::<49>(tr!("rust_settings.to_the_clipboard"),
            tr!("rust_settings.at_least_one_destination_stays_enabled")),
        sw_h::<50>(tr!("rust_settings.to_a_file"),
            tr!("rust_settings.at_least_one_destination_stays_enabled")),
        ch::<22>(tr!("rust_settings.file_format")),
    ];
    if read_opt("topbar-shot-format.txt") == 1 {
        v.push(ch::<23>(tr!("rust_settings.jpg_quality")));
    }
    v.extend([
        head(tr!("rust_settings.recording")),
        sw_h::<51>(tr!("rust_settings.record_system_sound"),
            tr!("rust_settings.captures_desktop_audio_during_screen_rec")),
        sw_h::<111>(tr!("rust_settings.automatically_copy_recordings"),
            tr!("rust_settings.puts_the_finished_recording_s_file_on_th")),
        Row::Item(tr!("rust_settings.screenshot_folder_2").into(), String::new(), Cmd::BarAction(4)),
        Row::Item(tr!("rust_settings.name_template_topbar_shot_txt").into(), String::new(), Cmd::BarAction(2)),
        Row::Item(tr!("rust_settings.screenshot_hotkeys").into(), String::new(), Cmd::OpenShortcuts(Some("topbar"))),
    ]);
    v
}

fn clock_rows() -> Vec<Row> {
    let mut v = Vec::new();
    preview_pair(&mut v, 0);
    v.extend([
        head(tr!("rust_settings.format_layout")),
        sw_h::<59>(tr!("rust_settings.show_clock_on_the_taskbar"),
            tr!("rust_settings.calendar_notifications_remain_available")),
        ch::<24>(tr!("rust_settings.time")),
        ch::<25>(tr!("rust_settings.date")),
    ]);
    if clock_format().hour != 0 {
        v.push(sw::<53>(tr!("rust_settings.seconds")));
    }
    v.extend([
        sw::<54>(tr!("rust_settings.weekday")),
        sw::<55>(tr!("rust_settings.week_number")),
        sw_h::<56>(tr!("rust_settings.date_first"),
            tr!("rust_settings.shows_the_date_before_the_time")),
        sw_h::<57>(tr!("rust_settings.single_line"),
            tr!("rust_settings.time_and_date_side_by_side_instead_of_st")),
        head(tr!("rust_settings.calendar")),
        sw::<80>(tr!("rust_settings.live_clock_with_seconds_in_calendar")),
        sw::<81>(tr!("rust_settings.hide_reminders_in_calendar")),
        sw::<82>(tr!("rust_settings.hide_notifications_in_calendar")),
        sw::<102>(tr!("rust_settings.months_glide_in_the_calendar")),
    ]);
    v
}

fn more_rows() -> Vec<Row> {
    let mut v = vec![
        head(tr!("rust_settings.appearance")),
        Row::Hint(Box::new(Row::Item(tr!("rust_settings.theme_and_colors").into(),
            tr!("rust_settings.personalization_2").into(), Cmd::OpenPage(PERSONAL_PAGE))),
            tr!("rust_settings.colors_styles_icons_corners_and_wallpape").into()),
        head(tr!("rust_settings.preview_oled_dimming")),
        sw::<60>(tr!("rust_settings.transparent_preview_background")),
        sw_h::<61>(tr!("rust_settings.dim_the_taskbar_when_idle"),
            tr!("rust_settings.helps_prevent_oled_burn_in_reveals_on_ho")),
        ch::<26>(tr!("rust_settings.dim_strength")),
        ch::<27>(tr!("rust_settings.dim_after_mouse_leaves")),
        head(tr!("rust_settings.saved_looks")),
        Row::Item(tr!("rust_settings.save_current_look").into(), String::new(), Cmd::BarAction(5)),
    ];
    for (i, th) in winrust_common::style::themes().into_iter().take(16).enumerate() {
        v.push(Row::Item(th.name, tr!("rust_settings.apply").into(), Cmd::BarAction(10 + i as u8)));
    }
    v.extend([
        head(tr!("rust_settings.bar_menu_hotkeys")),
        Row::Hint(Box::new(Row::Item(tr!("rust_settings.edit_right_click_bar_menu").into(), String::new(), Cmd::BarAction(1))),
            tr!("rust_settings.reorder_hide_items_and_add_dividers").into()),
        Row::Item(tr!("rust_settings.reset_bar_menu_to_windows_10_order").into(), String::new(), Cmd::BarAction(0)),
        Row::Item(tr!("rust_settings.taskbar_screenshot_hotkeys").into(), String::new(), Cmd::OpenShortcuts(Some("topbar"))),
        head(tr!("rust_settings.reset")),
        Row::Hint(Box::new(Row::Item(tr!("rust_settings.reset_all_topbar_settings").into(), String::new(), Cmd::BarAction(6))),
            tr!("rust_settings.click_twice_to_restore_all_defaults").into()),
    ]);
    v
}

#[cfg(test)]
mod missing_hardware {
    use super::*;

    #[test]
    fn rows_follow_the_hardware() {
        let ids = |gpu, npu| {
            let mut rows = vec![sw::<27>("memory"), sw::<28>("gpu"), sw::<116>("npu"), sw::<107>("vram"), sw_h::<117>("both", "h")];
            hide_missing(&mut rows, gpu, npu);
            rows.len()
        };
        assert_eq!((ids(true, true), ids(true, false), ids(false, true), ids(false, false)), (5, 3, 2, 1));
    }
}
