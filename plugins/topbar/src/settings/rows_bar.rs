//! Bar settings rows: position/size (section 2) and bar buttons (section 3).
use super::*;

pub(super) unsafe fn position_rows() -> Vec<Row> {
    use i18n::style::{self as st, Side};
    let sides: Vec<_> = [Side::Bottom, Side::Top, Side::Left, Side::Right].into_iter().map(|s| (s, side_name(s).to_string())).collect();
    let sizes: Vec<_> = st::BAR_SIZES.iter().map(|&n| (n, size_name(n).to_string())).collect();
    let icons: Vec<_> = [50u8, 60, 70, 80, 90, 100].into_iter().map(|v| (v, pct(v))).collect();
    let mut app_icons = vec![(0u32, tr!("topbar.auto").to_string())];
    app_icons.extend(crate::APP_ICON_SIZES.iter().map(|&v| (v, format!("{v} px"))));
    let system_icons: Vec<_> = crate::status::themes::NAMES.iter().enumerate().map(|(i, s)| (i as u32, s.to_string())).collect();
    let mut nav_icons = app_icons.clone();
    nav_icons[0].1 = tr!("topbar.use_icons").to_string();
    let nav = crate::opt(Opt::NavigationIconPx);
    let texts: Vec<_> = [85u32, 100, 110, 125].into_iter().map(|v| (v, pct(v))).collect();
    // room around the app icons (SPACING_AIR), narrowest first
    let spacings: Vec<(u32, String)> = [
        (1, tr!("topbar.tight")),
        (2, tr!("topbar.tighter")),
        (0, tr!("topbar.normal_2")),
        (3, tr!("topbar.wide")),
        (4, tr!("topbar.very_wide")),
    ].into_iter().map(|(v, n)| (v, n.to_string())).collect();
    let mut rows = vec![
        head(tr!("topbar.position")),
        Row::new(String::new(), Kind::PosPicker, move |k| {
            if let Some(&(s, _)) = sides.get(k) {
                st::set_side(s);
                refresh_buttons();
                second::invalidate();
                relook(true);
            }
        }),
        choice(tr!("topbar.hide_the_bar_until_needed"), &[
            (st::AutoHide::Off, tr!("topbar.off_3").to_string()),
            (st::AutoHide::Smart, tr!("topbar.under_windows").to_string()),
            (st::AutoHide::Always, tr!("topbar.always").to_string()),
        ], st::autohide_mode(), |m| {
            st::set_autohide_mode(m); // the reserved strip comes or goes with it
            relook(true);
        }),
    ];
    if crate::vert() {
        rows.insert(2, toggle(tr!("topbar.window_titles_on_the_side_bar"), crate::opt(Opt::SideTitles) != 0, || {
            flip(Opt::SideTitles);
            refresh_buttons();
            second::invalidate();
            relook(true);
        }).hint(tr!("topbar.the_bar_gets_wider_each_window_has_a_row")));
    }
    if st::autohide() {
        // 1 ms is "immediately" (0 in the file still means unset: the 2 s default); listed first
        let mut delays: Vec<(u32, String)> = vec![(1, tr!("topbar.immediately").to_string())];
        delays.extend([500u32, 1000, 2000, 5000].into_iter().map(|ms| (ms, trf!("topbar.s", ms as f32 / 1000.0))));
        rows.push(choice(tr!("topbar.when_hiding_is_on_hide_after"), &delays, match crate::opt(Opt::HideDelay) { 0 => 2000, v => v }, |ms| {
            crate::set_opt(Opt::HideDelay, if ms == 2000 { 0 } else { ms }); relook(true);
        }));
        rows.push(hide_slide_row());
    }
    rows.extend([
        head(tr!("topbar.size_spacing")),
        choice(tr!("topbar.bar_size"), &sizes, st::bar_size(), |n| { st::set_bar_size(n); relook(true); }),
        toggle(tr!("topbar.shrink_bar_to_fit_icons"), crate::opt(Opt::FitContent) != 0, || { flip(Opt::FitContent); relook(true); }),
        choice(tr!("topbar.space_between_icons"), &spacings, crate::opt(Opt::Spacing), |v| { crate::set_opt(Opt::Spacing, v); second::invalidate(); relook(true); }),
        choice(tr!("topbar.bar_text_size"), &texts, match crate::opt(Opt::FontPct) { 0 => 100, p => p }, |v| { crate::set_opt(Opt::FontPct, if v == 100 { 0 } else { v }); relook(false); }),
        head(tr!("topbar.icons_indicators")),
        choice(tr!("topbar.icons_2"), &icons, st::icon_size(), |v| {
            st::set_icon_size(v);
            reload_icons();
            second::invalidate();
            relook(false);
        }),
        choice(tr!("topbar.taskbar_button_icons"),
            &nav_icons, if crate::APP_ICON_SIZES.contains(&nav) { nav } else { 0 }, |v| {
                crate::set_opt(Opt::NavigationIconPx, v);
                second::invalidate();
                relook(false);
            }),
        start_logo_row(),
        choice(tr!("topbar.tray_icons"), &[
            (0u32, tr!("topbar.auto").to_string()),
            (16, "16 px".to_string()),
            (18, "18 px".to_string()),
            (20, "20 px".to_string()),
            (22, "22 px".to_string()),
        ], crate::opt(Opt::TrayIconPx), |v| {
            crate::set_opt(Opt::TrayIconPx, v);
            second::invalidate();
            let popup = TRAYFLY.get();
            if !popup.is_null() { InvalidateRect(popup, null(), 0); }
            relook(false);
        }),
        choice(tr!("topbar.app_icons"), &app_icons, crate::opt(Opt::AppIconPx), |v| {
            crate::set_opt(Opt::AppIconPx, v);
            reload_icons();
            refresh_buttons();
            second::invalidate();
            relook(false);
        }),
        toggle(tr!("topbar.icon_contrast_correction"), crate::opt(Opt::NoIconContrast) == 0, || {
            flip(Opt::NoIconContrast);
            second::invalidate();
            relook(false);
        }).hint(tr!("topbar.only_single_colour_icons_are_adjusted")),
        toggle(tr!("topbar.windows_10_app_buttons"), crate::opt(Opt::Win10Buttons) != 0, || {
            flip(Opt::Win10Buttons);
            second::invalidate();
            relook(false);
        }),
        choice(tr!("topbar.app_attention"), &[
            (0, tr!("topbar.steady").to_string()),
            (1, tr!("topbar.blink").to_string()),
            (2, tr!("topbar.off_4").to_string()),
        ], crate::opt(Opt::Attention), |v| crate::set_opt(Opt::Attention, v)),
        choice(tr!("topbar.running_app_mark"), &[
            (0, (if crate::paint::win10::enabled() { tr!("topbar.windows_10") } else { tr!("topbar.pill") }).to_string()),
            (1, tr!("topbar.dot").to_string()),
            (2, tr!("topbar.wide_2").to_string()),
            (3, tr!("topbar.none_2").to_string()),
        ], crate::opt(Opt::IndicatorStyle), |v| {
            crate::set_opt(Opt::IndicatorStyle, v);
            second::invalidate();
            relook(false);
        }),
        choice(tr!("topbar.system_icon_theme"), &system_icons, crate::opt(Opt::SystemIcons), |v| {
            crate::set_opt(Opt::SystemIcons, v);
            second::invalidate();
            relook(false);
        }),
        toggle(tr!("topbar.animate_the_battery_while_charging"), crate::opt(Opt::NoChargeAnim) == 0, || {
            flip(Opt::NoChargeAnim);
            relook(false);
        }),
    ]);
    if (st::autohide() && !matches!(st::style(), Style::Dock | Style::Mac)) || (!matches!(st::style(), Style::Dock | Style::Mac) && st::side() == Side::Bottom) || (crate::dock() && !crate::mac_dock() && !st::autohide()) {
        rows.push(head(tr!("topbar.floating_dock")));
    }
    if st::autohide() && !matches!(st::style(), Style::Dock | Style::Mac) {
        rows.push(toggle(tr!("topbar.floating_bar"), st::floating(), || {
            st::set_floating(!st::floating());
            relook(true);
        }));
    }
    // the floating dock works without auto-hide: windows keep the whole screen and the bar floats over them
    if !matches!(st::style(), Style::Dock | Style::Mac) && st::side() == Side::Bottom {
        rows.push(toggle(tr!("topbar.floating_dock_the_bar_floats_over_full_s"), crate::opt(Opt::FloatDock) != 0, || {
            flip(Opt::FloatDock);
            relook(true);
        }));
    }
    // Oxid has its own setting for this; a bar that hides keeps no space
    if crate::dock() && !crate::mac_dock() && !st::autohide() {
        rows.push(toggle(tr!("topbar.windows_stop_above_the_floating_dock"), crate::opt(Opt::DockSpace) != 0, || {
            flip(Opt::DockSpace);
            relook(true);
        }));
    }
    rows.extend(rows_panels::rows());
    rows
}

