//! Bar settings rows: windows/notifications, Dynamic Island, language, bar menu, and reset.

use super::*;

pub(super) unsafe fn windows_rows() -> Vec<Row> {
    use i18n::style as st;
    let group_clicks = [
        (0u32, tr!("topbar.default_2").to_string()),
        (1, tr!("topbar.minimize").to_string()),
        (2, tr!("topbar.cycle").to_string()),
    ];
    let [normal, short, long] = delay_names();
    // the monitor of the main bar: the primary one, whichever that is (no choice stored), then one chip per monitor
    let mut devs = vec![String::new()];
    let mut mons = vec![(0u32, tr!("topbar.main_monitor").to_string())];
    for (i, (dev, r, _)) in unsafe { crate::barmon::all() }.into_iter().enumerate() {
        devs.push(dev);
        mons.push((i as u32 + 1, format!("{} — {} × {}", i + 1, r[2] - r[0], r[3] - r[1]))); // short: four chips fit the row
    }
    let cur = crate::barmon::chosen().and_then(|c| devs.iter().position(|d| *d == c)).unwrap_or(0) as u32;
    let dev_row = devs.clone();
    let bar_mon = choice(tr!("topbar.bar_s_monitor"), &mons, cur, move |v| {
        let dev = dev_row.get(v as usize).cloned().unwrap_or_default();
        crate::barmon::set_chosen(&dev);
        crate::refresh_windows();
        crate::island::update();
        relook(true);
    });
    let mut v = vec![
    head(tr!("topbar.windows")),
    toggle(tr!("topbar.drag_a_window_to_a_screen_edge_to_snap_i"), crate::opt(Opt::NoDragSnap) == 0, || flip(Opt::NoDragSnap)),
    toggle(tr!("topbar.use_windows_snapping"), crate::opt(Opt::WinSnap) != 0, || { flip(Opt::WinSnap); relook(false); }),
    toggle(tr!("topbar.snap_to_screen_edges_and_to_each_other"), crate::stick(), || crate::set_stick(!crate::stick())),
    Row::new(tr!("topbar.tile_the_open_windows"), Kind::Action, |_| {
        DestroyWindow(WIN.get()); // an action on the windows: this one gets out of the way, as the menu did
        tile_windows();
    })
    .hint(i18n::shortcuts::get(i18n::shortcuts::Action::BarTile).display()),
    toggle(tr!("topbar.tile_windows_automatically"), crate::tiler::on(), || crate::tiler::command(crate::tiler::Command::Toggle as usize))
        .hint(i18n::shortcuts::get(i18n::shortcuts::Action::TilerToggle).display()),
    toggle(tr!("topbar.glow_around_the_active_tile"), crate::tiler::ringed(), || crate::tiler::set_ring(!crate::tiler::ringed())),
    toggle(tr!("topbar.coloured_border_on_always_on_top_windows"), crate::opt(Opt::NoAlwaysOnTopBorder) == 0, || { flip(Opt::NoAlwaysOnTopBorder); crate::always_on_top::sync_borders(); }),
    preferences::switch("BlockF1", tr!("topbar.block_f1_pressed_alone"), false),
    Row::new(tr!("topbar.explorer_notepad_7_zip_winrar_and_helppa"), Kind::Note, |_| {}),
    toggle(tr!("topbar.built_in_emoji_picker_win"), crate::opt(Opt::NoEmoji) == 0, || { flip(Opt::NoEmoji); if crate::opt(Opt::NoEmoji) != 0 { crate::emoji::close(); } }),
    toggle(tr!("topbar.the_bar_handles_the_volume_keys"), crate::opt(Opt::NoVolKeys) == 0, || flip(Opt::NoVolKeys)),
    toggle(tr!("topbar.win_1_9_0_open_the_bar_s_apps"), crate::opt(Opt::NoWinNum) == 0, || flip(Opt::NoWinNum))
        .hint(format!("Win+Shift+1…9,0 — {}", tr!("topbar.open_a_new_instance"))),
    toggle(i18n::startmenu::ignore_double_win_label(), crate::opt(Opt::IgnoreDoubleWin) != 0, || flip(Opt::IgnoreDoubleWin))
        .hint(i18n::startmenu::ignore_double_win_hint()),
    Row::new(tr!("topbar.keyboard_shortcuts"), Kind::Action, |_| {
        let _ = i18n::shortcuts::open_tool(None);
    })
    .hint("›"),
    head(tr!("topbar.several_monitors")),
    bar_mon,
    toggle(tr!("topbar.a_bar_on_every_monitor"), second::enabled(), || {
        second::set_enabled(!second::enabled());
        relook(true);
    }),
    toggle(tr!("topbar.each_bar_shows_only_its_monitor_s_window"), crate::opt(Opt::OwnMonitor) != 0, || flip(Opt::OwnMonitor)),
    ];
    // what the other monitors' bars leave out: only while there are such bars
    if second::enabled() {
        v.extend([
            toggle(tr!("topbar.start_button_on_other_monitors"), crate::opt(Opt::SecondNoStart) == 0, || {
                flip(Opt::SecondNoStart);
                second::invalidate();
            }),
            toggle(tr!("topbar.search_button_on_other_monitors"), crate::opt(Opt::SecondNoSearch) == 0, || {
                flip(Opt::SecondNoSearch);
                second::invalidate();
            }),
            toggle(tr!("topbar.unopened_pinned_apps_on_other_monitors"), crate::opt(Opt::SecondNoPins) == 0, || {
                flip(Opt::SecondNoPins);
                second::invalidate();
            }),
            toggle(tr!("topbar.tray_icons_and_overflow_on_other_monitor"), crate::opt(Opt::SecondNoTray) == 0, || {
                flip(Opt::SecondNoTray);
                second::invalidate();
            }),
            toggle(tr!("topbar.clock_on_other_monitors"), crate::opt(Opt::SecondNoClock) == 0, || {
                flip(Opt::SecondNoClock);
                second::invalidate();
            }),
            toggle(tr!("topbar.widgets_on_other_monitors"), crate::opt(Opt::SecondNoWidgets) == 0, || {
                flip(Opt::SecondNoWidgets);
                second::invalidate();
            }),
        ]);
    }
    v.push(choice(tr!("topbar.clicking_an_app_on_a_monitor_s_bar"), &[
        (0u32, tr!("topbar.as_usual").to_string()),
        (1, tr!("topbar.open_it_here").to_string()),
        (2, tr!("topbar.open_or_bring_it_here").to_string()),
    ], crate::opt(Opt::OpenHere), |v| crate::set_opt(Opt::OpenHere, v)));
    v.push(toggle(tr!("topbar.alt_tab_shows_only_the_windows_of_its_mo"), st::alttab_per_monitor(), || st::set_alttab_per_monitor(!st::alttab_per_monitor())));
    // which monitor that is: only while Alt+Tab keeps to one
    if st::alttab_per_monitor() {
        v.push(toggle(tr!("topbar.alt_tab_uses_the_mouse_pointer_s_monitor"), crate::opt(Opt::AltTabPointer) != 0, || flip(Opt::AltTabPointer)));
    }
    v.extend([
    head(tr!("topbar.clicks_mouse")),
    toggle(tr!("topbar.clicking_a_button_with_several_windows_s"), crate::opt(Opt::MenuClick) == 0, || flip(Opt::MenuClick)).hint(if crate::opt(Opt::GroupClick) != 0 { tr!("topbar.default_mode_only") } else { "" }),
    choice(tr!("topbar.delay_before_previews_and_tips"), &[short, normal, long], crate::opt(Opt::PreviewDelay), |v| crate::set_opt(Opt::PreviewDelay, v)),
    preferences::switch("DragPreviews", tr!("topbar.drag_to_reorder_window_previews"), false),
    choice(tr!("topbar.grouped_icon_click"), &group_clicks, crate::opt(Opt::GroupClick), |v| crate::set_opt(Opt::GroupClick, v)),
    choice(tr!("topbar.middle_click_on_a_button"), &[
        (0u32, tr!("topbar.close_window").to_string()),
        (1, tr!("topbar.open_new_instance").to_string()),
        (2, tr!("topbar.do_nothing").to_string()),
    ], crate::opt(Opt::MidNew), |v| crate::set_opt(Opt::MidNew, v)),
    choice(tr!("topbar.wheel_over_a_button"), &[
        (0u32, tr!("topbar.wheel_off").to_string()),
        (2, tr!("topbar.wheel_minimize_original").to_string()),
        (1, tr!("topbar.wheel_max_restore_min").to_string()),
    ], crate::wheel_window_mode() as u32, |v| crate::set_opt(Opt::WheelWindow, v)),
    toggle(tr!("topbar.wheel_cycle_windows"), crate::opt(Opt::NoWheelCycle) == 0, || flip(Opt::NoWheelCycle)).hint(tr!("topbar.wheel_cycle_windows_hint")),
    toggle(tr!("topbar.wheel_changes_the_volume_only_over_the_s"), crate::opt(Opt::WheelVolIcon) != 0, || flip(Opt::WheelVolIcon)),
    toggle(tr!("topbar.wheel_on_the_left_half_of_the_bar_change"), crate::opt(Opt::WheelBright) != 0, || flip(Opt::WheelBright)).hint(tr!("topbar.right_half_adjusts_volume_on_a_side_bar")),
    choice(tr!("topbar.cancel_a_drag"), &[
        (0, tr!("topbar.right_button").to_string()),
        (1, tr!("topbar.middle_button").to_string()),
        (2, tr!("topbar.off_8").to_string()),
    ], crate::opt(Opt::DragCancel), |v| crate::set_opt(Opt::DragCancel, v)).hint(tr!("topbar.while_something_is_dragged_over_the_bar")),
    toggle(tr!("topbar.end_process_in_the_app_menu"), crate::opt(Opt::NoKill) == 0, || flip(Opt::NoKill)),
    toggle(i18n::barmenu::end_confirm_label(), crate::opt(Opt::SkipEndConfirm) == 0, || flip(Opt::SkipEndConfirm))
        .hint(i18n::barmenu::end_confirm_hint()),
    head("Alt+Tab"),
    toggle(tr!("topbar.large_alt_tab_cards"), crate::opt(Opt::BigAltTab) != 0, || flip(Opt::BigAltTab)),
    toggle(tr!("topbar.alt_tab_hovering_picks_a_window"), crate::opt(Opt::NoAltHover) == 0, || flip(Opt::NoAltHover)),
    head(tr!("topbar.file_manager_rename")),
    preferences::switch("SkipExtensionWarning", tr!("topbar.skip_the_file_extension_warning"), false),
    head(tr!("topbar.file_manager_folder_sizes")),
    choice(tr!("topbar.folder_size_calculation"),
        &[(0, tr!("topbar.without_everything").into()), (1, tr!("topbar.with_everything").into())],
        u32::from(preferences::get("IndexSizes", 0) == 1), |v| preferences::put("IndexSizes", v)).preference("IndexSizes"),
    Row::new(tr!("topbar.if_the_index_is_unavailable_winrust_uses"), Kind::Note, |_| {}),
    preferences::switch("MixedBySize", tr!("topbar.sort_files_and_folders_together_by_size"), false),
    head(tr!("topbar.file_manager_folder_dates")),
    choice(tr!("topbar.folder_date"),
        &[(0, tr!("topbar.off_9").into()),
          (1, tr!("topbar.display_only").into()),
          (2, tr!("topbar.write_to_disk").into())],
        preferences::get("FolderDateMode", 0), |v| preferences::put("FolderDateMode", v)).preference("FolderDateMode"),
    Row::new(tr!("topbar.use_the_newest_file_in_each_subtree_only"), Kind::Note, |_| {}),
    choice(tr!("topbar.folder_date_source"),
        &[(0, tr!("topbar.without_everything").into()), (1, tr!("topbar.with_everything").into())],
        u32::from(preferences::get("IndexDates", 0) == 1), |v| preferences::put("IndexDates", v)).preference("IndexDates"),
    choice(tr!("topbar.process_fewer_than_this_many_folders"), &[25, 50, 100, 200].map(|v| (v, v.to_string())),
        preferences::get("FolderLimit", 100), |v| preferences::put("FolderLimit", v)).preference("FolderLimit"),
    choice(tr!("topbar.recheck_interval_s"), &[10, 30, 60, 120].map(|v| (v, v.to_string())),
        preferences::get("FolderCooldown", 30), |v| preferences::put("FolderCooldown", v)).preference("FolderCooldown"),
    head(tr!("topbar.file_manager_paste_from_clipboard")),
    preferences::switch("PasteText", tr!("topbar.paste_text_as_a_utf_8_file"), false),
    preferences::switch("PasteImage", tr!("topbar.paste_images_as_png"), false),
    preferences::switch("DetectFormat", tr!("topbar.detect_pasted_text_format"), true),
    preferences::switch("RenamePasted", tr!("topbar.rename_after_pasting"), true),
    head(tr!("topbar.notifications")),
    choice(tr!("topbar.pop_up_by_the_clock"),
        &[(0u32, tr!("topbar.auto_3").into()),
          (2u32, tr!("topbar.always_2").into()),
          (1u32, tr!("topbar.off_10").into())],
        match crate::toast_mode_from_opt(crate::opt(Opt::NoToasts)) { crate::ToastMode::Auto => 0, crate::ToastMode::Always => 2, crate::ToastMode::Off => 1 },
        |val| { crate::set_opt(Opt::NoToasts, val); crate::notify_ui::on_theme_changed(); })
        .hint(tr!("topbar.auto_pauses_banners_while_explorer_or_wi")),
    ]);
    if crate::toast_enabled(crate::opt(Opt::NoToasts)) {
        let sides = [(0u32, tr!("topbar.right_2").into()), (1u32, tr!("topbar.left_2").into())];
        v.push(choice(tr!("topbar.notification_position"), &sides, crate::opt(Opt::NotifySide).min(1), |val| { crate::set_opt(Opt::NotifySide, val); crate::notify_ui::on_theme_changed(); }));
    }
    if crate::toast_enabled(crate::opt(Opt::NoToasts)) && crate::BAT.get().0 >= 0 {
        v.push(toggle(tr!("topbar.warn_when_the_battery_is_low"), crate::opt(Opt::NoLowBattery) == 0, || flip(Opt::NoLowBattery)).hint(tr!("topbar.at_15_and_10_without_explorer")));
    }
    v
}

