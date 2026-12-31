use crate::{startup, store, sys};
use std::{collections::HashSet, ptr::{null, null_mut}};
use winapi::shared::windef::{HMENU, HWND};
use super::*;

impl App {
    pub(super) fn selected_row(&self) -> Option<Row> {
        let ui = self.ui.borrow();
        ui.sel.as_ref().and_then(|k| ui.rows.iter().find(|r| &r.key == k).cloned())
    }

    pub(super) fn row_menu(&self) -> Vec<MI> {
        let page = self.ui.borrow().page;
        // grey where there is nothing to do, like the buttons above the list
        let act = |text, act, b| if self.btn_enabled(&self.ui.borrow(), &self.data.borrow(), b) { MI::Item(text, act) } else { MI::Dim(text) };
        match page {
            Page::Processes | Page::Users | Page::Details => {
                let mut v = vec![];
                let pids = self.selected_row().map(|r| r.pids).unwrap_or_default();
                let (prio, half) = (shared(&pids, sys::priority_class), shared(&pids, sys::half_the_cores));
                let eff = !pids.is_empty() && pids.iter().all(|p| self.data.borrow().efficiency.contains(p));
                if let Some(r) = self.selected_row() {
                    if r.expandable {
                        v.push(MI::Item(if r.expanded { tr!("rtaskmgr.collapse") } else { tr!("rtaskmgr.expand") }, Act::Toggle));
                        v.push(MI::Sep);
                    }
                    if crate::restart::offered(&r) {
                        v.push(MI::Item(crate::restart::label(), Act::Restart));
                    }
                }
                v.extend([
                    MI::Item(tr!("rtaskmgr.end_task"), Act::EndTask),
                    MI::Item(tr!("rtaskmgr.end_process_tree"), Act::EndTree),
                    MI::Check(tr!("rtaskmgr.efficiency_mode"), Act::Efficiency, eff),
                    MI::Item(tr!("rtaskmgr.suspend"), Act::Suspend(true)),
                    MI::Item(tr!("rtaskmgr.resume"), Act::Suspend(false)),
                    MI::Sep,
                    MI::Sub(tr!("rtaskmgr.priority"), sys::PRIORITIES.iter().map(|p| MI::Radio(p.0, Act::Prio(p.1), prio == Some(p.1))).collect()),
                    MI::Sub(tr!("rtaskmgr.cpu_cores"), vec![MI::Radio(tr!("rtaskmgr.all_cores"), Act::Affinity(false), half == Some(false)), MI::Radio(tr!("rtaskmgr.half_of_the_cores_only"), Act::Affinity(true), half == Some(true))]),
                    MI::Sep,
                    MI::Item(tr!("rtaskmgr.open_file_location"), Act::OpenDir),
                    MI::Item(tr!("rtaskmgr.copy_command_line"), Act::CopyCmd),
                    MI::Item(tr!("rtaskmgr.properties"), Act::Properties),
                    MI::Sep,
                    MI::Item(tr!("rtaskmgr.rule_lower_priority_when_cpu_25_for_over"), Act::RuleLower),
                    MI::Item(tr!("rtaskmgr.rule_notify_when_cpu_25_for_over_60_s"), Act::RuleNotify),
                ]);
                let d = self.data.borrow();
                if page != Page::Details {
                    v.insert(v.iter().rposition(|m| matches!(m, MI::Item(_, Act::OpenDir))).unwrap_or(0), details(true));
                }
                if let Some(name) = priority_rule_name(&d.procs, &pids) {
                    v.push(priority_rule_menu(d.rules.iter().filter(|r| r.enabled && r.proc == name).find_map(rule_priority)));
                }
                v
            }
            Page::Services => vec![act(tr!("rtaskmgr.start_service"), Act::SvcStart, Btn::SvcStart), act(tr!("rtaskmgr.stop_service"), Act::SvcStop, Btn::SvcStop), MI::Sep, details(self.selected_row().is_some_and(|r| r.pids != [0]))],
            Page::Startup => vec![act(tr!("rtaskmgr.enable"), Act::StartEnable, Btn::StartEnable), act(tr!("rtaskmgr.disable"), Act::StartDisable, Btn::StartDisable), MI::Sep, MI::Item(tr!("rtaskmgr.open_file_location"), Act::OpenDir), MI::Item(tr!("rtaskmgr.properties"), Act::Properties)],
            Page::Rules => {
                let rule = self.selected_row().and_then(|r| r.key.parse::<usize>().ok())
                    .and_then(|i| self.data.borrow().rules.get(i).cloned());
                let enabled = rule.as_ref().is_some_and(|r| r.enabled);
                let mut items = vec![
                    MI::Check(tr!("rtaskmgr.enabled"), Act::RuleToggle, enabled),
                    MI::Item(tr!("rtaskmgr.delete_rule"), Act::RuleDelete),
                ];
                if let Some(class) = rule.as_ref().and_then(rule_priority) {
                    items.insert(0, priority_rule_menu(Some(class)));
                }
                items
            }
            Page::Boost => {
                let allowed = self.selected_row().as_ref().and_then(speed::action);
                page_buttons(Page::Boost).into_iter().map(|(btn, label, _)| {
                    if Some(btn) == allowed { MI::Item(label, if btn == Btn::BoostOn { Act::BoostOn } else { Act::BoostOff }) }
                    else { MI::Dim(label) }
                }).collect()
            }
            _ => vec![],
        }
    }

