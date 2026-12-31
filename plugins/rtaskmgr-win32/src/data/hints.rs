use crate::{store::RuleAct, sys};
use std::collections::HashMap;
use super::{CRITICAL, Data, Proc, group_key};

impl Data {
    pub(super) fn apply_rules(&mut self, step: u32) -> Vec<String> {
        let mut notes: Vec<String> = vec![];
        for ri in 0..self.rules.len() {
            let rule = self.rules[ri].clone();
            for p in self.procs.iter().filter(|p| rule.matches(&p.name)) {
                if let RuleAct::Priority(class) = rule.act {
                    if !CRITICAL.contains(&p.name.to_lowercase().as_str()) && sys::ensure_priority(p.pid, &p.name, class) {
                        self.rules[ri].hits += 1;
                    }
                    continue;
                }
                // An explicit priority takes precedence over the CPU-threshold lowering rule.
                if rule.act == RuleAct::Lower && self.rules.iter().any(|r| matches!(r.act, RuleAct::Priority(_)) && r.matches(&p.name)) {
                    self.rule_cnt.remove(&(ri, p.pid));
                    continue;
                }
                if p.cpu > rule.cpu && !CRITICAL.contains(&p.name.to_lowercase().as_str()) {
                    let c = self.rule_cnt.entry((ri, p.pid)).or_insert(0);
                    *c += step;
                    if *c >= rule.secs {
                        *c = 0;
                        match rule.act {
                            RuleAct::Priority(_) => unreachable!(),
                            RuleAct::Lower => {
                                let now = sys::priority_name(p.pid); // «Низкий» уже ниже: не повышать
                                if now != sys::PRIORITIES[0].0 && now != sys::PRIORITIES[1].0 && sys::set_priority(p.pid, sys::PRIORITIES[1].1) {
                                    notes.push(trf!("rtaskmgr.id_rule_pid_used_cpu_0_priority_lowered", p.name, p.pid, rule.cpu));
                                    self.rules[ri].hits += 1;
                                }
                            }
                            RuleAct::Notify => {
                                notes.push(trf!("rtaskmgr.id_pid_has_used_more_than_0_cpu_for_s", p.name, p.pid, rule.cpu, rule.secs));
                                self.rules[ri].hits += 1;
                            }
                        }
                    }
                } else {
                    self.rule_cnt.remove(&(ri, p.pid));
                }
            }
        }
        notes
    }

    /// Главный потребитель ЦП по среднему за 30 с: «имя (N%)».
    pub(super) fn top_consumer(&self) -> String {
        let mut g: HashMap<String, (String, f32)> = HashMap::new();
        for p in &self.procs {
            let e = g.entry(group_key(&p.name)).or_insert((p.name.clone(), 0.0));
            e.1 += p.avg;
        }
        g.into_values().max_by(|a, b| a.1.total_cmp(&b.1)).map_or(String::new(), |(n, v)| format!("{n} ({v:.0}%)"))
    }