pub(super) fn hide_slide_row() -> Row {
    use crate::anim::SlideSpeed;
    choice(tr!("topbar.slide_animation"), &[
        (SlideSpeed::Normal, tr!("topbar.normal_3").to_string()),
        (SlideSpeed::Fast, tr!("topbar.fast").to_string()),
        (SlideSpeed::Off, tr!("topbar.off_5").to_string()),
    ], crate::anim::slide_speed(), |v| crate::set_opt(Opt::HideSlide, v as u32))
}

pub(super) unsafe fn buttons_rows() -> Vec<Row> {
    use i18n::style as st;
    let tb = |f: fn()| move || {
        f();
        relook(true);
    };
    let cpu = [
        (0, tr!("topbar.off_6").to_string()),
        (1, tr!("topbar.percent").to_string()),
        (2, tr!("topbar.graph").to_string()),
    ];
    let align = [(false, tr!("topbar.centered_like_windows_11").to_string()), (true, tr!("topbar.on_the_left_like_windows_10").to_string())];
    let start = [(false, tr!("topbar.with_the_app_buttons").to_string()), (true, tr!("topbar.on_its_own_in_the_corner").to_string())];
    let program = crate::start_program::chosen();
    let mut rows = vec![
        head(tr!("topbar.where_they_sit")),
        choice(tr!("topbar.app_buttons"), &align, st::align_left(), |on| {
            st::set_align_left(on);
            relook(true);
        }),
        choice(tr!("topbar.start_button"), &start, st::start_left(), |on| {
            st::set_start_left(on);
            relook(true);
        }),
        toggle(tr!("topbar.start_before_search_and_task_view"), crate::opt(Opt::StartFirst) != 0, tb(|| flip(Opt::StartFirst))),
        combine_row(),
        toggle(tr!("topbar.other_copies_of_a_pinned_program_join_it"), opt(Opt::JoinCopies) != 0, || {
            flip(Opt::JoinCopies);
            refresh_buttons();
        }).hint(tr!("topbar.for_example_the_installed_program_and_a")),
        head(tr!("topbar.start_menu")),
        toggle(tr!("topbar.hide_the_empty_search_box_in_start"), crate::opt(Opt::NoStartSearch) != 0, tb(|| {
            flip(Opt::NoStartSearch);
            crate::fly::preview_start_settings();
        })),
        toggle(tr!("topbar.pinned_apps_in_start"), crate::opt(Opt::NoStartPins) == 0, tb(|| {
            flip(Opt::NoStartPins);
            unsafe { crate::fly::pinned_page_option_changed() };
            crate::fly::preview_start_settings();
        })),
    ];
    rows.extend(start_power_rows());
    rows.extend([
        head(tr!("topbar.taskbar_buttons")),
        toggle(tr!("topbar.search_4"), crate::search_state().0, tb(|| flip(Opt::NoSearch))),
    ]);
    if crate::search_state().0 {
        rows.push(toggle(tr!("topbar.wide_search_field"), crate::search_state().1, tb(|| flip(Opt::SearchPill))));
    }
    let qhint = if crate::opt(Opt::NoNet) != 0 && crate::opt(Opt::NoSound) != 0 {
        tr!("topbar.both_hidden_quick_settings_stays_in_bar")
    } else {
        tr!("topbar.the_other_icon_still_opens_quick_setting")
    };
    rows.extend([
        toggle(tr!("topbar.task_view"), crate::taskview_shown(), tb(|| flip(Opt::NoTaskView))),
        toggle(tr!("topbar.restart_and_shut_down_buttons"), crate::power_shown(), tb(|| crate::set_power_shown(!crate::power_shown()))),
        toggle(tr!("topbar.hibernate_button_on_the_bar"), crate::opt(Opt::NoBarHibernate) == 0, tb(|| flip(Opt::NoBarHibernate))),
        {
            let orders = [[POW_R, POW_H, POW_S], [POW_R, POW_S, POW_H], [POW_H, POW_R, POW_S], [POW_H, POW_S, POW_R], [POW_S, POW_H, POW_R], [POW_S, POW_R, POW_H]];
            let cur_seq = orders[crate::opt(Opt::PowerOrder).min(5) as usize];
            let chips: Vec<String> = cur_seq.iter().map(|&k| crate::power_name(k).to_string()).collect();
            Row::new(tr!("topbar.power_button_order"), Kind::Choice(chips, None), move |slot| {
                let mut next = cur_seq; next.swap(slot.min(2), (slot.min(2) + 1) % 3);
                if let Some(pos) = orders.iter().position(|o| *o == next) { crate::set_opt(Opt::PowerOrder, pos as u32); relook(true); }
            }).hint(tr!("topbar.click_to_move_right"))
        },
        toggle(tr!("topbar.confirm_power_actions"), crate::power_confirm(), || flip(Opt::NoPowerConfirm)).hint(tr!("topbar.ask_before_shut_down_restart_sleep_and_h")),
        toggle(tr!("topbar.mod_store_banner_in_start"), crate::store_shown(), tb(|| flip(Opt::NoStore))),
        toggle(tr!("topbar.start_as_a_grid_like_windows_11"), crate::start_prefs::grid(), tb(|| flip(Opt::StartGrid))),
        toggle(tr!("topbar.two_column_start_like_windows_7"), crate::start_win7(), tb(|| { if !crate::win7() { flip(Opt::StartWin7); if crate::opt(Opt::StartWin7) != 0 { crate::set_opt(Opt::StartMetro, 0); } } })).hint(if crate::win7() { tr!("topbar.on_with_the_windows_7_style") } else { "" }),
        toggle(t!("Пуск в стиле Metro, как в Windows 8.1", "Metro Start, like Windows 8.1", ar: "قائمة ابدأ بأسلوب Metro، مثل Windows 8.1", ja: "Metro スタートメニュー (Windows 8.1 風)", pt: "Iniciar Metro, como no Windows 8.1", zh: "Metro 开始菜单，如同 Windows 8.1", cs: "Start Metro, jako ve Windows 8.1", es: "Inicio Metro, como en Windows 8.1", de: "Metro-Startmenü, wie Windows 8.1", fr: "Démarrer Metro, comme Windows 8.1", tr: "Windows 8.1 gibi Metro Başlat", tw: "Metro「開始」功能表，如同 Windows 8.1", ko: "Windows 8.1 스타일 Metro 시작 메뉴", uk: "Пуск у стилі Metro, як у Windows 8.1", pl: "Menu Start Metro, jak w Windows 8.1"), crate::start_metro(), tb(|| { if !crate::win7() { flip(Opt::StartMetro); if crate::opt(Opt::StartMetro) != 0 { crate::set_opt(Opt::StartWin7, 0); } } })).hint(if crate::win7() { t!("отключено стилем Windows 7", "off with the Windows 7 style", ar: "معطّل مع نمط Windows 7", ja: "Windows 7 スタイルでは無効", pt: "desativado com o estilo Windows 7", zh: "Windows 7 风格下已停用", cs: "vypnuto ve stylu Windows 7", es: "desactivado con el estilo Windows 7", de: "im Windows-7-Stil deaktiviert", fr: "désactivé avec le style Windows 7", tr: "Windows 7 stiliyle devre dışı", tw: "Windows 7 風格下已停用", ko: "Windows 7 스타일에서 꺼짐", uk: "вимкнено стилем Windows 7", pl: "wyłączone ze stylem Windows 7") } else { "" }),
        toggle(t!("Пуск Metro на весь экран", "Metro Start fullscreen", ar: "قائمة ابدأ Metro بملء الشاشة", ja: "Metro スタートを全画面表示", pt: "Iniciar Metro em tela cheia", zh: "全屏 Metro 开始菜单", cs: "Start Metro na celou obrazovku", es: "Inicio Metro a pantalla completa", de: "Metro-Startmenü im Vollbild", fr: "Démarrer Metro en plein écran", tr: "Tam ekran Metro Başlat", tw: "全螢幕 Metro「開始」功能表", ko: "Metro 시작 메뉴 전체 화면", uk: "Пуск Metro на весь екран", pl: "Menu Start Metro na pełnym ekranie"), crate::start_metro_full(), tb(|| { if !crate::win7() { let was_metro = crate::start_metro(); if !was_metro { crate::set_opt(Opt::StartWin7, 0); crate::set_opt(Opt::StartMetro, 1); } crate::set_opt(Opt::StartMetroFull, crate::next_metro_full_opt(was_metro, crate::opt(Opt::StartMetroFull))); } })).hint(t!("открывается на весь экран, как экран «Пуск» Windows 8.1", "opens across the whole monitor like the Windows 8.1 Start screen", ar: "يُفتح على كامل الشاشة مثل شاشة ابدأ في Windows 8.1", ja: "Windows 8.1 のスタート画面のようにモニター全体に表示します", pt: "abre em todo o monitor como a tela Iniciar do Windows 8.1", zh: "像 Windows 8.1 开始屏幕一样铺满整个显示器", cs: "otevře se přes celý monitor jako obrazovka Start ve Windows 8.1", es: "se abre en todo el monitor como la pantalla Inicio de Windows 8.1", de: "öffnet sich wie der Windows-8.1-Startbildschirm über den ganzen Monitor", fr: "s’ouvre sur tout l’écran comme l’écran d’accueil de Windows 8.1", tr: "Windows 8.1 Başlangıç ekranı gibi tüm monitörü kaplar", tw: "像 Windows 8.1 開始畫面一樣鋪滿整個顯示器", ko: "Windows 8.1 시작 화면처럼 전체 모니터에 열립니다", uk: "відкривається на весь монітор, як екран «Пуск» Windows 8.1", pl: "otwiera się na całym monitorze jak ekran Start w Windows 8.1")),
        choice(tr!("topbar.recent_apps_in_start"), &[
            (crate::StartRecentLayout::Off, tr!("topbar.off_7").into()),
            (crate::StartRecentLayout::Horizontal, tr!("topbar.horizontal_icons").into()),
            (crate::StartRecentLayout::Vertical, tr!("topbar.vertical_list").into()),
        ], crate::start_recent_layout(), crate::fly::set_windows_recent_layout)
            .hint(tr!("topbar.only_apps_opened_from_this_start_menu_of")),
        // off: every shortcut of the Start menu folders, manuals and uninstallers too, as before
        toggle(tr!("topbar.app_list_like_windows_start"), crate::opt(Opt::StartAll) == 0, tb(|| {
            flip(Opt::StartAll);
            crate::shared::spawn(crate::fly::load_apps); // the list follows at once
        })),
        head(tr!("topbar.system_tray")),
        toggle(tr!("topbar.discord_s_unread_count"), crate::opt(Opt::NoDiscordCount) == 0, tb(|| flip(Opt::NoDiscordCount))),
        toggle(tr!("topbar.touch_keyboard"), crate::opt(Opt::Keyboard) != 0, tb(|| flip(Opt::Keyboard))),
        toggle(tr!("topbar.keyboard_layout_label_eng_deu"), crate::opt(Opt::NoLang) == 0, tb(|| flip(Opt::NoLang))).hint(tr!("topbar.show_the_input_language_switcher_on_the")),
        toggle(tr!("topbar.network_icon"), crate::opt(Opt::NoNet) == 0, tb(|| flip(Opt::NoNet))).hint(qhint),
        toggle(tr!("topbar.sound_icon"), crate::opt(Opt::NoSound) == 0, tb(|| flip(Opt::NoSound))).hint(qhint),
        toggle(tr!("topbar.battery_percentage"), crate::opt(Opt::NoBatteryPct) == 0, tb(|| flip(Opt::NoBatteryPct))),
        toggle(tr!("topbar.connected_device_batteries"), crate::opt(Opt::NoDeviceBattery) == 0, tb(|| flip(Opt::NoDeviceBattery))).hint(tr!("topbar.bluetooth_mice_headphones_keyboards_cont")),
        toggle(tr!("topbar.separate_volume_network_flyouts_windows"), crate::opt(Opt::ClassicFlyouts) != 0, tb(|| flip(Opt::ClassicFlyouts))).hint(tr!("topbar.volume_opens_a_compact_slider_network_op")),
        // Windows 10's "Always show all icons" is its default, Windows 11's per-icon choices seed the list instead
        toggle(tr!("topbar.every_tray_icon_on_the_bar"), st::tray_all(), tb(|| st::set_tray_all(!st::tray_all()))),
        toggle(tr!("topbar.tray_overflow_hint"), crate::opt(Opt::NoTrayOverflowHint) == 0, tb(|| {
            flip(Opt::NoTrayOverflowHint);
            unsafe { crate::popups::fly_refresh(); }
        })),
        // this window stays one right click on the bar away
        toggle(tr!("topbar.settings_gear"), crate::opt(Opt::NoGear) == 0, tb(|| flip(Opt::NoGear))).hint(tr!("topbar.also_on_right_click_on_the_bar")),
        toggle(tr!("topbar.recycle_bin_button"), crate::opt(Opt::RecycleBin) != 0, tb(|| flip(Opt::RecycleBin))),
        // the hide list is a text file: one exe name or icon GUID per line (#1214)
        Row::new(tr!("topbar.hidden_tray_icons_text_file"), Kind::Action, |_| edit_hide_file()).hint(tr!("topbar.one_exe_name_or_guid_per_line")),
        head(tr!("topbar.settings")),
        choice(tr!("topbar.start_and_the_win_key_open"),
            &[(false, tr!("topbar.winrust_s_start").to_string()), (true, tr!("topbar.another_program").to_string())],
            program.is_some(), |other| {
                if !other {
                    crate::set_opt(Opt::StartProgram, 0);
                } else if let Some(exe) = unsafe { pick_file(WIN.get(), false, "*.exe\0*.exe\0", "exe", "") } {
                    crate::start_program::choose(&exe);
                }
            }).hint(program.map(|(exe, args)| format!("{exe} {args}")).unwrap_or_default()),
        choice(tr!("topbar.win_i_opens"),
            &[(false, tr!("topbar.winrust_settings_2").to_string()), (true, tr!("topbar.windows_settings").to_string())],
            winrust_common::settings::native(), winrust_common::settings::set_native),
        choice(tr!("topbar.show_desktop_shortcut_win_d"),
            &[(false, tr!("topbar.all_monitors").to_string()), (true, tr!("topbar.primary_monitor_only").to_string())],
            winrust_common::desktop::primary_only(), winrust_common::desktop::set_primary_only),
        head(tr!("topbar.widgets")),
        choice(tr!("topbar.processor_load"), &cpu, crate::opt(Opt::CpuWidget), |v| {
            crate::set_opt(Opt::CpuWidget, v); crate::widgets::poll(); relook(true);
        }),
        toggle(tr!("topbar.memory_in_use"), crate::opt(Opt::MemWidget) != 0, tb(|| {
            flip(Opt::MemWidget); crate::widgets::poll();
        })),
        toggle(tr!("topbar.graphics_card_load"), crate::opt(Opt::GpuWidget) != 0, tb(|| {
            flip(Opt::GpuWidget); crate::widgets::poll();
        })),
        toggle(tr!("topbar.graphics_card_memory"), crate::opt(Opt::VramWidget) != 0, tb(|| {
            flip(Opt::VramWidget); crate::widgets::poll();
        })),
        choice(tr!("topbar.network_speed"), &[(0, cpu[0].1.clone()), (1, tr!("topbar.auto_2").into()), (2, "MB/s".into()), (3, "Mb/s".into())], match crate::opt(Opt::NetWidget) { 0 => 0, 2 => 2, 3 => 3, _ => 1 }, |v| {
            crate::set_opt(Opt::NetWidget, v); crate::widgets::poll(); crate::island::update(); relook(true);
        }),
        // compact: the two readings share one pill, CPU over RAM, instead of two pills of the row
        toggle(tr!("topbar.compact_cpu_and_ram"), crate::opt(Opt::CompactStats) != 0, tb(|| {
            flip(Opt::CompactStats); crate::widgets::poll(); relook(true);
        })).hint(tr!("topbar.one_pill_the_processor_over_the_memory")),
    ]);
    rows
}
