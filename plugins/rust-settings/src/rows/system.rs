//! Row builders for apps, Windows Update, context menus, shortcuts, and dynamic page dispatch.

use super::*;

/// The registered size; a program without EstimatedSize gets the size of its install folder once the background
/// measurement has read it (#2080). 0: not known.
fn app_size(a: &ext::App) -> u32 {
    if a.kb != 0 { a.kb } else { ext::app_kb(&a.location).unwrap_or(0) }
}

/// Version, size and install date, whatever of them the program registered (#357).
pub(crate) fn app_info(a: &ext::App) -> String {
    super::app_meta::info_text(&a.version, app_size(a), &a.date)
}

pub(crate) fn normalize_app_query(text: &str) -> String {
    text.trim().chars().filter(|c| !c.is_control()).take(256).collect::<String>().trim().to_string()
}

pub(crate) fn filter_apps(a: &mut App, text: &str) {
    a.app_query = text.trim().to_lowercase();
    a.app_query_auto = false;
    // A different app can now occupy the same row. Require a fresh confirmation.
    (a.scroll, a.hover, a.armed) = (0, None, None);
}

/// Clears a pre-filled Apps search when the loaded list has no match, so the full list is shown (#3923).
/// Returns true when the search field text must also be cleared.
pub(crate) fn fallback_unmatched_auto_query(a: &mut App, apps: &[ext::App]) -> bool {
    if !a.app_query_auto {
        return false;
    }
    a.app_query_auto = false;
    if !a.app_query.is_empty() && !apps.iter().any(|p| p.search_name.contains(&a.app_query)) {
        a.app_query.clear();
        (a.scroll, a.hover, a.armed) = (0, None, None);
        return true;
    }
    false
}

pub(crate) fn apps_rows(apps: &[ext::App], query: &str, order: AppOrder) -> Vec<Row> {
    let mut list: Vec<_> = apps.iter().filter(|a| query.is_empty() || a.search_name.contains(query)).collect();
    let count = if query.is_empty() { apps.len().to_string() } else { format!("{} / {}", list.len(), apps.len()) };
    let mut rows = vec![Row::Header(trf!("rust_settings.installed_programs", count))];
    let label = match order {
        AppOrder::Date => tr!("rust_settings.install_date"),
        AppOrder::Size => tr!("rust_settings.size"),
        AppOrder::Name => tr!("rust_settings.name"),
    };
    rows.push(Row::Item(tr!("rust_settings.sort_by").into(), label.into(), Cmd::AppsSort));
    if list.is_empty() && !query.is_empty() {
        rows.push(Row::Info(tr!("rust_settings.no_matching_apps").into(), String::new()));
    }
    match order {
        AppOrder::Name => {} // the list comes sorted by name
        AppOrder::Date => list.sort_by_cached_key(|a| std::cmp::Reverse(super::app_meta::date_text(&a.date))), // newest first, undated last
        AppOrder::Size => list.sort_by_cached_key(|a| std::cmp::Reverse(app_size(a))), // largest first, unknown last
    }
    rows.extend(list.into_iter().map(|a| Row::Item(a.name.clone(), app_info(a), Cmd::Uninstall(a.uninstall.clone(), a.icon.clone()))));
    rows
}

/// What Windows Update is doing or has found, in a few words.
pub(crate) fn wu_status(s: &wu::State) -> String {
    match (&s.busy, &s.found) {
        (Some(b), _) => b.clone(),
        (_, None) => tr!("rust_settings.not_checked_yet").into(),
        (_, Some(f)) if wu::available(f) == 0 && !f.is_empty() => trf!("rust_settings.up_to_date_optional_updates", f.len()),
        (_, Some(f)) if wu::available(f) == 0 => tr!("rust_settings.up_to_date").into(),
        (_, Some(f)) => trf!("rust_settings.updates_available", wu::available(f)),
    }
}

