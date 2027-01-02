//! Theme Builder rows, live value labels, and dropdown picker choices.

use super::{Action, Field, with_draft, with_draft_mut};
use crate::*;
use winrust_common::style::{self as st, ALL, BAR_SIZES, CORNERS, ICON_SIZES, OPACITIES, SIDES};

/// Entry row placed on the Personalization page right under *Your colors*.
pub(crate) fn entry_row() -> Row {
    Row::Item(
        tr!("rust_settings.tb_entry").into(),
        tr!("rust_settings.tb_entry_hint").into(),
        Cmd::ThemeBuilder(Action::Open),
    )
}

fn default_label() -> &'static str {
    tr!("rust_settings.tb_default")
}

fn saved_value() -> String {
    with_draft(|d| if d.draft.name.is_empty() { default_label().into() } else { d.draft.name.clone() }).unwrap_or_default()
}

fn style_value() -> String {
    with_draft(|d| d.draft.style.title().into()).unwrap_or_default()
}

fn opacity_value() -> String {
    with_draft(|d| format!("{} %", d.draft.opacity)).unwrap_or_default()
}

fn choice_value(f: Field) -> String {
    let (mut list, cur) = choices(f).unwrap_or_default();
    cur.filter(|&i| i < list.len()).map(|i| list.swap_remove(i)).unwrap_or_default()
}

fn corners_value() -> String { choice_value(Field::Corners) }
fn icon_value() -> String { choice_value(Field::IconVar) }
fn explorer_value() -> String { choice_value(Field::ExplorerLook) }
fn tools_value() -> String { choice_value(Field::Tools) }
fn side_value() -> String { choice_value(Field::Side) }
fn bar_size_value() -> String { choice_value(Field::BarSize) }
fn icon_size_value() -> String { choice_value(Field::IconSize) }

fn aurora_switch() -> Option<bool> {
    if st::atmos::current().is_some() { return None; }
    with_draft(|d| d.draft.extra.aurora.unwrap_or(true))
}

fn align_left_switch() -> Option<bool> { with_draft(|d| d.draft.extra.align_left.unwrap_or(false)) }
fn start_left_switch() -> Option<bool> { with_draft(|d| d.draft.extra.start_left.unwrap_or(false)) }
fn floating_switch() -> Option<bool> { with_draft(|d| d.draft.extra.floating.unwrap_or(false)) }
fn flat_bar_switch() -> Option<bool> { with_draft(|d| d.draft.extra.flat_bar.unwrap_or(false)) }

