use crate::{startup, store, sys};
use native_windows_gui as nwg;
use std::collections::HashMap;
use super::{*, menus::priority_rule_name};

impl App {
    pub(super) fn act_process(&self, row: &Row, act: Act) {
        let mut pids: Vec<u32> = row.pids.iter().copied().filter(|&p| p != 0).collect();
        if pids.is_empty() {
            return;
        }
        if matches!(act, Act::EndTask | Act::EndTree | Act::Suspend(true)) {
            let d = self.data.borrow();
            let total = pids.len();
            filter_non_critical(&d.procs, &mut pids);
            if pids.len() < total {
                drop(d);
                self.toast(tr!("rtaskmgr.critical_system_processes_csrss_lsass_sm"));
                if pids.is_empty() {
                    return;
                }
            }
        }
        let ask = self.data.borrow().cfg.ask_end;
        if ask && (act == Act::EndTask && pids.len() > 1 || act == Act::EndTree) && !self.confirm(&trf!("rtaskmgr.end_processes_for_a_tree_together_with_t", pids.len())) {
            return;
        }
        let report = |what: &str, ok: usize| {
            self.toast(&if ok == pids.len() { trf!("rtaskmgr.done", ok = ok, what = what) } else {
                trf!("rtaskmgr.of_succeeded", pids.len(), ok = ok, what = what)
            });
        };
        match act {
            Act::EndTask => {
                let ok = pids.iter().filter(|&&p| sys::end(p)).count();
                report(tr!("rtaskmgr.ending"), ok);
            }
            Act::Restart => {
                if crate::restart::start(row) {
                    self.toast(tr!("rtaskmgr.restarting_explorer"));
                }
            }
            Act::EndTree => {
                let all = tree_pids(&self.data.borrow().procs, &pids);
                let ok = all.iter().filter(|&&p| sys::end(p)).count();
                self.toast(&trf!("rtaskmgr.ended_of_with_children", all.len(), ok = ok));
            }
            Act::Prio(c) => report(tr!("rtaskmgr.priority"), pids.iter().filter(|&&p| sys::set_priority(p, c)).count()),
            Act::Suspend(on) => {
                // Windows counts: a program suspended twice needs two resumes, so an already suspended one is left as it is
                let had = self.data.borrow().suspended.clone();
                let ok: Vec<u32> = pids.iter().copied().filter(|p| (on && had.contains(p)) || sys::suspend(*p, on)).collect();
                {
                    let mut d = self.data.borrow_mut();
                    for p in &ok {
                        if on { d.suspended.insert(*p) } else { d.suspended.remove(p) };
                    }
                }
                report(if on { tr!("rtaskmgr.suspending") } else { tr!("rtaskmgr.resuming") }, ok.len());
            }
            Act::Efficiency => {
                let on = !pids.iter().all(|p| self.data.borrow().efficiency.contains(p));
                let ok: Vec<u32> = pids.iter().copied().filter(|&p| sys::set_efficiency(p, on)).collect();
                {
                    let mut d = self.data.borrow_mut();
                    for p in &ok {
                        if on { d.efficiency.insert(*p) } else { d.efficiency.remove(p) };
                    }
                }
                report(if on { tr!("rtaskmgr.efficiency_mode_on") } else { tr!("rtaskmgr.efficiency_mode_off") }, ok.len());
            }
            Act::Affinity(half) => report(tr!("rtaskmgr.core_affinity"), pids.iter().filter(|&&p| sys::set_affinity(p, half)).count()),
            Act::OpenDir | Act::Properties => {
                let d = self.data.borrow();
                let path = pids.iter().find_map(|&p| d.procs.iter().find(|x| x.pid == p).and_then(|x| x.exe.clone()));
                drop(d);
                match path {
                    Some(p) => (if act == Act::OpenDir { winrust_common::reveal } else { sys::properties })(&p.replace("\\..\\", "\\")),
                    None => self.toast(tr!("rtaskmgr.file_path_unavailable_system_or_protecte")),
                }
            }
            Act::CopyCmd => {
                let d = self.data.borrow();
                let cmd = process_cmd(&d, pids[0]);
                drop(d);
                if cmd.is_empty() {
                    self.toast(tr!("rtaskmgr.command_line_unavailable_for_this_proces"));
                } else {
                    nwg::Clipboard::set_data_text(&self.win, &cmd);
                    self.toast(tr!("rtaskmgr.command_line_copied"));
                }
            }
            Act::RulePriority(class) => {
                let mut d = self.data.borrow_mut();
                let Some(name) = priority_rule_name(&d.procs, &pids) else { return };
                store::set_priority_rule(&mut d.rules, &name, class);
                d.reset_rule_timers();
                drop(d);
                self.save_settings();
                self.toast(tr!("rtaskmgr.always_use_priority"));
            }
            Act::RuleLower | Act::RuleNotify => {
                let name = {
                    let d = self.data.borrow();
                    d.procs.iter().find(|p| p.pid == pids[0]).map(|p| p.name.to_lowercase())
                };
                let Some(name) = name else { return };
                let act = if act == Act::RuleLower { store::RuleAct::Lower } else { store::RuleAct::Notify };
                let msg = {
                    let mut d = self.data.borrow_mut();
                    if d.rules.iter().any(|r| r.proc == name && r.act == act) {
                        tr!("rtaskmgr.this_rule_already_exists_rules_page").to_string()
                    } else {
                        d.rules.push(store::Rule { proc: name.clone(), cpu: 25.0, secs: 60, act, hits: 0, enabled: true });
                        trf!("rtaskmgr.rule_added_cpu_25_for_over_60_s", name = name)
                    }
                };
                self.save_settings();
                self.toast(&msg);
            }
            _ => {}
        }
    }

