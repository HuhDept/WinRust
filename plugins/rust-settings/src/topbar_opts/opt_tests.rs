use super::*;

#[test]
fn island_legacy_rules_match_topbar() {
    assert_eq!(resolve_island_rest(Some(1), Some(1), Some(1)), 1);
    assert_eq!(resolve_island_rest(None, Some(1), Some(1)), 0);
    assert_eq!(resolve_island_rest(None, None, Some(1)), 2);
    assert_eq!(resolve_island_rest(None, None, None), 0);
    assert!(alerts_enabled(0, true));
    assert!(!alerts_enabled(0, false));
    assert!(!alerts_enabled(1, true));
    assert!(alerts_enabled(2, false));
}

#[test]
fn clock_format_round_trips_and_rejects_bad_bytes() {
    let f = ClockFormat { hour: 24, date: 2, seconds: true, weekday: true, inline: false, date_first: true, week: true };
    assert_eq!(ClockFormat::decode(&f.encode()), f);
    assert_eq!(ClockFormat::decode(&[0, 12, 1, 0]), ClockFormat::default());
    assert_eq!(ClockFormat::decode(&[1, 99, 1, 0]), ClockFormat::default());
}

#[test]
fn opt_file_zero_deletes_and_nonzero_writes() {
    let dir = std::env::temp_dir().join(format!("wr_opt_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    write_opt_in(&dir, "topbar-island.txt", 1);
    assert_eq!(read_opt_in(&dir, "topbar-island.txt"), Some(1));
    write_opt_in(&dir, "topbar-island.txt", 0);
    assert_eq!(read_opt_in(&dir, "topbar-island.txt"), None);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn topbar_grid_fits_all_cards() {
    assert_eq!(cards::grid_cols(360), 1);
    assert_eq!(cards::grid_cols(460), 2);
    assert_eq!(cards::grid_cols(680), 2);
    assert_eq!(cards::grid_cols(860), 2);
    assert_eq!(card_count(), 9);
}

#[test]
fn shot_autocopy_flag_defaults_off_and_persists() {
    let dir = std::env::temp_dir().join(format!("wr_shot_autocopy_opt_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let &(_, file, inv) = FLAGS.iter().find(|f| f.0 == 89).unwrap();
    assert_eq!(file, "topbar-shot-autocopy.txt");
    assert!(!inv);
    assert_eq!(read_opt_in(&dir, file), None);
    write_opt_in(&dir, file, 1);
    assert_eq!(read_opt_in(&dir, file), Some(1));
    write_opt_in(&dir, file, 0);
    assert_eq!(read_opt_in(&dir, file), None);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn start_power_bitmask_persists_and_toggles_cleanly() {
    let dir = std::env::temp_dir().join(format!("wr_start_power_opt_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    // Absent file means every Start power/session button is shown.
    for id in 0..=6u8 {
        assert!(start_power_shown_in(&dir, id));
    }
    // Hide Lock (0), Sign out (5), and Sleep (1).
    assert_eq!(toggle_start_power_in(&dir, 0), 1 << 0);
    assert_eq!(toggle_start_power_in(&dir, 5), (1 << 0) | (1 << 5));
    assert_eq!(toggle_start_power_in(&dir, 1), (1 << 0) | (1 << 5) | (1 << 1));
    assert!(!start_power_shown_in(&dir, 0));
    assert!(!start_power_shown_in(&dir, 5));
    assert!(!start_power_shown_in(&dir, 1));
    assert!(start_power_shown_in(&dir, 2));
    assert!(start_power_shown_in(&dir, 3));
    assert_eq!(read_opt_in(&dir, HIDE_START_POWER_FILE), Some((1 << 0) | (1 << 5) | (1 << 1)));
    // Toggling them back on restores mask 0 and removes the file.
    assert_eq!(toggle_start_power_in(&dir, 5), (1 << 0) | (1 << 1));
    assert!(start_power_shown_in(&dir, 5));
    assert_eq!(toggle_start_power_in(&dir, 0), 1 << 1);
    assert_eq!(toggle_start_power_in(&dir, 1), 0);
    assert_eq!(read_opt_in(&dir, HIDE_START_POWER_FILE), None);
    assert!(!dir.join(HIDE_START_POWER_FILE).exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn hide_slide_option_round_trips_and_normalizes_unknown_values() {
    let dir = std::env::temp_dir().join(format!("wr_hide_slide_opt_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    assert_eq!(hide_slide_index(read_opt_in(&dir, HIDE_SLIDE_FILE).unwrap_or(0)), 0);
    write_opt_in(&dir, HIDE_SLIDE_FILE, 1);
    assert_eq!(read_opt_in(&dir, HIDE_SLIDE_FILE), Some(1));
    assert_eq!(hide_slide_index(read_opt_in(&dir, HIDE_SLIDE_FILE).unwrap_or(0)), 1);
    write_opt_in(&dir, HIDE_SLIDE_FILE, 2);
    assert_eq!(read_opt_in(&dir, HIDE_SLIDE_FILE), Some(2));
    assert_eq!(hide_slide_index(read_opt_in(&dir, HIDE_SLIDE_FILE).unwrap_or(0)), 2);
    write_opt_in(&dir, HIDE_SLIDE_FILE, 99);
    assert_eq!(hide_slide_index(read_opt_in(&dir, HIDE_SLIDE_FILE).unwrap_or(0)), 0);
    write_opt_in(&dir, HIDE_SLIDE_FILE, 0);
    assert_eq!(read_opt_in(&dir, HIDE_SLIDE_FILE), None);
    assert!(!dir.join(HIDE_SLIDE_FILE).exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn toast_mode_choice_round_trips_and_is_cleared_on_reset() {
    let (labels, sel) = choices(34);
    assert_eq!(labels, ["Авто", "Всегда", "Выкл."]);
    assert!(sel.is_some_and(|i| i < 3));
    assert_eq!(sections::toast_mode_index(0), 0);
    assert_eq!(sections::toast_mode_index(2), 1);
    assert_eq!(sections::toast_mode_index(1), 2);
    assert_eq!(sections::toast_mode_index(99), 2);
    assert_eq!(sections::toast_mode_value(0), 0);
    assert_eq!(sections::toast_mode_value(1), 2);
    assert_eq!(sections::toast_mode_value(2), 1);
    let dir = std::env::temp_dir().join(format!("wr_toast_mode_opt_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    write_opt_in(&dir, sections::NO_TOASTS_FILE, sections::toast_mode_value(1));
    assert_eq!(read_opt_in(&dir, sections::NO_TOASTS_FILE), Some(2));
    write_opt_in(&dir, sections::NO_TOASTS_FILE, sections::toast_mode_value(2));
    assert_eq!(read_opt_in(&dir, sections::NO_TOASTS_FILE), Some(1));
    write_opt_in(&dir, sections::NO_TOASTS_FILE, sections::toast_mode_value(0));
    assert_eq!(read_opt_in(&dir, sections::NO_TOASTS_FILE), None);
    assert!(!dir.join(sections::NO_TOASTS_FILE).exists());
    let _ = std::fs::remove_dir_all(&dir);
    assert!(editors::extra_choices(34).is_none());
    assert!(include_str!("editors.rs").contains("\"topbar-no-toasts.txt\""));
}

#[test]
fn hide_slide_choice_id_is_unique_and_cleared_on_reset() {
    use std::collections::HashSet;
    let (list, sel) = choices(29);
    assert_eq!(list, ["Обычная", "Быстрая", "Выкл."]);
    assert!(sel.is_some_and(|i| i < 3));
    // Choice 29 must not collide with any other BarOpt choice ID in sections, editors, or enhancements.
    let mut seen = HashSet::new();
    for view in [cards::TopbarView::Island, cards::TopbarView::Position, cards::TopbarView::Buttons, cards::TopbarView::Windows, cards::TopbarView::Shots, cards::TopbarView::Clock, cards::TopbarView::More, cards::TopbarView::Enhancements] {
        for row in sections::rows_for(view) {
            let inner = match row { Row::Hint(r, _) => *r, other => other };
            if let Row::Cycle(_, _, Op::BarOpt(id)) = inner {
                assert!(seen.insert(id), "duplicate BarOpt id {id}");
            }
        }
    }
    assert!(editors::extra_choices(29).is_none());
    assert!(include_str!("editors.rs").contains("\"topbar-hide-slide.txt\""));
}

#[test]
fn combine_choice_offers_the_three_modes_and_the_old_toggle_is_gone() {
    let (labels, sel) = choices(35);
    assert_eq!(labels, ["Выкл. (объединять)", "Заголовки", "Значки"]);
    assert!(sel.is_some_and(|i| i < 3));
    // The old switch is retired: flag 11 stays free, the file belongs to choice 35 and the reset list.
    assert!(!FLAGS.iter().any(|&(_, f, _)| f == "topbar-never-combine.txt"));
    let buttons = sections::rows_for(cards::TopbarView::Buttons);
    assert!(buttons.iter().any(|r| matches!(r, Row::Hint(inner, _) if matches!(inner.as_ref(), Row::Cycle(_, _, Op::BarOpt(35))))));
    assert!(!buttons.iter().any(|r| matches!(r, Row::Hint(inner, _) if matches!(inner.as_ref(), Row::Switch(_, _, Op::BarFlag(11))))));
    assert!(include_str!("editors.rs").contains("\"topbar-never-combine.txt\""));
}

#[test]
fn power_confirm_flag_is_unique_and_inverted() {
    let mut seen = std::collections::HashSet::new();
    for &(id, _, _) in FLAGS {
        assert!(seen.insert(id), "duplicate flag id {id}");
    }
    assert!(FLAGS.contains(&(87, "topbar-no-power-confirm.txt", true)));
}

#[test]
fn plain_flags_stay_out_of_the_numbers_handled_on_their_own() {
    let mut seen = std::collections::HashSet::new();
    for &(id, file, _) in FLAGS {
        assert!(seen.insert(id), "{file}: {id} is used twice");
        let id = id as u8;
        assert!(!(START_POWER_FLAG_BASE..=96).contains(&id) && id != tiler::FLAG, "{file}: {id} is taken");
    }
    assert!(FLAGS.contains(&(99, "topbar-join-copies.txt", false)));
}

#[test]
fn start_logo_choices_match_persisted_values() {
    let (labels, _) = choices(30);
    assert_eq!(labels, vec!["Как в теме", "Windows 10", "Windows 11", "Свой…"]);
    assert_eq!(sections::start_logo_index(0), 0);
    assert_eq!(sections::start_logo_index(1), 1);
    assert_eq!(sections::start_logo_index(2), 2);
    assert_eq!(sections::start_logo_index(3), 3);
    assert_eq!(sections::start_logo_index(4), 0);
    assert_eq!(sections::start_logo_index(u32::MAX), 0);
    let dir = std::env::temp_dir().join(format!("wr_start_logo_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    write_opt_in(&dir, "topbar-start-icon.txt", 1);
    assert_eq!(read_opt_in(&dir, "topbar-start-icon.txt"), Some(1));
    write_opt_in(&dir, "topbar-start-icon.txt", 2);
    assert_eq!(read_opt_in(&dir, "topbar-start-icon.txt"), Some(2));
    write_opt_in(&dir, "topbar-start-icon.txt", 0);
    assert_eq!(read_opt_in(&dir, "topbar-start-icon.txt"), None);
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn classic_flyout_and_calendar_flags_exist_default_off_and_reset() {
    let want = [
        (88usize, "topbar-classic-flyouts.txt"),
        (80, "topbar-cal-clock.txt"),
        (81, "topbar-cal-no-reminders.txt"),
        (82, "topbar-cal-no-notifs.txt"),
    ];
    for (id, file) in want {
        assert!(FLAGS.contains(&(id, file, false)), "missing or inverted flag ({id}, {file})");
    }
    let buttons = sections::rows_for(cards::TopbarView::Buttons);
    assert!(buttons.iter().any(|r| matches!(r, Row::Hint(inner, _) if matches!(inner.as_ref(), Row::Switch(_, _, Op::BarFlag(88))))));
    let clock = sections::rows_for(cards::TopbarView::Clock);
    for id in [80u8, 81, 82] {
        assert!(clock.iter().any(|r| matches!(r, Row::Switch(_, _, Op::BarFlag(x)) if *x == id)), "missing clock toggle {id}");
    }
}

#[test]
fn bar_hibernate_flag_is_unique_inverted_persists_and_resets() {
    let mut seen = std::collections::HashSet::new();
    for &(id, _, _) in FLAGS {
        assert!(seen.insert(id), "duplicate flag id {id}");
    }
    assert!(FLAGS.contains(&(98, "topbar-no-bar-hibernate.txt", true)));
    assert!(!(START_POWER_FLAG_BASE..=96).contains(&98));
    assert_ne!(98, tiler::FLAG);
    assert!(editors::extra_flag_state(98).is_none());
    let buttons = sections::rows_for(cards::TopbarView::Buttons);
    assert!(buttons.iter().any(|r| matches!(r, Row::Switch(_, _, Op::BarFlag(98)))));
    // Reset in editors.rs deletes every file in FLAGS.
    assert!(include_str!("editors.rs").contains("for &(_, f, _) in FLAGS"));
    let dir = std::env::temp_dir().join(format!("wr_bar_hibernate_opt_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    assert_eq!(read_opt_in(&dir, "topbar-no-bar-hibernate.txt"), None);
    write_opt_in(&dir, "topbar-no-bar-hibernate.txt", 1);
    assert_eq!(read_opt_in(&dir, "topbar-no-bar-hibernate.txt"), Some(1));
    // Independent of Start menu power bitmask.
    assert!(start_power_shown_in(&dir, 4));
    write_opt_in(&dir, "topbar-no-bar-hibernate.txt", 0);
    assert_eq!(read_opt_in(&dir, "topbar-no-bar-hibernate.txt"), None);
    assert!(!dir.join("topbar-no-bar-hibernate.txt").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn island_opacity_choice_id_is_unique_round_trips_and_resets() {
    let (labels, _) = choices(31);
    assert_eq!(labels, ["Как у панели", "100 %", "85 %", "70 %", "55 %", "40 %", "0 %"]);
    let island_rows = sections::rows_for(cards::TopbarView::Island);
    assert!(island_rows.iter().any(|r| matches!(r, Row::Hint(inner, _) if matches!(inner.as_ref(), Row::Cycle(_, _, Op::BarOpt(31))))));
    assert!(include_str!("editors.rs").contains("\"topbar-island-opacity.txt\""));

    // Pure encoding, index mapping, and independent resolution.
    assert_eq!(editors::island_opacity_index(0), Some(0));
    assert_eq!(editors::island_opacity_index(101), Some(1));
    assert_eq!(editors::island_opacity_index(1), Some(6));
    assert_eq!(editors::island_opacity_index(51), None); // custom 50%
    assert_eq!(editors::resolve_island_opacity(0, 0, false), 40);
    assert_eq!(editors::resolve_island_opacity(0, 101, false), 100);
    assert_eq!(editors::resolve_island_opacity(100, 1, false), 0);
    assert_eq!(editors::resolve_island_opacity(100, 56, true), 55);

    // File persistence round-trip (0 deletes file, non-zero writes).
    let dir = std::env::temp_dir().join(format!("wr_island_opacity_opt_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    assert_eq!(read_opt_in(&dir, editors::ISLAND_OPACITY_FILE), None);
    write_opt_in(&dir, editors::ISLAND_OPACITY_FILE, editors::encode_island_opacity(Some(100)));
    assert_eq!(read_opt_in(&dir, editors::ISLAND_OPACITY_FILE), Some(101));
    write_opt_in(&dir, editors::ISLAND_OPACITY_FILE, editors::encode_island_opacity(Some(0)));
    assert_eq!(read_opt_in(&dir, editors::ISLAND_OPACITY_FILE), Some(1));
    write_opt_in(&dir, editors::ISLAND_OPACITY_FILE, editors::encode_island_opacity(None));
    assert_eq!(read_opt_in(&dir, editors::ISLAND_OPACITY_FILE), None);
    assert!(!dir.join(editors::ISLAND_OPACITY_FILE).exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn island_size_choice_id_is_unique_round_trips_and_resets() {
    let (labels, _) = choices(36);
    assert_eq!(labels, ["80%", "100%", "125%", "150%", "180%"]);
    let island_rows = sections::rows_for(cards::TopbarView::Island);
    assert!(island_rows.iter().any(|r| matches!(r, Row::Hint(inner, _) if matches!(inner.as_ref(), Row::Cycle(_, _, Op::BarOpt(36))))));
    assert!(include_str!("editors.rs").contains("ISLAND_SIZE_FILE"));
    assert_eq!(editors::island_size_percent(0), 100);
    assert_eq!(editors::island_size_percent(1), 80);
    assert_eq!(editors::island_size_percent(4), 180);

    let dir = std::env::temp_dir().join(format!("wr_island_size_opt_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    assert_eq!(read_opt_in(&dir, editors::ISLAND_SIZE_FILE), None);
    write_opt_in(&dir, editors::ISLAND_SIZE_FILE, 3);
    assert_eq!(read_opt_in(&dir, editors::ISLAND_SIZE_FILE), Some(3));
    write_opt_in(&dir, editors::ISLAND_SIZE_FILE, 0);
    assert_eq!(read_opt_in(&dir, editors::ISLAND_SIZE_FILE), None);
    assert!(!dir.join(editors::ISLAND_SIZE_FILE).exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn bar_monitor_follows_the_main_one_until_a_display_is_picked() {
    let devices = [r"\\.\DISPLAY1".to_string(), r"\\.\DISPLAY2".to_string()];
    let index = |stored| editors::bar_monitor_index(stored, &devices);
    assert_eq!([index(""), index(r"\\.\DISPLAY9"), index("\\\\.\\DISPLAY2\r\n")], [0, 0, 2]); // none, unplugged, picked
    assert_eq!(editors::bar_monitor_text(0, &devices), None); // "Main monitor" keeps no file
    assert_eq!(editors::bar_monitor_text(2, &devices), Some(&devices[1]));
    assert_eq!(choices(33).0[0], "Основной монитор");
    assert!(sections::rows_for(cards::TopbarView::Windows).iter().any(|r| matches!(r, Row::Cycle(_, _, Op::BarOpt(33)))));
}

#[test]
fn wheel_brightness_flag_is_unique_defaults_off_persists_and_resets() {
    let mut seen = std::collections::HashSet::new();
    for &(id, _, _) in FLAGS {
        assert!(seen.insert(id), "duplicate flag id {id}");
    }
    assert!(FLAGS.contains(&(104, "topbar-wheel-brightness.txt", false)));
    assert!(!(START_POWER_FLAG_BASE..=96).contains(&104));
    assert_ne!(104, tiler::FLAG);
    assert!(editors::extra_flag_state(104).is_none());
    let dir = std::env::temp_dir().join(format!("wr_wheel_bright_opt_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    assert_eq!(read_opt_in(&dir, "topbar-wheel-brightness.txt"), None);
    write_opt_in(&dir, "topbar-wheel-brightness.txt", 1);
    assert_eq!(read_opt_in(&dir, "topbar-wheel-brightness.txt"), Some(1));
    write_opt_in(&dir, "topbar-wheel-brightness.txt", 0);
    assert_eq!(read_opt_in(&dir, "topbar-wheel-brightness.txt"), None);
    assert!(!dir.join("topbar-wheel-brightness.txt").exists());
    let _ = std::fs::remove_dir_all(&dir);
    let windows = sections::rows_for(cards::TopbarView::Windows);
    assert!(windows.iter().any(|r| matches!(r, Row::Hint(inner, _) if matches!(inner.as_ref(), Row::Switch(_, _, Op::BarFlag(104))))));
    // Reset action 6 iterates FLAGS to remove every flag file.
    assert!(include_str!("editors.rs").contains("for &(_, f, _) in FLAGS"));
}

#[test]
fn double_win_guard_defaults_off_and_appears_in_windows() {
    use winrust_common::startmenu;
    assert!(FLAGS.contains(&(112, startmenu::IGNORE_DOUBLE_WIN_FILE, false)));
    let windows = sections::rows_for(cards::TopbarView::Windows);
    assert!(windows.iter().any(|r| matches!(r, Row::Hint(inner, hint)
        if hint == startmenu::ignore_double_win_hint() && matches!(inner.as_ref(),
            Row::Switch(label, _, Op::BarFlag(112)) if label == startmenu::ignore_double_win_label()))));
}

#[test]
fn win_snap_flag_is_unique_defaults_off_and_in_windows_section() {
    assert_eq!(FLAGS.iter().filter(|f| f.0 == 105).count(), 1);
    assert_eq!(FLAGS.iter().filter(|f| f.1 == "topbar-win-snap.txt").count(), 1);
    assert!(FLAGS.contains(&(105, "topbar-win-snap.txt", false)));
    assert!(!(START_POWER_FLAG_BASE..=96).contains(&105));
    assert_ne!(105, tiler::FLAG);
    assert!(editors::extra_flag_state(105).is_none());
    let windows = sections::rows_for(cards::TopbarView::Windows);
    assert!(windows.iter().any(|r| matches!(r, Row::Switch(_, _, Op::BarFlag(105)))));
}

#[test]
fn vram_widget_flag_is_unique_defaults_off_persists_and_resets() {
    let mut seen = std::collections::HashSet::new();
    for &(id, _, _) in FLAGS {
        assert!(seen.insert(id), "duplicate flag id {id}");
    }
    assert!(FLAGS.contains(&(107, "topbar-widget-vram.txt", false)));
    assert!(!(START_POWER_FLAG_BASE..=96).contains(&107));
    assert_ne!(107, tiler::FLAG);
    assert!(editors::extra_flag_state(107).is_none());
    let buttons = sections::rows_for(cards::TopbarView::Buttons);
    assert!(buttons.iter().any(|r| matches!(r, Row::Switch(_, _, Op::BarFlag(107)))));
    let dir = std::env::temp_dir().join(format!("wr_vram_opt_test_{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    assert_eq!(read_opt_in(&dir, "topbar-widget-vram.txt"), None);
    write_opt_in(&dir, "topbar-widget-vram.txt", 1);
    assert_eq!(read_opt_in(&dir, "topbar-widget-vram.txt"), Some(1));
    write_opt_in(&dir, "topbar-widget-vram.txt", 0);
    assert_eq!(read_opt_in(&dir, "topbar-widget-vram.txt"), None);
    assert!(!dir.join("topbar-widget-vram.txt").exists());
    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn opaque_maximized_flag_is_unique_defaults_off_and_exposed_on_taskbar_page() {
    let mut seen = std::collections::HashSet::new();
    for &(id, _, _) in FLAGS {
        assert!(seen.insert(id), "duplicate flag id {id}");
    }
    assert!(FLAGS.contains(&(109, "topbar-opaque-maximized.txt", false)));
    assert!(!(START_POWER_FLAG_BASE..=96).contains(&109));
    assert_ne!(109, tiler::FLAG);
    assert!(editors::extra_flag_state(109).is_none());
    let taskbar = sections::rows_for(cards::TopbarView::Taskbar);
    assert!(taskbar.iter().any(|r| matches!(r, Row::Hint(inner, _) if matches!(inner.as_ref(), Row::Switch(_, _, Op::BarFlag(109))))));
}

#[test]
fn no_tray_line_flag_is_unique_defaults_off_and_exposed_on_taskbar_page() {
    let mut seen = std::collections::HashSet::new();
    for &(id, _, _) in FLAGS {
        assert!(seen.insert(id), "duplicate flag id {id}");
    }
    assert!(FLAGS.contains(&(110, "topbar-no-tray-line.txt", false)));
    assert!(!(START_POWER_FLAG_BASE..=96).contains(&110));
    assert_ne!(110, tiler::FLAG);
    assert!(editors::extra_flag_state(110).is_none());
    let taskbar = sections::rows_for(cards::TopbarView::Taskbar);
    assert!(taskbar.iter().any(|r| matches!(r, Row::Hint(inner, _) if matches!(inner.as_ref(), Row::Switch(_, _, Op::BarFlag(110))))));
}