/// The choices of a delay: 0 normal, 1 short, 2 long.
fn delay_names() -> [(u32, String); 3] {
    [(0u32, tr!("topbar.normal_4").to_string()), (1, tr!("topbar.short").to_string()), (2, tr!("topbar.long").to_string())]
}

pub(super) unsafe fn island_rows() -> Vec<Row> {
    let shapes = [(0u32, tr!("topbar.island_floating").to_string()), (1, tr!("topbar.notch_on_the_edge").to_string())];
    let rests = [(0u32, tr!("topbar.a_tiny_line").to_string()), (1, tr!("topbar.nothing").to_string()), (2, tr!("topbar.the_clock").to_string())];
    let speeds = [(0u32, tr!("topbar.normal_5").to_string()), (1, tr!("topbar.fast_2").to_string()), (2, tr!("topbar.slow").to_string())];
    let delays = delay_names();
    let sizes = island::SIZES.map(|(id, percent)| (id, format!("{percent}%")));
    let texts: Vec<_> = [75u32, 85, 100, 110, 125, 140, 150].into_iter().map(|v| (v, pct(v))).collect();
    let widths = [(400u32, "400 px".to_string()), (0, "680 px".to_string()), (960, "960 px".to_string()), (1200, "1200 px".to_string())];
    let mut opacities = vec![(0u32, tr!("topbar.follow_taskbar").to_string())];
    opacities.extend(i18n::style::OPACITIES.into_iter().map(|v| (island::encode_island_opacity(Some(v)), pct(v))));
    let cur_opacity = island::encode_island_opacity(island::decode_island_opacity(crate::opt(Opt::IslandOpacity)));
    vec![
        head(tr!("topbar.island")),
        toggle(tr!("topbar.show_at_the_top_of_the_screen"), crate::opt(Opt::Island) != 0, || {
            // IslandQuiet stays as it is: 0 follows this switch, so an island switched off is silent too (#3417)
            flip(Opt::Island);
            island::update();
        }),
        toggle(tr!("topbar.show_on_all_monitors"), crate::opt(Opt::IslandAllScreens) != 0, || {
            flip(Opt::IslandAllScreens);
            island::update();
        }),
        toggle(tr!("topbar.click_the_track_to_open_its_player"), crate::opt(Opt::IslandNoOpen) == 0, || {
            flip(Opt::IslandNoOpen);
            island::update();
        }),
        choice(tr!("topbar.shape"), &shapes, crate::opt(Opt::IslandNotch), |v| { crate::set_opt(Opt::IslandNotch, v); island::update(); }),
        choice(tr!("topbar.when_idle"), &rests, crate::opt(Opt::IslandRest), |v| { crate::set_opt(Opt::IslandRest, v); island::update(); }),
        choice(tr!("topbar.island_size"), &sizes, crate::opt(Opt::IslandSize), |v| { crate::set_opt(Opt::IslandSize, v); island::update(); }),
        choice(tr!("topbar.island_text_size"), &texts, island::island_font_pct(), |v| { crate::set_opt(Opt::IslandFontPct, if v == 100 { 0 } else { v }); island::update(); }),
        choice(tr!("topbar.island_opacity"), &opacities, cur_opacity, |v| { crate::set_opt(Opt::IslandOpacity, v); island::update(); }),
        head(tr!("topbar.alerts_stats")),
                toggle(tr!("topbar.show_brief_alerts_for_volume_brightness"), island::hud_on(), || {
                    crate::set_opt(Opt::IslandQuiet, if island::hud_on() { 1 } else { 2 });
            island::update();
        }),
                choice(tr!("topbar.alert_size"), &sizes, crate::opt(Opt::IslandAlertSize), |value| {
                    crate::set_opt(Opt::IslandAlertSize, value);
                    island::preview_size(value);
                }),
        toggle(tr!("topbar.claude_code_status_and_permissions_in_th"), crate::agent::hooks::installed(), || {
            crate::agent::switch(!crate::agent::hooks::installed());
            island::update();
        }).hint(tr!("topbar.adds_hooks_to_claude_code_s_settings_jso")),
        toggle(tr!("topbar.show_the_processor_memory_and_network"), crate::opt(Opt::IslandStats) != 0, || {
            flip(Opt::IslandStats);
            island::update();
        }),
        toggle(tr!("topbar.show_mod_widgets_on_the_taskbar"), crate::opt(Opt::NoBarModWidgets) == 0, || {
            flip(Opt::NoBarModWidgets);
            crate::widgets::clear_slots();
            InvalidateRect(BAR.load(Relaxed) as HWND, null(), 0);
            second::invalidate();
        }),
        toggle(tr!("topbar.show_mod_widgets_in_the_minimized_island"), crate::opt(Opt::NoIslandModCompact) == 0, || {
            flip(Opt::NoIslandModCompact);
            island::update();
        }),
        toggle(tr!("topbar.show_mod_widgets_in_the_expanded_island"), crate::opt(Opt::NoIslandModExpanded) == 0, || {
            flip(Opt::NoIslandModExpanded);
            island::update();
        }),
        choice(tr!("topbar.minimized_island_max_width"), &widths, crate::opt(Opt::IslandModMaxWidth), |v| { crate::set_opt(Opt::IslandModMaxWidth, v); island::update(); }),
        head(tr!("topbar.behavior")),
        choice(tr!("topbar.animation_speed"), &speeds, crate::opt(Opt::IslandSpeed), |v| crate::set_opt(Opt::IslandSpeed, v)),
        choice(tr!("topbar.delay_before_it_opens"), &delays, crate::opt(Opt::IslandDelay), |v| crate::set_opt(Opt::IslandDelay, v)),
        toggle(tr!("topbar.show_over_full_screen_apps_too"), crate::opt(Opt::IslandFullscreen) != 0, || {
            flip(Opt::IslandFullscreen);
            island::update();
        }),
        Row::new(tr!("topbar.rest_the_pointer_on_the_top_edge_of_the"), Kind::Note, |_| {}),
    ]
}