    /// Подсказки «что сейчас тормозит» по текущим данным.
    pub fn hints(&self) -> Vec<String> {
        let mut out = vec![];
        let mut groups: HashMap<String, Vec<&Proc>> = HashMap::new();
        for p in &self.procs {
            groups.entry(group_key(&p.name)).or_default().push(p);
        }
        let disp = |g: &[&Proc]| if g.len() > 1 { trf!("rtaskmgr.pcs", g[0].name, g.len()) } else { g[0].name.clone() };
        let avg = |g: &Vec<&Proc>| g.iter().map(|p| p.avg).sum::<f32>();
        let mut gs: Vec<&Vec<&Proc>> = groups.values().collect();
        gs.sort_by(|a, b| avg(b).total_cmp(&avg(a)));
        for g in gs.iter().take(3) {
            let (a, now): (f32, f32) = (avg(g), g.iter().map(|p| p.cpu).sum());
            if a >= 8.0 {
                let mut t = trf!("rtaskmgr.id_cpu_averages_a_0_over_the_last_30_s_now_now_0", disp(g), a = a, now = now);
                if g[0].name.eq_ignore_ascii_case("svchost.exe") {
                    let top = g.iter().max_by(|x, y| x.avg.total_cmp(&y.avg)).unwrap();
                    if let Some(s) = self.svc_pids.get(&top.pid) {
                        t += &trf!("rtaskmgr.the_busiest_svchost_pid_hosts_services", top.pid, s.iter().take(5).cloned().collect::<Vec<_>>().join(", "));
                    }
                }
                out.push(t);
            }
        }
        if self.mem_pct >= 80.0 {
            gs.sort_by_key(|g| std::cmp::Reverse(g.iter().map(|p| p.mem).sum::<u64>()));
            let top: Vec<String> = gs.iter().take(3).map(|g| format!("{} — {}", disp(g), crate::ui::fmt_mem(g.iter().map(|p| p.mem).sum()))).collect();
            out.push(trf!("rtaskmgr.id_memory_is_0_used_biggest_users", self.mem_pct, top.join("; ")));
        }
        let io = self.sample.disk_read + self.sample.disk_write;
        if io > 150.0 * 1_048_576.0 || self.sample.disk_active > 90.0 {
            out.push(trf!("rtaskmgr.id_disk_is_0_busy_read_write_0_mb_s", self.sample.disk_active, io / 1_048_576.0));
        }
        if self.etw.is_some() {
            gs.sort_by(|a, b| b.iter().map(|p| p.net).sum::<f64>().total_cmp(&a.iter().map(|p| p.net).sum::<f64>()));
            if let Some(g) = gs.first() {
                let n: f64 = g.iter().map(|p| p.net).sum();
                if n > 1_000_000.0 {
                    out.push(trf!("rtaskmgr.id_network_moves_1_mb_s_more_than_any_other", disp(g), n / 1e6));
                }
            }
        }
        let high: Vec<String> = gs.iter().filter(|g| g.iter().any(|p| p.reasons.iter().any(|r| r.sev == 3))).map(|g| disp(g)).take(5).collect();
        if !high.is_empty() {
            out.push(trf!("rtaskmgr.suspicious_processes_high_severity_hover", high.join(", ")));
        }
        if self.cpu_total > 90.0 {
            out.push(tr!("rtaskmgr.cpu_is_almost_fully_used_sort_processes").into());
        }
        for (pid, title) in &self.hung {
            let name = self.procs.iter().find(|p| p.pid == *pid).map_or_else(|| format!("PID {pid}"), |p| p.name.clone());
            out.push(trf!("rtaskmgr.not_responding_the_window_hangs_wait_or", name = name, title = title));
        }
        let drv = self.dpc_pct + self.intr_pct;
        if drv >= 5.0 {
            out.push(trf!("rtaskmgr.id_drivers_took_1_of_cpu_time_dpc_1_interrupts_1_no", drv, self.dpc_pct, self.intr_pct));
        }
        if self.sample.disk_ms > 50.0 && self.sample.disk_active > 50.0 {
            out.push(trf!("rtaskmgr.id_the_disk_responds_slowly_0_ms_per_request_at_0_b", self.sample.disk_ms, self.sample.disk_active));
        }
        if let Some(dk) = paging_thrash_disk(&self.sample.disks, self.sample.mem_pages_per_sec, self.mem_pct, |dk| {
            crate::hw::has_page_file(&dk.letters)
                || self.pools.iter().any(|p| p.members.contains(&dk.number) && crate::hw::has_page_file(&p.letters))
        }) {
            out.push(trf!("rtaskmgr.id_ram_disk_paging_thrash_disk_0_pages_s_at_1_ms_la", dk.number, self.sample.mem_pages_per_sec, dk.ms));
        }
        let total = self.mem_total;
        if total > 0 && self.sample.mem_free < total / 20 && self.sample.mem_standby > 1 << 30 {
            out.push(trf!("rtaskmgr.almost_no_free_memory_while_the_standby", crate::ui::fmt_mem(self.sample.mem_free), crate::ui::fmt_mem(self.sample.mem_standby)));
        }
        if out.is_empty() {
            out.push(tr!("rtaskmgr.all_good_no_process_uses_noticeably_more").into());
        }
        if self.cpu_has_prev && drv < 5.0 {
            out.push(trf!("rtaskmgr.id_drivers_are_fine_dpc_1_interrupts_1_of_cpu_time", self.dpc_pct, self.intr_pct));
        }
        if self.is_admin {
            out.extend(boot_hint(crate::startup::boot_log()));
        }
        out
    }
}

/// Picks the first disk experiencing RAM↔disk paging thrash, gated on disks that actually host a pagefile.
pub(crate) fn paging_thrash_disk(
    disks: &[crate::perf::DiskSample],
    pages_per_sec: f64,
    mem_pct: f32,
    mut has_pagefile: impl FnMut(&crate::perf::DiskSample) -> bool,
) -> Option<&crate::perf::DiskSample> {
    disks.iter().find(|dk| {
        crate::perf::classify_saturation(dk.active, dk.ms, dk.queue_len, pages_per_sec, mem_pct, has_pagefile(dk))
            == crate::perf::DiskSaturation::PagingThrash
    })
}