    pub(super) fn act_service(&self, row: &Row, act: Act) {
        let start = match act {
            Act::SvcStart => true,
            Act::SvcStop => false,
            _ => return,
        };
        let n = row.aux.clone();
        self.toast(&match sys::service_ctl(&n, start) {
            Ok(()) => trf!("rtaskmgr.service_command_sent", n = n),
            Err(5) => trf!("rtaskmgr.service_access_denied_run_as_administrat", n = n),
            Err(e) => trf!("rtaskmgr.service_win32_error", e = e, n = n),
        });
    }

    pub(super) fn act_startup(&self, row: &Row, act: Act) {
        let on = match act {
            Act::StartEnable => true,
            Act::StartDisable => false,
            Act::OpenDir | Act::Properties => {
                if let Some(p) = &row.icon_path { if act == Act::OpenDir { winrust_common::reveal(p) } else { sys::properties(p) } }
                return;
            }
            _ => return,
        };
        let item = self.data.borrow().startup.iter().flatten().find(|s| s.key() == row.key).cloned();
        let Some(item) = item else { return };
        let hwnd = self.win.handle.hwnd().map_or(0, |h| h as usize);
        startup::switch(item, on, hwnd, move || unsafe {
            PostMessageW(hwnd as _, STARTUP_SET, 0, 0);
        });
    }

    pub fn on_startup_set(&self) {
        for startup::Switched { name, on, result } in startup::take_done() {
            self.toast(&match result {
                Ok(()) => format!("«{}»: {}", name, if on { tr!("rtaskmgr.enabled_2") } else { tr!("rtaskmgr.disabled_will_not_start_with_windows") }),
                Err(startup::DECLINED) => trf!("rtaskmgr.administrator_rights_needed", name),
                Err(e) => trf!("rtaskmgr.win32_error", name, e = e),
            });
        }
        self.load_startup();
    }

    pub(super) fn act_boost(&self, row: &Row, act: Act) {
        let on = match act {
            Act::BoostOn => true,
            Act::BoostOff => false,
            _ => return,
        };
        let Some(id) = crate::boost::Id::from_key(&row.key) else { return };
        if on && id == crate::boost::Id::Defender && !self.confirm(tr!("rtaskmgr.defender_will_stop_scanning_build_caches")) {
            return;
        }
        if on && id == crate::boost::Id::Vbs && !self.confirm(tr!("rtaskmgr.virtualization_based_security_and_memory")) {
            return;
        }
        // донор токена для программ, которые профиль запустит обратно: sihost.exe работает в каждом сеансе без повышения
        let donors: Vec<u32> = self.data.borrow().procs.iter().filter(|p| p.name.eq_ignore_ascii_case("sihost.exe")).map(|p| p.pid).collect();
        match crate::boost::start(id, on, donors) {
            Ok(()) => self.toast(&trf!("rtaskmgr.running", id.title())),
            Err(e) => self.toast(&format!("{}: {e}", id.title())),
        }
        self.rebuild();
    }

}

pub(super) fn filter_non_critical(procs: &[Proc], pids: &mut Vec<u32>) {
    pids.retain(|&p| procs.iter().find(|x| x.pid == p).is_none_or(|x| !CRITICAL.contains(&x.name.to_lowercase().as_str())));
}

pub(super) fn tree_pids(procs: &[Proc], roots: &[u32]) -> Vec<u32> {
    let starts: HashMap<u32, u64> = procs.iter().map(|p| (p.pid, p.start_time)).collect();
    let parents = tree_parents(procs.iter().map(|p| (p.pid, p.ppid, p.name.as_str())), |p| starts.get(&p).copied().unwrap_or(0));
    descendants(&parents, roots)
}

/// pid -> родитель только для настоящих и не критичных потомков: Windows переиспользует PID, поэтому «родитель»,
/// стартовавший позже процесса (или с неизвестным временем), ему не родитель. Завершать csrss и т.п. нельзя (BSOD).
pub(super) fn tree_parents<'a>(procs: impl Iterator<Item = (u32, u32, &'a str)>, start: impl Fn(u32) -> u64) -> HashMap<u32, u32> {
    procs
        .filter(|&(pid, ppid, name)| start(ppid) != 0 && start(pid) >= start(ppid) && !CRITICAL.contains(&name.to_lowercase().as_str()))
        .map(|(pid, ppid, _)| (pid, ppid))
        .collect()
}

/// pid + все его потомки (по таблице pid -> родитель).
pub fn descendants(parent_of: &HashMap<u32, u32>, roots: &[u32]) -> Vec<u32> {
    let mut out: Vec<u32> = roots.to_vec();
    let mut i = 0;
    while i < out.len() {
        let cur = out[i];
        for (&pid, &par) in parent_of {
            if par == cur && !out.contains(&pid) {
                out.push(pid);
            }
        }
        i += 1;
    }
    out
}