pub(crate) fn wu_rows() -> Vec<Row> {
    wu_rows_of(&wu::state())
}

fn wu_rows_of(s: &wu::State) -> Vec<Row> {
    let found = s.found.clone().unwrap_or_default();
    let status = wu_status(s);
    let mut rows = vec![Row::Header(tr!("rust_settings.windows_update_2").into()), Row::Info(tr!("rust_settings.status").into(), status)];
    if !s.note.is_empty() {
        rows.push(Row::Info(tr!("rust_settings.result").into(), s.note.clone()));
    }
    for (f, o) in &s.results {
        rows.push(Row::Hint(Box::new(Row::State(f.title.clone(), o.text().into(), if o.installed() { Tone::Good } else { Tone::Todo })), o.why()));
    }
    // the ones that failed just now stand above, with the reason
    for f in found.iter().filter(|f| !f.optional && !s.results.iter().any(|(r, _)| r.id == f.id)) {
        rows.push(Row::Info(tr!("rust_settings.update").into(), f.title.clone()));
    }
    let idle = s.busy.is_none();
    let optional = found.iter().filter(|f| f.optional).count();
    if idle {
        rows.push(Row::Item(tr!("rust_settings.check_for_updates").into(), String::new(), Cmd::Check));
        if wu::available(&found) > 0 {
            rows.push(Row::Item(tr!("rust_settings.download_and_install").into(), tr!("rust_settings.needs_administrator_rights").into(), Cmd::Install(wu::Which::Available)));
        }
        // with no optional update "Download and install" already takes everything
        if optional > 0 {
            rows.push(Row::Item(tr!("rust_settings.install_all_now").into(), trf!("rust_settings.updates_including_the_optional_ones", found.len()), Cmd::Install(wu::Which::All)));
        }
    }
    if optional > 1 {
        rows.push(Row::Optional(Cmd::PickAllUpdates, tr!("rust_settings.select_all_optional_updates").into(), s.all_picked()));
    }
    // the optional ones, as the Settings app's "Optional updates": nothing is picked until the user picks it
    let group = |driver: bool| found.iter().filter(move |f| f.optional && f.driver == driver);
    for (driver, name) in [(true, tr!("rust_settings.driver_updates")), (false, tr!("rust_settings.other_updates"))] {
        let n = group(driver).count();
        if n > 0 {
            rows.push(Row::Header(format!("{name} ({n})")));
            rows.extend(group(driver).map(|f| Row::Optional(Cmd::PickUpdate(f.id.clone()), f.title.clone(), s.picked.contains(&f.id))));
        }
    }
    if idle && optional > 0 {
        let picked = s.picked.len();
        let label = tr!("rust_settings.install_selected");
        rows.push(if picked == 0 {
            Row::Info(label.into(), tr!("rust_settings.select_the_updates_you_want").into())
        } else {
            Row::Item(label.into(), trf!("rust_settings.selected", picked), Cmd::Install(wu::Which::Picked))
        });
    }
    rows
}

fn push_menu_entries(rows: &mut Vec<Row>, entries: Vec<menu::Entry>) {
    for e in entries {
        let open = menu::is_open(&e.clsid);
        let details = e.details.clone();
        rows.push(Row::Menu(e));
        if open {
            rows.extend(details.into_iter().map(Row::Detail));
        }
    }
}

