//! Bar settings rows: theme/colors (section 0) and saved looks (section 1).

use super::*;

/// The theme and colours are picked in WinRust Settings. Tests walk every row, whatever this computer has installed.
pub(super) fn in_settings() -> bool {
    !cfg!(test) && crate::winrust_settings().is_some()
}

/// The sections' names: without the theme and colours, the first one says what is left in it.
pub(super) fn named(mut all: [(&'static str, &'static str, &'static str); 12]) -> [(&'static str, &'static str, &'static str); 12] {
    if in_settings() {
        all[0].1 = tr!("topbar.transparency_and_dimming");
        all[0].2 = "";
    }
    all
}

pub(super) unsafe fn theme_rows() -> Vec<Row> {
    use i18n::style::{self as st, ALL, PALS};
    // where WinRust Settings is installed its Personalization picks the theme and colours; the bar alone keeps them here
    let own = !in_settings();
    let mut v = vec![head(tr!("topbar.theme"))];
    if own {
        if st::custom_colors().is_some() && !st::following_windows() {
            v.push(Row::new(tr!("topbar.your_look_s_colors_stay_on_when_you_swit"), Kind::Note, |_| {}));
        }
        for (k, &s) in ALL.iter().enumerate() {
            v.push(radio(style_name(s), s == style(), move || {
                st::set_style(s);
                relook(false);
            }).swatch(PALS[k].accent).hint(if s.beta() { "BETA" } else { "" }));
        }
        v.push(head(tr!("topbar.colors_on_top_of_the_theme")));
        let names = [
            tr!("topbar.background"),
            tr!("topbar.lines_and_borders"),
            tr!("topbar.hover"),
            tr!("topbar.pressed_and_selected"),
            tr!("topbar.accent"),
            tr!("topbar.text_2"),
            tr!("topbar.secondary_text"),
            tr!("topbar.icons"),
        ];
        let cur = st::custom_colors().unwrap_or([u32::MAX; 8]);
        let p = st::pal();
        let now = [p.bg, p.line, p.hover, p.active, p.accent, p.text, p.dim, st::icon_ink()]; // what is shown now: the dialog starts there
        for (i, n) in names.into_iter().enumerate() {
            let mine = if cur[i] != u32::MAX { tr!("topbar.custom_3") } else { "" };
            v.push(Row::new(n, Kind::Action, move |_| pick_color(i, now[i])).swatch(now[i]).hint(mine));
        }
        v.push(Row::new(tr!("topbar.back_to_the_theme_s_colors"), Kind::Danger, |_| {
            st::reset_custom();
            relook(false);
        }));
    } else {
        v.clear();
    }
    v.push(head(tr!("topbar.transparency")));
    let opts: Vec<_> = st::OPACITIES.into_iter().map(|v| (v, pct(v))).collect();
    v.push(choice(tr!("topbar.bar_opacity"), &opts, st::bar_opacity(), |v| {
        st::set_bar_opacity(v);
        relook(false);
    }));
    v.push(toggle(st::click_through_label(), opt(Opt::ClickThroughGaps) != 0, || {
        flip(Opt::ClickThroughGaps);
        relook(false);
    }));
    v.push(toggle(tr!("topbar.opaque_when_a_window_is_maximized"), opt(Opt::OpaqueMaximized) != 0, || {
        flip(Opt::OpaqueMaximized);
        relook(false);
        second::invalidate();
    }).hint(tr!("topbar.turns_the_bar_fully_opaque_while_a_windo")));
    v.push(toggle(tr!("topbar.transparent_preview_background"), opt(Opt::PreviewGlass) != 0, || flip(Opt::PreviewGlass)));
    v.push(toggle(tr!("topbar.flat_bar"), opt(Opt::FlatBar) != 0, || {
        flip(Opt::FlatBar);
        relook(false);
        second::invalidate();
    }).hint(tr!("topbar.no_edge_line_or_glow")));
    v.push(toggle(tr!("topbar.hide_the_line_before_the_tray"), opt(Opt::NoTrayLine) != 0, || {
        flip(Opt::NoTrayLine);
        relook(false);
        second::invalidate();
    }).hint(tr!("topbar.removes_the_thin_line_between_the_app_bu")));
    v.push(head(tr!("topbar.dimming")));
    v.push(toggle(tr!("topbar.dim_the_taskbar_when_idle"), crate::dim::enabled(), || {
        flip(Opt::DimIdle);
        relook(false);
    }).hint(tr!("topbar.helps_prevent_oled_burn_in_reveals_on_ho")));
    let strengths: Vec<(u32, String)> = crate::dim::STRENGTH_CHOICES.into_iter().map(|s| (s, pct(s))).collect();
    v.push(choice(tr!("topbar.dim_strength"), &strengths, crate::dim::strength(), |s| {
        crate::set_opt(Opt::DimStrength, if s == crate::dim::DEFAULT_STRENGTH { 0 } else { s });
    }));
    let delays: Vec<(u32, String)> = crate::dim::DELAY_CHOICES
        .into_iter()
        .map(|(opt_v, ms)| {
            let label = if ms == 0 {
                tr!("topbar.immediately_2").to_string()
            } else {
                trf!("topbar.s", ms as f32 / 1000.0)
            };
            (opt_v, label)
        })
        .collect();
    v.push(choice(tr!("topbar.dim_after_the_mouse_leaves"), &delays, crate::dim::delay_opt(), |opt_v| {
        crate::set_opt(Opt::DimDelay, opt_v);
    }));
    v.extend(preset_rows::rows());
    if let Some(exe) = crate::winrust_settings() {
        v.push(head("WinRust"));
        v.push(Row::new(crate::tip_text(crate::GEAR), Kind::Action, move |_| _ = i18n::launch::program(&exe.to_string_lossy())));
    }
    v
}

pub(super) unsafe fn saved_looks_rows() -> Vec<Row> {
    use i18n::style::{self as st, ALL, PALS, Theme};
    let list = st::themes();
    let now = Theme::current("");
    let mut v = vec![head(if list.is_empty() { tr!("topbar.none_yet_set_up_a_look_and_save_it") } else { tr!("topbar.my_looks") })];
    let active = active_look(&list, &now);
    for (k, th) in list.iter().enumerate() {
        let accent = if th.colors[4] != u32::MAX { th.colors[4] } else { PALS[ALL.iter().position(|&s| s == th.style).unwrap_or(0)].accent };
        let same = active == Some(k);
        let hint = if same && th.style != now.style {
            trf!("topbar.now", style_name(th.style), style_name(now.style))
        } else {
            style_name(th.style).to_string()
        };
        let name = th.name.clone();
        v.push(radio(th.name.clone(), same, move || {
            if let Some(t) = st::themes().get(k) {
                t.apply();
                ACTIVE_LOOK.with(|a| *a.borrow_mut() = Some(name.clone()));
                relook(false);
            }
        }).swatch(accent).hint(hint));
    }
    // The Windows pair also works before the first custom look has been saved.
    {
        let names = st::windows_looks();
        v.push(head(tr!("topbar.follow_windows")));
        for light in [true, false] {
            let label = if light { tr!("topbar.light_2") } else { tr!("topbar.dark_2") };
            let cur = if light { &names.light } else { &names.dark };
            let hint = if let Some(style) = st::WindowsLooks::builtin_style(cur) {
                style_name(style).to_string()
            } else if cur.is_empty() {
                tr!("topbar.choose").to_string()
            } else { cur.clone() };
            v.push(Row::new(label, Kind::Action, move |_| {
                let mut choices: Vec<_> = st::themes().into_iter().map(|t| t.name).collect();
                choices.extend(ALL.iter().copied().map(st::WindowsLooks::builtin_key));
                let mut names = st::windows_looks();
                let slot = if light { &mut names.light } else { &mut names.dark };
                let next = choices.iter().position(|key| key == slot).map_or(0, |i| (i + 1) % choices.len());
                *slot = choices.swap_remove(next);
                let _ = st::set_windows_looks(&names);
                relook(true);
            }).hint(hint));
        }
        if names != st::WindowsLooks::default() {
            v.push(Row::new(tr!("topbar.use_the_fixed_look"), Kind::Action, |_| {
                let _ = st::set_windows_looks(&Default::default());
                relook(true);
            }));
        }
    }
    if !list.is_empty() {
        v.push(head("")); // the button on a card of its own
    }
    v.push(Row::new(tr!("topbar.save_what_is_on_screen_now"), Kind::Action, |_| {
        let mut list = st::themes();
        let name = |n: usize| trf!("topbar.template", n);
        let n = (1..).find(|&n| !list.iter().any(|t| t.name == name(n))).unwrap_or(1);
        list.push(Theme::current(&name(n)));
        st::save_themes(&list);
    }));
    v.push(Row::new(tr!("topbar.export_the_looks_to_a_file"), Kind::Action, |_| {
        export_looks();
    }));
    v.push(Row::new(tr!("topbar.import_looks_from_a_file"), Kind::Action, |_| {
        import_looks();
    }));
    // every saved look has its own Share, Rename and Delete chips; Import and Rename open a text box in the row itself
    let field_hint = |f: &Field| -> String {
        if !f.error.is_empty() {
            f.error.clone()
        } else if f.mode == FieldMode::Import {
            tr!("topbar.paste_the_code_ctrl_v_enter_import_esc_c").to_string()
        } else {
            tr!("topbar.enter_save_esc_cancel").to_string()
        }
    };
    let field = FIELD.with_borrow(|f| f.as_ref().map(|f| (f.mode, f.line.text.clone(), field_hint(f))));
    match &field {
        Some((FieldMode::Import, text, hint)) => {
            v.push(Row::new(text.clone(), Kind::Field, |_| {}).hint(hint.clone()));
        }
        _ => {
            v.push(Row::new(tr!("topbar.import_a_look_from_code"), Kind::Action, |_| open_field(FieldMode::Import, String::new())));
        }
    }
    if !list.is_empty() {
        v.push(head(tr!("topbar.my_looks_share_rename_delete")));
        let now = Theme::current("");
        let active = active_look(&list, &now);
        for (k, th) in list.iter().enumerate() {
            if let Some((_, text, hint)) = field.as_ref().filter(|(m, _, _)| *m == FieldMode::Rename(k)) {
                v.push(Row::new(text.clone(), Kind::Field, |_| {}).hint(hint.clone()));
                continue;
            }
            let accent = if th.colors[4] != u32::MAX { th.colors[4] } else { PALS[ALL.iter().position(|&s| s == th.style).unwrap_or(0)].accent };
            let chips = vec![
                tr!("topbar.share").to_string(),
                tr!("topbar.rename_2").to_string(),
                tr!("topbar.delete").to_string(),
            ];
            let (name, style) = (th.name.clone(), style_name(th.style));
            let on = active == Some(k);
            let hint = if COPIED.get() == Some(k) {
                tr!("topbar.copied_2").to_string()
            } else if on && th.style != now.style {
                trf!("topbar.now", style, style_name(now.style))
            } else {
                style.to_string()
            };
            v.push(Row::new(th.name.clone(), Kind::Choice(chips, None), move |opt| match opt {
                0 => {
                    if let Some(mut t) = st::themes().get(k).cloned() {
                        // the code carries the base theme that is on screen now, so the receiver matches
                        let cur = Theme::current("");
                        if look_is_on(&t, &cur) {
                            t.style = cur.style;
                        }
                        if super::hist::set_text(WIN.get(), &t.share_code()) {
                            COPIED.set(Some(k));
                        }
                    }
                }
                1 => open_field(FieldMode::Rename(k), name.clone()),
                2 => {
                    let mut list = st::themes();
                    if k < list.len() {
                        list.remove(k);
                        st::save_themes(&list);
                        relook(false);
                    }
                    COPIED.set(None);
                }
                _ => {}
            }).swatch(accent).hint(hint));
        }
    }
    v
}