/// Full row list for the Theme Builder sub-view on Personalization.
pub(crate) fn rows() -> Vec<Row> {
    let locked = st::atmos::current().is_some();
    let font_val = with_draft(|d| match d.draft.extra.font.as_deref() {
        Some("") => default_label().to_string(),
        Some(f) => f.to_string(),
        None => st::ui_face().to_string(),
    }).unwrap_or_default();
    let mut out = vec![
        Row::Header(tr!("rust_settings.tb_header_preview").into()),
        Row::ThemePreview(0),
        Row::ThemePreview(1),
        Row::Header(tr!("rust_settings.tb_header_base").into()),
        Row::Cycle(tr!("rust_settings.tb_load_saved").into(), saved_value, Op::Builder(Field::Saved)),
        Row::Cycle(tr!("rust_settings.tb_base_style").into(), style_value, Op::Builder(Field::Style)),
        Row::Cycle(tr!("rust_settings.tb_bar_opacity").into(), opacity_value, Op::Builder(Field::Opacity)),
        Row::Header(tr!("rust_settings.tb_header_colors").into()),
    ];
    if locked {
        out.push(Row::Info(
            tr!("rust_settings.tb_colors_locked").into(),
            look::colors::original_hint().into(),
        ));
    } else {
        out.push(Row::Swatches(0));
        out.push(Row::Swatches(1));
        out.push(Row::Item(
            tr!("rust_settings.tb_reset_colors").into(),
            String::new(),
            Cmd::ThemeBuilder(Action::ResetColors),
        ));
    }
    out.extend([
        Row::Header(tr!("rust_settings.tb_header_details").into()),
        Row::Cycle(tr!("rust_settings.tb_corners").into(), corners_value, Op::Builder(Field::Corners)),
        Row::Item(tr!("rust_settings.tb_ui_font").into(), font_val, Cmd::ThemeBuilder(Action::PickFont)),
        Row::Item(tr!("rust_settings.tb_reset_font").into(), default_label().into(), Cmd::ThemeBuilder(Action::ResetFont)),
        Row::Switch(tr!("rust_settings.tb_aurora").into(), aurora_switch, Op::Builder(Field::Aurora)),
        Row::Cycle(tr!("rust_settings.tb_app_icons").into(), icon_value, Op::Builder(Field::IconVar)),
        Row::Cycle(tr!("rust_settings.tb_explorer_icon").into(), explorer_value, Op::Builder(Field::ExplorerLook)),
        Row::Cycle(tr!("rust_settings.tb_tools_theme").into(), tools_value, Op::Builder(Field::Tools)),
        Row::Header(tr!("rust_settings.tb_header_taskbar").into()),
        Row::Cycle(tr!("rust_settings.tb_bar_position").into(), side_value, Op::Builder(Field::Side)),
        Row::Cycle(tr!("rust_settings.tb_bar_size").into(), bar_size_value, Op::Builder(Field::BarSize)),
        Row::Cycle(tr!("rust_settings.tb_icon_size").into(), icon_size_value, Op::Builder(Field::IconSize)),
        Row::Switch(tr!("rust_settings.tb_align_left").into(), align_left_switch, Op::Builder(Field::AlignLeft)),
        Row::Switch(tr!("rust_settings.tb_start_left").into(), start_left_switch, Op::Builder(Field::StartLeft)),
        Row::Switch(tr!("rust_settings.tb_floating_bar").into(), floating_switch, Op::Builder(Field::Floating)),
        Row::Switch(tr!("rust_settings.tb_flat_bar").into(), flat_bar_switch, Op::Builder(Field::FlatBar)),
        Row::Header(tr!("rust_settings.tb_header_actions").into()),
        Row::Item(tr!("rust_settings.tb_apply").into(), String::new(), Cmd::ThemeBuilder(Action::Apply)),
        Row::Item(tr!("rust_settings.tb_save").into(), String::new(), Cmd::ThemeBuilder(Action::Save)),
        Row::Item(tr!("rust_settings.tb_share").into(), String::new(), Cmd::ThemeBuilder(Action::Share)),
        Row::Item(tr!("rust_settings.tb_import").into(), String::new(), Cmd::ThemeBuilder(Action::Import)),
        Row::Item(tr!("rust_settings.tb_restore").into(), String::new(), Cmd::ThemeBuilder(Action::Restore)),
        Row::Item(tr!("rust_settings.tb_cancel").into(), String::new(), Cmd::ThemeBuilder(Action::Cancel)),
    ]);
    out
}