pub(crate) fn menu_rows() -> Vec<Row> {
    let mut rows = menu::custom_ui::rows();
    let entries = menu::entries().into_iter().map(|mut e| {
        if !e.on { e.placement = None; }
        e
    }).collect::<Vec<_>>();
    let (cloud, rest): (Vec<_>, Vec<_>) = entries.into_iter().partition(|e| e.cloud);
    let (builtin, apps): (Vec<_>, Vec<_>) = rest.into_iter().partition(|e| e.builtin);
    let mut noted = false;
    let mut push_section = |header: &str, entries: Vec<menu::Entry>| {
        if entries.is_empty() { return; }
        rows.push(Row::Header(header.into()));
        if !noted {
            rows.push(Row::Info(
                tr!("rust_settings.takes_effect").into(),
                tr!("rust_settings.after_the_file_manager_restarts_or_you_s").into(),
            ));
            rows.push(Row::Info(
                tr!("rust_settings.ctx_ext_quick").into(),
                tr!("rust_settings.ctx_ext_quick_hint").into(),
            ));
            noted = true;
        }
        push_menu_entries(&mut rows, entries);
    };
    push_section(tr!("rust_settings.ctx_cloud_storage"), cloud);
    push_section(tr!("rust_settings.ctx_app_extensions"), apps);
    push_section(tr!("rust_settings.ctx_windows_extensions"), builtin);
    rows
}

pub(crate) fn shortcuts_rows() -> Vec<Row> {
    use winrust_common::shortcuts::{self as sc, TOOLS};
    let installed = sc::tool_exe().is_some();
    let custom = sc::ALL.iter().filter(|&&a| sc::get(a) != a.default()).count();
    let status = if custom == 0 {
        tr!("rust_settings.defaults").into()
    } else {
        trf!("rust_settings.modified", custom)
    };
    let action_label = if installed {
        tr!("rust_settings.open_winrust_shortcuts")
    } else {
        tr!("rust_settings.edit_shortcuts_txt_in_notepad")
    };
    let mut rows = vec![
        Row::Item(action_label.into(), status, Cmd::OpenShortcuts(None)),
        Row::Info(
            tr!("rust_settings.takes_effect_2").into(),
            tr!("rust_settings.immediately_in_running_tools_no_restart").into(),
        ),
    ];
    let tools: Vec<_> = TOOLS.into_iter().filter(|t| t.is_installed()).collect();
    if tools.is_empty() {
        rows.push(Row::Info(tr!("rust_settings.installed_tools").into(), tr!("rust_settings.none_found").into()));
        return rows;
    }
    for tool in tools {
        rows.push(Row::Header(tool.name().into()));
        for &act in &sc::ALL {
            if act.tool() == tool {
                rows.push(Row::Item(act.label().into(), sc::get(act).display(), Cmd::OpenShortcuts(Some(tool.id()))));
            }
        }
    }
    rows
}