/// Последние загрузки Windows и что их замедлило (журнал Diagnostics-Performance).
pub fn boot_hint(log: &crate::startup::BootLog) -> Option<String> {
    let s = |ms: u32| crate::model::dec(ms as f64 / 1000.0, 0);
    let first = log.boots.first()?;
    let times: Vec<String> = log.boots.iter().take(5).map(|b| s(b.1)).collect();
    let mut t = trf!("rtaskmgr.windows_boot_last_s_s_to_the_desktop_bef", s(first.1), first.0, s(first.2), times[1..].join(", "));
    if times.len() == 1 {
        t = trf!("rtaskmgr.windows_boot_s_s_to_the_desktop", s(first.1), first.0, s(first.2));
    }
    let slow: Vec<String> = log.slow.iter().take(5).map(|x| trf!("rtaskmgr.s", if x.1.is_empty() { &x.0 } else { &x.1 }, crate::model::dec(x.2 as f64 / 1000.0, 1))).collect();
    if !slow.is_empty() {
        t += &trf!("rtaskmgr.the_worst_slowdowns_disable_them_on_the", slow.join(", "));
    }
    Some(t)
}

#[cfg(test)]
mod boot_tests {
    #[test]
    fn boot_hint_text() {
        let mut log = crate::startup::BootLog::default();
        assert_eq!(super::boot_hint(&log), None);
        log.boots = vec![("2026-11-20 08:15".into(), 41_000, 15_000), ("2026-11-19 09:00".into(), 52_400, 18_000)];
        log.slow = vec![("onedrive.exe".into(), "Microsoft OneDrive".into(), 2100)];
        let h = super::boot_hint(&log).unwrap();
        assert!(h.contains("последняя 41 с") && h.contains("Предыдущие: 52 с") && h.contains("Microsoft OneDrive (+2,1 с)"), "{h}");
    }

    #[test]
    fn driver_hint_follows_cpu_has_prev_and_threshold() {
        let mut d = crate::data::Data::new(crate::store::Settings::default());
        d.cpu_has_prev = false;
        d.dpc_pct = 0.2;
        d.intr_pct = 0.1;
        assert!(!d.hints().iter().any(|h| h.contains("DPC")));

        d.cpu_has_prev = true;
        assert!(d.hints().iter().any(|h| h.contains("Драйверы в норме") && h.contains("DPC 0.2%")));

        d.dpc_pct = 4.0;
        d.intr_pct = 1.5;
        let hs = d.hints();
        assert!(hs.iter().any(|h| h.contains("Драйверы заняли")));
        assert!(!hs.iter().any(|h| h.contains("Драйверы в норме")));
    }

    #[test]
    fn data_hints_reports_paging_thrash_under_memory_pressure() {
        let Some(pf_letter) = ["C:", "D:", "E:", "F:"].into_iter().find(|l| crate::hw::has_page_file(l)) else {
            return;
        };
        let mut d = crate::data::Data::new(crate::store::Settings::default());
        d.sample.mem_pages_per_sec = 40.0;
        d.sample.disks = vec![crate::perf::DiskSample {
            number: 0,
            letters: pf_letter.into(),
            active: 65.0,
            rd: 0.0,
            wr: 0.0,
            ms: 28.0,
            queue_len: 1.5,
            split_io: 0.0,
        }];
        d.mem_pct = 55.0;
        assert!(!d.hints().iter().any(|h| h.contains("Подкачка ОЗУ↔диск")));
        d.mem_pct = 86.0;
        assert!(d.hints().iter().any(|h| h.contains("Подкачка ОЗУ↔диск (Диск 0)")));
    }

    #[test]
    fn paging_thrash_disk_skips_non_pagefile_drives_and_respects_mem_gate() {
        let game_hdd = crate::perf::DiskSample { number: 0, letters: "D:".into(), active: 95.0, ms: 40.0, queue_len: 3.0, ..Default::default() };
        let sys_hdd = crate::perf::DiskSample { number: 1, letters: "C:".into(), active: 85.0, ms: 30.0, queue_len: 2.0, ..Default::default() };
        let disks = [game_hdd, sys_hdd];
        // Even though Disk 0 (D:) comes first and is busy, only Disk 1 (C:) hosts the pagefile -> picks Disk 1.
        let picked = super::paging_thrash_disk(&disks, 25.0, 90.0, |dk| dk.letters.contains("C:"));
        assert_eq!(picked.map(|d| d.number), Some(1));
        // Below 80% memory usage, no disk is attributed to paging thrash.
        assert!(super::paging_thrash_disk(&disks, 25.0, 75.0, |dk| dk.letters.contains("C:")).is_none());
    }
}

