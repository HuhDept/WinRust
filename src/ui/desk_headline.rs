//! Bottom-center headline and live dynamic summary / hover status on Desktop view.
use super::*;

pub(crate) unsafe fn headline(ui: &Ui, s: &State, over: Option<usize>) {
    let (msg, ok) = MSG.lock().unwrap().clone();
    let all = REMOVING_ALL.get();
    let red = rgb(255, 176, 168);
    let amber = rgb(242, 212, 152);
    let (head, sub, fg) = match s.page {
        0 => {
            let head = if s.upd {
                tr!("installer.update_4")
            } else {
                tr!("installer.click_what_you_want_to_install_or_replac")
            };
            let sum = current_summary();
            let sum_text = summary_line(sum);
            let (sub, fg) = if let Some(i) = over {
                let d = if PLUGINS[i].name == "wintools" { wt_hover_desc(PLUGINS[i].desc.get()) } else { kept_text(PLUGINS[i].name).unwrap_or(PLUGINS[i].desc.get()).to_string() };
                (d, SOFT)
            } else if !msg.is_empty() {
                (format!("{msg}\n{sum_text}"), if ok { SOFT } else { red })
            } else if !winrust_common::proc::elevated() {
                (tr!("installer.not_an_administrator_run_the_installer_a").into(), red)
            } else if s.upd {
                (tr!("installer.the_ticked_components_are_updated_from_t").into(), SOFT)
            } else if LTSC_NOTE.get() {
                (format!("{sum_text}\n{}", ltsc_notice()), amber)
            } else if sum.permanent > 0 {
                (format!("{sum_text}\n{}", tr!("installer.the_removed_windows_apps_do_not_come_bac")), red)
            } else {
                (sum_text, SOFT)
            };
            (head, sub, fg)
        }
        2 => {
            let head = if all { tr!("installer.removing_winrust") } else { tr!("installer.installing_winrust") };
            let now = match s.steps.iter().position(|&(i, _)| i == s.job) {
                _ if all => tr!("installer.bringing_the_stock_windows_parts_back").to_string(),
                Some(q) => format!("{}: {}  ({} / {})", if s.steps[q].1 { tr!("installer.installing_2") } else { tr!("installer.removing_2") }, PLUGINS[s.job].title.get(), q + 1, s.steps.len()),
                None => tr!("installer.preparing_and_making_a_restore_point").to_string(),
            };
            (head, format!("{now}\n{}", tr!("installer.keep_the_window_open_until_it_finishes_t")), SOFT)
        }
        _ => {
            let head = match (ok, all) {
                (true, true) => tr!("installer.winrust_has_been_removed"),
                (true, false) => tr!("installer.winrust_setup_has_finished"),
                (false, _) => tr!("installer.finished_but_not_everything_worked"),
            };
            let sub = if !ok {
                over.and_then(|i| s.results.iter().find(|r| r.0 == i)).and_then(|r| r.2.clone()).unwrap_or(msg)
            } else if all {
                tr!("installer.windows_search_the_stock_task_manager_th").to_string()
            } else {
                format!("{}\n{msg}", tr!("installer.the_components_are_already_running_no_re"))
            };
            (head, sub, if ok { SOFT } else { red })
        }
    };
    ui.text(head, [40.0, SAY_T, DESK_W - 40.0, SAY_T + 30.0], 20.0, 600, TEXT, DT_CENTER | DT_SINGLELINE | DT_VCENTER | DT_END_ELLIPSIS);
    ui.text(&sub, [60.0, SAY_T + 32.0, DESK_W - 60.0, BAR_T - 4.0], 13.0, 400, fg, DT_CENTER | DT_WORDBREAK | DT_EDITCONTROL | DT_END_ELLIPSIS);
}