    pub(super) fn more_menu(&self) -> Vec<MI> {
        let d = self.data.borrow();
        vec![
            MI::Item(tr!("rtaskmgr.run_new_task"), Act::RunTask),
            MI::Item(tr!("rtaskmgr.export_to_csv"), Act::Export),
            MI::Sep,
            MI::Sub(tr!("rtaskmgr.theme"), if crate::ui::theme_fixed() { vec![MI::Dim(crate::ui::theme_fixed_note())] } else { vec![MI::Check(tr!("rtaskmgr.light"), Act::SetTheme(0), d.cfg.theme == 0), MI::Check(tr!("rtaskmgr.dark"), Act::SetTheme(1), d.cfg.theme == 1), MI::Check(tr!("rtaskmgr.system"), Act::SetTheme(2), d.cfg.theme == 2)] }),
            MI::Item(tr!("rtaskmgr.settings"), Act::Go(Page::Settings)),
        ]
        .into_iter()
        .chain((!d.is_admin).then_some([MI::Sep, MI::Item(tr!("rtaskmgr.restart_as_administrator"), Act::RelaunchAdmin)]).into_iter().flatten())
        .collect()
    }

    /// Меню по правой кнопке на странице «Производительность», как в диспетчере задач Windows.
    /// «Изменить график на» и «Показать время ядра» относятся только к ЦП.
    pub(super) fn perf_menu(&self, include_selected_gpu: bool) -> Vec<MI> {
        let d = self.data.borrow();
        let sel = self.ui.borrow().perf_sel;
        perf_menu_items(sel, &d.gpus, &d.cfg, include_selected_gpu)
    }

    /// Текст выбранного ресурса для буфера обмена: заголовок, устройство, показатели и сведения.
    pub(super) fn perf_text(&self) -> String {
        let d = self.data.borrow();
        let sel = self.ui.borrow().perf_sel;
        let items = perf_items(&d);
        let Some(it) = items.iter().find(|i| i.kind == sel).or_else(|| items.first()) else { return String::new() };
        let mut out = it.big_title.clone();
        if !it.device.is_empty() {
            out += &format!("\t{}", it.device);
        }
        out.push('\n');
        for (k, v) in it.stats.iter().chain(it.facts.iter()) {
            // подписи кончаются на «:», «：» (китайский, японский) или « :» (французский)
            out += &format!("{}\t{}\n", k.trim_end_matches([':', '：']).trim_end(), v);
        }
        out
    }

    pub fn tray_menu(&self) -> Vec<MI> {
        let d = self.data.borrow();
        vec![
            MI::Item(tr!("rtaskmgr.show_window"), Act::ShowWindow),
            MI::Sep,
            MI::Check(tr!("rtaskmgr.closing_the_window_minimizes_to_tray"), Act::ToggleTray, d.cfg.to_tray),
            MI::Check(tr!("rtaskmgr.start_with_windows"), Act::ToggleAutostart, startup::self_autostart()),
            MI::Check(tr!("rtaskmgr.per_process_network_etw_administrator"), Act::ToggleEtw, d.etw.is_some()),
            MI::Sep,
        ]
        .into_iter()
        .chain((!d.is_admin).then_some(MI::Item(tr!("rtaskmgr.restart_as_administrator"), Act::RelaunchAdmin)))
        .chain([MI::Item(tr!("rtaskmgr.exit"), Act::Exit)])
        .collect()
    }

    pub fn show_menu(&self, hwnd: HWND, items: &[MI], x: i32, y: i32) -> Option<Act> {
        if items.is_empty() {
            return None;
        }
        set_menu_theme(self.ui.borrow().th.dark);
        let mut acts: Vec<Act> = vec![];
        let menu = build_menu(items, &mut acts);
        let id = unsafe {
            SetForegroundWindow(hwnd);
            TrackPopupMenuEx(menu, winrust_common::popup_layout() | TPM_RETURNCMD | TPM_RIGHTBUTTON | TPM_NONOTIFY, x, y, hwnd, null_mut())
        };
        unsafe { DestroyMenu(menu) };
        (id > 0).then(|| acts[id as usize - 1])
    }

    // ================= действия =================
}