pub(super) unsafe fn language_rows() -> Vec<Row> {
    use i18n::Lang::*;
    let mut v = vec![head(tr!("topbar.the_language_of_every_winrust_program"))];
    v.extend([En, Ru, Ja, Pt, Zh, Cs, Es, De, Fr, Tr, ZhTw, Ko, Uk, Ar, Pl, Lo].into_iter().map(|l| {
        radio(l.name(), l == lang!(), move || {
            i18n::set_lang(l);
            InvalidateRect(BAR.load(Relaxed) as HWND, null(), 0);
        })
    }));
    v
}

pub(super) unsafe fn barmenu_rows() -> Vec<Row> {
    let op = i18n::style::bar_opacity();
    let entries = crate::barmenu::order();
    // the menu's own picture, edited where it stands: the chips sit on the rows of the menu itself
    let mut v = vec![head(tr!("topbar.the_menu_as_a_right_click_shows_it")).hint(tr!("topbar.remove_move_a_divider_over_the_row"))];
    v.push(Row::new(String::new(), Kind::MenuList, move |code| {
        // a chip of the picture: its row and its action packed together (the row × 4 + the action)
        let (e, a) = (code / 4, code % 4);
        let preview = crate::barmenu::shown(&crate::barmenu::order(), |_| true);
        let Some(&(item, _)) = preview.get(e) else { return };
        let mut entries = crate::barmenu::order();
        match a {
            0 => entries.retain(|en| !matches!(en, crate::barmenu::Entry::Item(x) if *x == item)),
            1 => _ = crate::barmenu::shifted(&mut entries, item, true),
            2 => _ = crate::barmenu::shifted(&mut entries, item, false),
            _ => _ = crate::barmenu::divided(&mut entries, item),
        }
        crate::barmenu::save(&entries);
    }));
    let hidden: Vec<crate::barmenu::Item> = crate::barmenu::CATALOG.iter().copied().filter(|i| !entries.iter().any(|e| matches!(e, crate::barmenu::Entry::Item(x) if x == i))).collect();
    if !hidden.is_empty() {
        v.push(head(tr!("topbar.not_in_the_menu")));
        for i in hidden {
            v.push(Row::new(crate::fly::menus::bar_menu_label(i, op), Kind::Action, move |_| {
                let mut entries = crate::barmenu::order();
                entries.push(crate::barmenu::Entry::Item(i));
                crate::barmenu::save(&entries);
            }).hint(tr!("topbar.click_to_put_it_back")));
        }
    }
    v.push(Row::new(tr!("topbar.reset_to_default"), Kind::Action, |_| {
        crate::barmenu::save(&crate::barmenu::default_order());
    }));
    v.push(toggle(tr!("topbar.keyboard_shortcuts_in_the_menu"), crate::opt(Opt::NoMenuHints) == 0, || flip(Opt::NoMenuHints)).hint(tr!("topbar.win_d_by_show_the_desktop_and_the_others")));
    v
}

pub(super) unsafe fn reset_rows() -> Vec<Row> {
    vec![
    head(tr!("topbar.defaults")),
    Row {
        confirm: true,
        ..Row::new(tr!("topbar.reset_everything_to_defaults"), Kind::Danger, |_| {
            super::reset::reset_everything();
        })
    },
]
}