/// The rows of the pages that change by themselves; the others are built once.
pub(crate) fn dynamic(page: usize, apps: &mut Option<Vec<ext::App>>) -> Option<Vec<Row>> {
    match page {
        0 => Some(display_rows()),
        1 => Some(sound_rows()),
        2 => Some(power_rows()),
        NET_PAGE => Some(network_rows()),
        BT_PAGE => Some(bt_rows()),
        APPS_PAGE => {
            if let Some(list) = ext::take_programs() {
                // A removed or moved row must not inherit a pending confirmation or hover.
                if apps.is_some() { APP.with_borrow_mut(|a| (a.armed, a.hover) = (None, None)); }
                *apps = Some(list);
            }
            let Some(list) = apps else {
                return Some(vec![Row::Header(tr!("rust_settings.loading").into())]);
            };
            if APP.with_borrow_mut(|a| fallback_unmatched_auto_query(a, list)) {
                let h = MAIN.load(std::sync::atomic::Ordering::Relaxed) as HWND;
                if !h.is_null() {
                    unsafe { set_app_search_text(h, "") };
                }
            }
            ext::measure_app_sizes(list, ping);
            let order = APP_ORDER.lock().map_or(AppOrder::Name, |o| *o);
            Some(APP.with_borrow(|a| apps_rows(list, &a.app_query, order)))
        }
        WU_PAGE => Some(wu_rows()),
        DEFAULT_APPS_PAGE => Some(default_apps::rows()),
        TOPBAR_PAGE => Some(topbar_opts::rows()),
        MENU_PAGE => Some(menu_rows()),
        SECURITY_PAGE => Some(security::rows()),
        SHORTCUTS_PAGE => Some(shortcuts_rows()),
        WINRUST_UPDATE_PAGE => Some(winrust_update_rows()),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use wu::Which::{All, Available, Picked};

    /// `available` updates that Windows installs by itself and `optional` ones, the first two of these picked.
    fn waiting(available: usize, optional: usize) -> wu::State {
        let update = |i: usize| wu::Found { id: i.to_string(), title: String::new(), optional: i < optional, driver: false };
        wu::State { found: Some((0..available + optional).map(update).collect()), picked: (0..optional.min(2)).map(|i| i.to_string()).collect(), ..Default::default() }
    }

    /// What the install rows of the page install, from the top, and the "select all" switch.
    fn buttons(s: &wu::State) -> (Vec<wu::Which>, Option<bool>) {
        let rows = wu_rows_of(s);
        let installs = rows.iter().filter_map(|r| match r { Row::Item(_, _, Cmd::Install(w)) => Some(*w), _ => None }).collect();
        (installs, rows.iter().find_map(|r| match r { Row::Optional(Cmd::PickAllUpdates, _, on) => Some(*on), _ => None }))
    }

    #[test]
    fn install_all_and_select_all_appear_only_when_they_add_something() {
        assert_eq!(buttons(&waiting(1, 0)), (vec![Available], None), "\"Download and install\" takes everything");
        assert_eq!(buttons(&waiting(1, 1)), (vec![Available, All, Picked], None), "one update has its own switch");
        assert_eq!(buttons(&waiting(1, 2)), (vec![Available, All, Picked], Some(true)));
        assert_eq!(buttons(&waiting(1, 3)), (vec![Available, All, Picked], Some(false)), "one is not picked");
        assert_eq!(buttons(&waiting(0, 2)), (vec![All, Picked], Some(true)));
        let busy = wu::State { busy: Some(String::new()), ..waiting(1, 2) };
        assert_eq!(buttons(&busy), (vec![], Some(true)), "no second install while one runs");
    }

    #[test]
    fn every_update_that_a_button_installs_is_on_the_page() {
        let rows = wu_rows_of(&waiting(40, 50));
        assert_eq!(rows.iter().filter(|r| matches!(r, Row::Optional(Cmd::PickUpdate(_), ..))).count(), 50);
        let empty = wu_rows_of(&waiting(0, 50));
        assert_eq!(rows.len() - empty.len(), 40 + 1, "40 updates and \"Download and install\"");
    }

    #[test]
    fn each_update_of_the_last_install_shows_what_became_of_it() {
        let mut s = waiting(2, 1);
        let list = s.found.clone().unwrap();
        let failed = wu::Outcome::Failed(windows::core::HRESULT(0x8024_0016_u32 as i32));
        s.results = vec![(list[1].clone(), failed), (wu::Found { id: "gone".into(), title: "gone".into(), optional: false, driver: false }, wu::Outcome::Installed)];
        let rows = wu_rows_of(&s);
        let shown: Vec<_> = rows.iter().filter_map(|r| match r { Row::Hint(r, why) => Some((matches!(**r, Row::State(_, _, Tone::Good)), why.contains("0x80240016"))), _ => None }).collect();
        assert_eq!(shown, [(false, true), (true, false)]);
        assert_eq!(rows.len(), wu_rows_of(&waiting(2, 1)).len() + 1, "the one that failed is not listed a second time");
    }

    #[test]
    fn the_status_counts_the_optional_updates_when_only_these_wait() {
        let up_to_date = wu_status(&waiting(0, 0));
        assert!(wu_status(&waiting(0, 8)).contains('8'));
        assert_ne!(wu_status(&waiting(0, 8)), up_to_date);
        assert!(wu_status(&waiting(3, 8)).contains('3') && !wu_status(&waiting(3, 8)).contains('8'));
    }
}
