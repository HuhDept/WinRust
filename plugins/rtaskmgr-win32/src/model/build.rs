use crate::{data::*, suspect};
use std::collections::{BTreeMap, HashMap, HashSet};
use super::{
    Page, Row, dec, exe_from_command, fmt_cpu, fmt_disk_ru, fmt_mem_ru,
    rows::{child_name, friendly, host_of, is_webview, proc_row, section, service_host, shown_mem, sort_pairs, sort_rows, tenths},
    search::Query,
};

pub struct BuildCtx<'a> {
    pub page: Page,
    pub search: &'a str,
    pub expanded: &'a HashSet<String>,
    pub sort: (usize, bool),
}


pub fn build_rows(d: &Data, c: &BuildCtx) -> Vec<Row> {
    let q = c.search.trim().to_lowercase();
    let query = Query::new(d, &q);
    let mut rows: Vec<Row> = match c.page {
        Page::Processes => {
            let mut groups: BTreeMap<String, Vec<&Proc>> = BTreeMap::new();
            let by_pid: HashMap<u32, &Proc> = d.procs.iter().map(|p| (p.pid, p)).collect();
            for p in &d.procs {
                groups.entry(group_key(&host_of(&by_pid, p).name)).or_default().push(p);
            }
            // the suspicion labels are lowercased once per build, not once per process
            let label_hit = [0, 1, 2, 3].map(|s| suspect::label(s).to_lowercase().contains(&q));
            let sev_hit = |p: &Proc| label_hit.get(usize::from(p.reasons.iter().map(|r| r.sev).max().unwrap_or(0))).copied().unwrap_or(false);
            let mut out: Vec<(Row, Vec<Row>)> = vec![];
            for (key, mut members) in groups {
                members.sort_by_key(|p| (is_webview(p), p.pid)); // the app names the group, always the same process of it
                let found: Vec<&Proc> = members.iter().copied().filter(|p| query.finds(p) || sev_hit(p)).collect();
                if found.is_empty() {
                    continue;
                }
                let multi = members.len() > 1;
                // a search that found only some of the processes opens the group on them; the web views come with their app
                let own = members.iter().filter(|p| is_webview(p) == is_webview(members[0])).count();
                let part = found.iter().filter(|p| is_webview(p) == is_webview(members[0])).count() < own;
                let base = if members[0].name.eq_ignore_ascii_case("svchost.exe") { service_host().to_string() } else { friendly(d, members[0]) };
                let name = if multi { format!("{base} ({})", members.len()) } else if members[0].name.eq_ignore_ascii_case("svchost.exe") { child_name(d, members[0]) } else { members[0].title.clone().filter(|_| false).unwrap_or(base) };
                let open = c.expanded.contains(&key);
                let expanded = multi && (open || part);
                let head = proc_row(d, key.clone(), 0, name, &members, multi, expanded);
                let kids: Vec<Row> = if expanded {
                    (if open { &members } else { &found }).iter().map(|p| proc_row(d, format!("{key}#{}", p.pid), 1, child_name(d, p), &[p], false, false)).collect()
                } else {
                    vec![]
                };
                out.push((head, kids));
            }
            // processes with a visible top-level window (what the search already reads the title of) go first, like Apps in Windows 11
            let titled: HashSet<u32> = d.procs.iter().filter(|p| p.title.is_some()).map(|p| p.pid).collect();
            let (mut windows, mut background): (Vec<_>, Vec<_>) = out.into_iter().partition(|(h, _)| h.pids.iter().any(|pid| titled.contains(pid)));
            sort_pairs(&mut windows, c.sort);
            sort_pairs(&mut background, c.sort);
            let flat = |v: Vec<(Row, Vec<Row>)>| -> Vec<Row> { v.into_iter().flat_map(|(h, k)| std::iter::once(h).chain(k)).collect() };
            let (windows, background) = (section(tr!("rtaskmgr.current_windows"), "section:windows", windows.len(), flat(windows)), section(tr!("rtaskmgr.background_processes"), "section:background", background.len(), flat(background)));
            windows.into_iter().chain(background).collect()
        }
        Page::Users => {
            let mut groups: BTreeMap<String, Vec<&Proc>> = BTreeMap::new();
            for p in &d.procs {
                groups.entry(p.user.clone()).or_default().push(p);
            }
            let mut out: Vec<(Row, Vec<Row>)> = vec![];
            for (user, mut members) in groups {
                members.sort_by_key(|p| p.pid);
                let named = user.to_lowercase().contains(&q);
                let found: Vec<&Proc> = members.iter().copied().filter(|p| named || query.finds(p)).collect();
                if found.is_empty() {
                    continue;
                }
                let key = format!("user:{user}");
                let open = c.expanded.contains(&key);
                let expanded = open || found.len() < members.len();
                let mut head = proc_row(d, key.clone(), 0, user.clone(), &members, true, expanded);
                head.cells[1] = members.len().to_string();
                head.sortv[1] = members.len() as f64;
                head.icon_path = None;
                head.tip = String::new();
                let kids: Vec<Row> = if expanded { (if open { &members } else { &found }).iter().map(|p| proc_row(d, format!("{key}#{}", p.pid), 1, child_name(d, p), &[p], false, false)).collect() } else { vec![] };
                out.push((head, kids));
            }
            sort_pairs(&mut out, c.sort);
            out.into_iter().flat_map(|(h, k)| std::iter::once(h).chain(k)).collect()
        }
        Page::Details => d
            .procs
            .iter()
            .filter(|p| query.finds(p) || query.finds_args(&p.cmd))
            .map(|p| Row {
                key: p.pid.to_string(),
                icon_path: p.exe.clone(),
                cells: vec![p.name.clone(), p.pid.to_string(), (if d.suspended.contains(&p.pid) { tr!("rtaskmgr.suspended") } else { tr!("rtaskmgr.running_2") }).into(), fmt_cpu(p.cpu), fmt_mem_ru(p.mem), fmt_mem_ru(p.commit), fmt_disk_ru(p.disk), p.cmd.clone()],
                sortv: vec![f64::NAN, p.pid as f64, f64::NAN, tenths(p.cpu as f64), shown_mem(p.mem), shown_mem(p.commit), tenths(p.disk / 1_048_576.0), f64::NAN],
                pids: vec![p.pid],
                heat: vec![None; 8],
                ..Default::default()
            })
            .collect(),
        Page::Services => d
            .svcs
            .iter()
            .filter(|s| q.is_empty() || s.name.to_lowercase().contains(&q) || s.display.to_lowercase().contains(&q) || s.pid != 0 && s.pid.to_string() == q)
            .map(|s| Row {
                key: s.name.clone(),
                cells: vec![s.name.clone(), if s.pid != 0 { s.pid.to_string() } else { String::new() }, s.display.clone(), (if s.running { tr!("rtaskmgr.running_2") } else { tr!("rtaskmgr.stopped") }).into()],
                sortv: vec![f64::NAN, if s.pid != 0 { s.pid as f64 } else { f64::NAN }, f64::NAN, f64::NAN],
                pids: vec![s.pid],
                heat: vec![None; 4],
                aux: s.name.clone(),
                ..Default::default()
            })
            .collect(),
        Page::Startup => d
            .startup
            .iter()
            .flatten()
            .map(|s| {
                let exe = exe_from_command(&s.command);
                let company = exe.as_deref().and_then(|e| d.res.company(e)).unwrap_or_default();
                // без администратора журнал загрузки не читается: «нет данных», а не «не замедляет»
                let impact = if d.is_admin { crate::startup::boot_impact(s, crate::startup::boot_log()) } else { None };
                let impact_txt = match impact {
                    Some(ms) => trf!("rtaskmgr.s_3", dec(ms as f64 / 1000.0, 1)),
                    None if d.is_admin => "—".into(),
                    None => tr!("rtaskmgr.administrator_needed").into(),
                };
                Row {
                    key: s.key(),
                    icon_path: exe,
                    cells: vec![s.name.clone(), company, (if s.enabled { tr!("rtaskmgr.enabled_4") } else { tr!("rtaskmgr.disabled_2") }).into(), impact_txt, s.command.clone()],
                    sortv: vec![f64::NAN, f64::NAN, f64::NAN, impact.map_or(f64::NAN, |ms| ms as f64), f64::NAN],
                    heat: vec![None; 5],
                    tip: trf!("rtaskmgr.source", s.source_label(), if s.needs_admin() && !d.is_admin { t!(" Для изменения нужны права администратора.", " Administrator rights are needed to change it.", lo: " ຕ້ອງການສິດຜູ້ດູແລລະບົບເພື່ອປ່ຽນແປງ.", ar: " يلزم حقوق المسؤول لتغييره.", ja: " 変更するには管理者権限が必要です。", pt: " São necessários direitos de administrador para alterar isso.", zh: " 更改此项需要管理员权限。", es: " Se necesitan permisos de administrador para cambiarlo.", de: " Zum Ändern sind Administratorrechte erforderlich.", fr: " Les droits d’administrateur sont requis pour le modifier.", tr: " Değiştirmek için yönetici izni gerekiyor.", tw: " 變更此項目需要系統管理員權限。", uk: " Для зміни потрібні права адміністратора.", pl: " Do zmiany potrzebne są uprawnienia administratora.") } else { "" }),
                    ..Default::default()
                }
            })
            .filter(|r| q.is_empty() || [0, 1, 4].iter().any(|&i| r.cells[i].to_lowercase().contains(&q))) // name, publisher, command
            .collect(),
        Page::Boost => crate::boost::ALL
            .iter()
            .map(|&id| {
                use crate::boost::State;
                let st = crate::boost::state(id, d.is_admin);
                let text = match &st {
                    State::On => tr!("rtaskmgr.on_2").to_string(),
                    State::AlreadySet => tr!("rtaskmgr.on_already_set").to_string(),
                    State::Off => tr!("rtaskmgr.off_2").to_string(),
                    State::Busy => tr!("rtaskmgr.running_3").to_string(),
                    State::Info(s) => s.clone(),
                    State::Unavailable(s) => trf!("rtaskmgr.unavailable", s = s),
                };
                Row {
                    key: id.key().into(),
                    boost_state: Some(st),
                    cells: vec![id.title().into(), text, id.desc().into()],
                    sortv: vec![f64::NAN; 3],
                    heat: vec![None; 3],
                    tip: id.desc().into(),
                    ..Default::default()
                }
            })
            .collect(),
        Page::History => d
            .hist
            .iter()
            .filter(|h| q.is_empty() || h.iter().any(|c| c.to_lowercase().contains(&q)))
            .map(|h| Row {
                key: h[0].clone(),
                cells: h.clone(),
                sortv: vec![f64::NAN, h[1].parse().unwrap_or(0.0), h[2].parse().unwrap_or(0.0), h[3].parse().unwrap_or(0.0), h[4].parse().unwrap_or(0.0), f64::NAN],
                heat: vec![None; 6],
                ..Default::default()
            })
            .collect(),
        Page::Rules => d
            .rules
            .iter()
            .enumerate()
            .map(|(i, r)| Row {
                key: i.to_string(),
                cells: vec![
                    if r.proc == "*" { tr!("rtaskmgr.any").into() } else { r.proc.clone() },
                    if !r.enabled { tr!("rtaskmgr.disabled_3").into() } else if matches!(r.act, crate::store::RuleAct::Priority(_)) { tr!("rtaskmgr.while_the_process_is_running").into() } else { tf!("ЦП > {:.0}% дольше {} с", "CPU > {:.0}% for over {} s", lo: "CPU > {:.0}% ເກີນ {} ວິນາທີ", ar: "CPU > {:.0}% لأكثر من {} ث", ja: "CPU {:.0}% 超が {} 秒を超えて継続", pt: "CPU > {:.0}% por mais de {} s", zh: "CPU 超过 {:.0}% 持续 {} 秒以上", es: "CPU > {:.0}% durante más de {} s", de: "CPU > {:.0} % länger als {} s", fr: "Processeur > { :.0} % pendant plus de {} s", tr: "CPU %{:.0} düzeyini {} sn boyunca aştı", tw: "CPU 超過 {:.0}% 持續 {} 秒以上", uk: "ЦП > {:.0}% довше {} с", pl: "CPU > {:.0}% przez ponad {} s", r.cpu, r.secs) },
                    if let crate::store::RuleAct::Priority(class) = r.act { crate::sys::PRIORITIES.iter().find(|p| p.1 == class).map_or("—", |p| p.0).into() } else { (if r.act == crate::store::RuleAct::Lower { tr!("rtaskmgr.lower_priority") } else { tr!("rtaskmgr.notify") }).into() },
                    r.hits.to_string(),
                ],
                sortv: vec![f64::NAN, f64::NAN, f64::NAN, r.hits as f64],
                heat: vec![None; 4],
                ..Default::default()
            })
            .filter(|r| q.is_empty() || r.cells.iter().any(|c| c.to_lowercase().contains(&q)))
            .collect(),
        _ => vec![],
    };
    if !matches!(c.page, Page::Processes | Page::Users | Page::Boost) {
        sort_rows(&mut rows, c.sort, |r| r);
    }
    rows
}