/// Grey for a service that is not running.
fn details(running: bool) -> MI {
    let text = tr!("rtaskmgr.go_to_details");
    if running { MI::Item(text, Act::Details) } else { MI::Dim(text) }
}

fn build_menu(items: &[MI], acts: &mut Vec<Act>) -> HMENU {
    unsafe {
        let m = CreatePopupMenu();
        for it in items {
            match it {
                MI::Item(t, a) => {
                    acts.push(*a);
                    AppendMenuW(m, MF_STRING, acts.len(), wide(t).as_ptr());
                }
                MI::Check(t, a, on) => {
                    acts.push(*a);
                    AppendMenuW(m, MF_STRING | if *on { MF_CHECKED } else { 0 }, acts.len(), wide(t).as_ptr());
                }
                MI::Radio(t, a, on) => {
                    acts.push(*a);
                    let mut text = wide(t);
                    let mut mii: MENUITEMINFOW = std::mem::zeroed();
                    mii.cbSize = size_of::<MENUITEMINFOW>() as u32;
                    mii.fMask = MIIM_FTYPE | MIIM_STATE | MIIM_ID | MIIM_STRING;
                    mii.fType = MFT_STRING | MFT_RADIOCHECK;
                    mii.fState = if *on { MFS_CHECKED } else { 0 };
                    mii.wID = acts.len() as u32;
                    mii.dwTypeData = text.as_mut_ptr();
                    InsertMenuItemW(m, GetMenuItemCount(m) as u32, 1, &mii);
                }
                MI::Dim(t) => {
                    AppendMenuW(m, MF_STRING | MF_GRAYED, 0, wide(t).as_ptr());
                }
                MI::Sep => {
                    AppendMenuW(m, MF_SEPARATOR, 0, null());
                }
                MI::Sub(t, sub) => {
                    let h = build_menu(sub, acts);
                    AppendMenuW(m, MF_POPUP, h as usize, wide(t).as_ptr());
                }
            }
        }
        m
    }
}

/// Тёмные/светлые системные меню (недокументированные функции uxtheme: 135 — AllowDarkModeForApp / SetPreferredAppMode, 136 — FlushMenuThemes).
pub fn set_menu_theme(dark: bool) {
    winrust_common::style::set_menu_theme(!dark);
}


pub(super) fn priority_rule_name(procs: &[Proc], pids: &[u32]) -> Option<String> {
    let names: HashSet<String> = pids.iter().map(|pid|
        procs.iter().find(|p| p.pid == *pid).map(|p| p.name.to_lowercase())
    ).collect::<Option<_>>()?;
    if names.len() != 1 { return None; }
    let name = names.into_iter().next()?;
    (!CRITICAL.contains(&name.as_str())).then_some(name)
}

fn rule_priority(r: &store::Rule) -> Option<u32> {
    if let store::RuleAct::Priority(class) = r.act { Some(class) } else { None }
}

/// What all of these processes have in common, None when they differ.
pub(super) fn shared<T: PartialEq>(pids: &[u32], of: impl Fn(u32) -> Option<T>) -> Option<T> {
    let first = of(*pids.first()?)?;
    pids[1..].iter().all(|&p| of(p).as_ref() == Some(&first)).then_some(first)
}

pub(super) fn priority_rule_menu(current: Option<u32>) -> MI {
    MI::Sub(tr!("rtaskmgr.always_use_priority"), sys::PRIORITIES.iter().map(|p| MI::Radio(p.0, Act::RulePriority(p.1), current == Some(p.1))).collect())
}

fn push_gpu_visibility_items(v: &mut Vec<MI>, cfg: &store::Settings) {
    v.push(MI::Check(
        tr!("rtaskmgr.hide_virtual_gpus"),
        Act::ToggleHideVirtualGpus,
        cfg.hide_virtual_gpu,
    ));
    if !cfg.hide_gpu.is_empty() {
        v.push(MI::Item(
            tr!("rtaskmgr.show_hidden_gpus"),
            Act::ShowHiddenGpus,
        ));
    }
}