pub(crate) fn choices(f: Field) -> Option<(Vec<String>, Option<usize>)> {
    let list = match f {
        Field::Saved => {
            let saved = st::themes();
            let cur = with_draft(|d| saved.iter().position(|t| t.name.eq_ignore_ascii_case(&d.draft.name))).flatten();
            (saved.into_iter().map(|t| t.name).collect(), cur)
        }
        Field::Style => {
            let cur = with_draft(|d| ALL.iter().position(|&s| s == d.draft.style)).flatten();
            (ALL.iter().map(|s| s.title().into()).collect(), cur)
        }
        Field::Opacity => {
            let cur = with_draft(|d| OPACITIES.iter().position(|&o| o == d.draft.opacity)).flatten();
            (OPACITIES.iter().map(|o| format!("{o} %")).collect(), cur)
        }
        Field::Corners => {
            let (labels, _) = look::choices(8);
            let cur = with_draft(|d| d.draft.extra.corners.and_then(|c| CORNERS.iter().position(|&v| v == c))).flatten().or(Some(0));
            (labels, cur)
        }
        Field::IconVar => {
            let (labels, _) = look::choices(7);
            let cur = with_draft(|d| d.draft.extra.icon_var.map(|v| v.min(2) as usize)).flatten();
            (labels, cur)
        }
        Field::ExplorerLook => {
            let (labels, _) = look::choices(10);
            let cur = with_draft(|d| d.draft.extra.explorer_look.map(|v| v.min(2) as usize)).flatten().or(Some(0));
            (labels, cur)
        }
        Field::Tools => {
            let (labels, _) = look::choices(9);
            let cur = with_draft(|d| d.draft.extra.tools.and_then(|t| look::TOOLS_STYLES.iter().position(|&v| v == t))).flatten().or(Some(0));
            (labels, cur)
        }
        Field::Side => {
            let (edges, _) = look::choices(0);
            let mut labels = Vec::with_capacity(edges.len() + 1);
            labels.push(tr!("rust_settings.as_in_the_style").into());
            labels.extend(edges);
            let cur = with_draft(|d| d.draft.extra.side.and_then(|s| SIDES.iter().position(|&v| v == s)).map(|i| i + 1)).flatten().or(Some(0));
            (labels, cur)
        }
        Field::BarSize => {
            let (labels, _) = look::choices(2);
            let cur = with_draft(|d| d.draft.extra.bar_size.and_then(|v| BAR_SIZES.iter().position(|&b| b == v))).flatten().or(Some(2));
            (labels, cur)
        }
        Field::IconSize => {
            let (labels, _) = look::choices(3);
            let cur = with_draft(|d| d.draft.extra.icon_size.and_then(|v| ICON_SIZES.iter().position(|&s| s == v))).flatten().or(Some(1));
            (labels, cur)
        }
        Field::Aurora | Field::AlignLeft | Field::StartLeft | Field::Floating | Field::FlatBar => return None,
    };
    (!list.0.is_empty()).then_some(list)
}

pub(crate) fn choose(f: Field, i: usize) {
    match f {
        Field::Saved => {
            if let Some(t) = st::themes().into_iter().nth(i) {
                with_draft_mut(|d| { d.load_imported(t, st::font_family_installed); });
            }
        }
        Field::Style => {
            if let Some(&s) = ALL.get(i) {
                with_draft_mut(|d| d.draft.style = s);
            }
        }
        Field::Opacity => {
            if let Some(&o) = OPACITIES.get(i) {
                with_draft_mut(|d| d.draft.opacity = o);
            }
        }
        Field::Corners => {
            if let Some(&c) = CORNERS.get(i) {
                with_draft_mut(|d| d.draft.extra.corners = Some(c));
            }
        }
        Field::IconVar => if i <= 2 { with_draft_mut(|d| d.draft.extra.icon_var = Some(i as u8)); },
        Field::ExplorerLook => if i <= 2 { with_draft_mut(|d| d.draft.extra.explorer_look = Some(i as u8)); },
        Field::Tools => if let Some(&t) = look::TOOLS_STYLES.get(i) { with_draft_mut(|d| d.draft.extra.tools = Some(t)); },
        Field::Side => if i == 0 {
            with_draft_mut(|d| d.draft.extra.side = None);
        } else if let Some(&s) = SIDES.get(i - 1) {
            with_draft_mut(|d| d.draft.extra.side = Some(s));
        },
        Field::BarSize => if let Some(&v) = BAR_SIZES.get(i) { with_draft_mut(|d| d.draft.extra.bar_size = Some(v)); },
        Field::IconSize => if let Some(&v) = ICON_SIZES.get(i) { with_draft_mut(|d| d.draft.extra.icon_size = Some(v)); },
        Field::Aurora | Field::AlignLeft | Field::StartLeft | Field::Floating | Field::FlatBar => {}
    }
    stale();
}
