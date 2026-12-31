//! Localized chrome labels: views, quick presets, risk badges, list section headers, dynamic summary, and LTSC notice.
use super::*;

pub(crate) fn view_label(mode: ViewMode) -> &'static str {
    match mode {
        ViewMode::Desktop => tr!("installer.desktop"),
        ViewMode::List => tr!("installer.list"),
    }
}

pub(crate) fn preset_label(preset: Preset) -> &'static str {
    match preset {
        Preset::AppsOnly => tr!("installer.apps_only"),
        Preset::Balanced => tr!("installer.balanced"),
        Preset::Ltsc => tr!("installer.old_pc_ltsc_exp"),
    }
}

pub(crate) fn ltsc_notice() -> &'static str {
    tr!("installer.old_pc_ltsc_preset_is_experimental_and_1")
}

pub(crate) fn section_header(risk: Risk) -> (&'static str, &'static str) {
    match risk {
        Risk::App => (
            tr!("installer.new_apps"),
            tr!("installer.do_not_modify_windows"),
        ),
        Risk::Replace => (
            tr!("installer.replace_parts_of_windows"),
            tr!("installer.k_100_reversible_on_uninstall"),
        ),
        Risk::Permanent => (
            tr!("installer.permanent_changes"),
            tr!("installer.no_automatic_undo"),
        ),
    }
}

pub(crate) fn detail_labels() -> (&'static str, &'static str, &'static str) {
    (
        tr!("installer.what_it_does"),
        tr!("installer.what_it_touches"),
        tr!("installer.how_to_undo"),
    )
}

pub(crate) fn summary_line(s: Summary) -> String {
    let (a, r, p) = (s.apps, s.replace, s.permanent);
    if s.total() == 0 {
        return tr!("installer.no_components_selected").into();
    }
    if r == 0 && p == 0 {
        return trf!("installer.apps_windows_stays_untouched", a = a);
    }
    trf!("installer.apps_replace_windows_irreversible", a = a, p = p, r = r)
}

pub(crate) fn options_link_label() -> &'static str {
    tr!("installer.options_2")
}

pub(crate) fn close_label() -> &'static str {
    tr!("installer.close_2")
}