pub(super) fn perf_menu_items(sel: PerfKind, gpus: &[GpuState], cfg: &store::Settings, include_selected_gpu: bool) -> Vec<MI> {
    let cpu = sel == PerfKind::Cpu;
    let gpu_sel = include_selected_gpu
        .then(|| match sel {
            PerfKind::Gpu(i) if gpus.get(i).is_some_and(|g| !g.adapter.npu && !crate::gpu::filter::is_hidden(g, cfg)) => Some(i),
            _ => None,
        })
        .flatten();
    let g = cfg.cpu_graph;
    let mut v: Vec<MI> = vec![];
    if cpu {
        v.push(MI::Sub(tr!("rtaskmgr.change_graph_to"), vec![
            MI::Radio(tr!("rtaskmgr.overall_utilization"), Act::CpuGraph(0), g == 0),
            MI::Radio(tr!("rtaskmgr.logical_processors"), Act::CpuGraph(1), g == 1),
            // вида по узлам NUMA пока нет: пункт серый на любой машине, а не включённый, но рисующий общую загрузку
            MI::Dim(tr!("rtaskmgr.numa_nodes")),
        ]));
        v.push(MI::Check(tr!("rtaskmgr.show_kernel_times"), Act::ToggleKernelTimes, cfg.kernel_times));
        v.push(MI::Sep);
    }
    if let Some(i) = gpu_sel {
        v.push(MI::Item(
            tr!("rtaskmgr.hide_this_gpu"),
            Act::HideGpu(i),
        ));
        push_gpu_visibility_items(&mut v, cfg);
        v.push(MI::Sep);
    }
    v.push(MI::Check(tr!("rtaskmgr.graph_summary_view"), Act::ToggleSummary, cfg.summary));
    v.push(MI::Sub(tr!("rtaskmgr.view"), vec![
        MI::Item(tr!("rtaskmgr.refresh_now"), Act::RefreshNow),
        MI::Sub(tr!("rtaskmgr.update_speed"), vec![
            MI::Radio(tr!("rtaskmgr.high"), Act::SetSpeed(0), cfg.speed == 0),
            MI::Radio(tr!("rtaskmgr.normal"), Act::SetSpeed(1), cfg.speed == 1),
            MI::Radio(tr!("rtaskmgr.low"), Act::SetSpeed(2), cfg.speed == 2),
            MI::Radio(tr!("rtaskmgr.paused"), Act::SetSpeed(3), cfg.speed == 3),
        ]),
    ]));
    if gpu_sel.is_none() {
        v.push(MI::Sep);
        push_gpu_visibility_items(&mut v, cfg);
    }
    v.push(MI::Sep);
    v.push(MI::Item(tr!("rtaskmgr.copy_ctrl_c"), Act::CopyPerf));
    v
}

#[cfg(test)]
mod tests {
    use super::*;

    fn acts(items: &[MI]) -> Vec<Act> {
        let mut out = vec![];
        for it in items {
            match it {
                MI::Item(_, a) | MI::Check(_, a, _) | MI::Radio(_, a, _) => out.push(*a),
                MI::Sub(_, sub) => out.extend(acts(sub)),
                MI::Dim(_) | MI::Sep => {}
            }
        }
        out
    }

    fn mk_gpu(name: &str, npu: bool) -> GpuState {
        GpuState {
            adapter: crate::gpu::Adapter { name: name.into(), npu, ..Default::default() },
            reg: Default::default(),
            util: 0.0,
            ded_used: 0,
            shr_used: 0,
            temp: None,
            series: Default::default(),
        }
    }

    #[test]
    fn perf_menu_offers_gpu_hide_on_gpu_tile_and_restore_everywhere() {
        let gpus = vec![mk_gpu("AMD Radeon(TM) 610M", false), mk_gpu("NPU Compute Accelerator Device", true)];
        let mut cfg = store::Settings::default();

        // GPU tile with nothing hidden yet: Hide this GPU + Hide virtual GPUs, no Show hidden GPUs.
        let gpu_acts = acts(&perf_menu_items(PerfKind::Gpu(0), &gpus, &cfg, true));
        assert!(gpu_acts.contains(&Act::HideGpu(0)));
        assert!(gpu_acts.contains(&Act::ToggleHideVirtualGpus));
        assert!(!gpu_acts.contains(&Act::ShowHiddenGpus));

        // Empty sidebar area while GPU is selected: no Hide this GPU, still offers Hide virtual GPUs.
        let empty_acts = acts(&perf_menu_items(PerfKind::Gpu(0), &gpus, &cfg, false));
        assert!(!empty_acts.contains(&Act::HideGpu(0)));
        assert!(empty_acts.contains(&Act::ToggleHideVirtualGpus));

        // NPU tile: no Hide this GPU.
        let npu_acts = acts(&perf_menu_items(PerfKind::Gpu(1), &gpus, &cfg, true));
        assert!(!npu_acts.contains(&Act::HideGpu(1)));
        assert!(npu_acts.contains(&Act::ToggleHideVirtualGpus));

        // Once a GPU is hidden by name, CPU/Memory/empty sidebar menu exposes Show hidden GPUs.
        cfg.hide_gpu.push("AMD Radeon(TM) 610M".into());
        let cpu_acts = acts(&perf_menu_items(PerfKind::Cpu, &gpus, &cfg, true));
        assert!(!cpu_acts.contains(&Act::HideGpu(0)));
        assert!(cpu_acts.contains(&Act::ToggleHideVirtualGpus));
        assert!(cpu_acts.contains(&Act::ShowHiddenGpus));
    }
}

