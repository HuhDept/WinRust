//! Модель интерфейса: страницы, колонки, строки таблиц и их построение из данных.
use crate::ui::*;

mod build;
pub mod order;
mod rows;
mod search;

pub use build::{BuildCtx, build_rows};
pub use rows::{keep_order, skip_header};

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub enum Page {
    Processes,
    Performance,
    History,
    Startup,
    Users,
    Details,
    Services,
    Insights,
    Rules,
    Settings,
    Boost,
}

/// Пункты боковой панели: страница, символ значка, подпись.
pub static NAV: std::sync::LazyLock<[(Page, char, &'static str); 11]> = std::sync::LazyLock::new(|| [
    (Page::Processes, '\u{E9D9}', tr!("rtaskmgr.processes_2")),
    (Page::Performance, '\u{E9D2}', tr!("rtaskmgr.performance")),
    (Page::History, '\u{E81C}', tr!("rtaskmgr.app_history")),
    (Page::Startup, '\u{EC4A}', tr!("rtaskmgr.startup")),
    (Page::Users, '\u{E77B}', tr!("rtaskmgr.users")),
    (Page::Details, '\u{EA37}', tr!("rtaskmgr.details")),
    (Page::Services, '\u{E9F5}', tr!("rtaskmgr.services")),
    (Page::Insights, '\u{E946}', tr!("rtaskmgr.what_s_slow")),
    (Page::Rules, '\u{E7BA}', tr!("rtaskmgr.rules")),
    (Page::Settings, '\u{E713}', tr!("rtaskmgr.settings")),
    // последней: настройки хранят номер открытой страницы, вставка в середину сдвинула бы его
    (Page::Boost, '\u{E945}', tr!("rtaskmgr.speed_3")),
]);

pub fn page_title(p: Page) -> &'static str {
    NAV.iter().find(|n| n.0 == p).map_or("", |n| n.2)
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Align {
    Left,
    Right,
}

#[derive(Clone, Copy)]
pub struct Col {
    pub title: &'static str,
    pub w: f64, // логические px; 0 — всё оставшееся место
    pub align: Align,
    pub metric: Option<Metric>, // колонка с агрегатом в шапке и тепловой подсветкой
}

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Metric {
    Cpu,
    Mem,
    Disk,
    Net,
    Gpu,
    GpuMem,
}

const fn col(title: &'static str, w: f64, align: Align) -> Col {
    Col { title, w, align, metric: None }
}
const fn mcol(title: &'static str, m: Metric) -> Col {
    Col { title, w: 84.0, align: Align::Right, metric: Some(m) }
}

/// Columns of the Processes page.
pub const GPU_COL: usize = 6;
pub const SUSPICIOUS_COL: usize = 7;
pub const GPU_MEM_COL: usize = 8;

pub fn columns(p: Page) -> Vec<Col> {
    use Align::*;
    use Metric::*;
    match p {
        Page::Processes => vec![
            col(tr!("rtaskmgr.name"), 270.0, Left),
            col(tr!("rtaskmgr.status_2"), 112.0, Left),
            mcol(tr!("rtaskmgr.cpu_2"), Cpu),
            mcol(tr!("rtaskmgr.memory"), Mem),
            mcol(tr!("rtaskmgr.disk_2"), Disk),
            Col { w: 120.0, ..mcol(tr!("rtaskmgr.network"), Net) }, // the header holds a speed, not a percent
            mcol("GPU", Gpu),
            col(tr!("rtaskmgr.suspicious"), 140.0, Left),
            Col { w: 120.0, ..mcol(tr!("rtaskmgr.gpu_memory"), GpuMem) }, // last: the saved settings hold the numbers of the columns
        ],
        Page::Users => vec![
            col(tr!("rtaskmgr.user"), 270.0, Left),
            col(tr!("rtaskmgr.processes_3"), 112.0, Right),
            mcol(tr!("rtaskmgr.cpu_2"), Cpu),
            mcol(tr!("rtaskmgr.memory"), Mem),
            mcol(tr!("rtaskmgr.disk_2"), Disk),
            Col { w: 120.0, ..mcol(tr!("rtaskmgr.network"), Net) }, // the header holds a speed, not a percent
            mcol("GPU", Gpu),
        ],
        Page::Details => vec![col(tr!("rtaskmgr.name"), 220.0, Left), col("PID", 70.0, Right), col(tr!("rtaskmgr.status_2"), 100.0, Left), col(tr!("rtaskmgr.cpu_2"), 70.0, Right), col(tr!("rtaskmgr.memory"), 110.0, Right), col(tr!("rtaskmgr.commit_size"), 110.0, Right), col(tr!("rtaskmgr.disk_2"), 100.0, Right), col(tr!("rtaskmgr.command_line"), 0.0, Left)],
        Page::Services => vec![col(tr!("rtaskmgr.name"), 200.0, Left), col("PID", 70.0, Right), col(tr!("rtaskmgr.description"), 360.0, Left), col(tr!("rtaskmgr.status_2"), 110.0, Left)],
        Page::Startup => vec![col(tr!("rtaskmgr.name"), 240.0, Left), col(tr!("rtaskmgr.publisher"), 180.0, Left), col(tr!("rtaskmgr.status_2"), 100.0, Left), col(tr!("rtaskmgr.slows_boot_by"), 150.0, Right), col(tr!("rtaskmgr.command"), 0.0, Left)],
        Page::History => vec![col(tr!("rtaskmgr.time"), 150.0, Left), col(tr!("rtaskmgr.cpu_3"), 80.0, Right), col(tr!("rtaskmgr.memory_2"), 116.0, Right), col(tr!("rtaskmgr.i_o_kb_s"), 130.0, Right), col(tr!("rtaskmgr.network_kb_s"), 134.0, Right), col(tr!("rtaskmgr.top_consumer"), 0.0, Left)],
        Page::Boost => vec![col(tr!("rtaskmgr.what"), 320.0, Left), col(tr!("rtaskmgr.status_2"), 220.0, Left), col(tr!("rtaskmgr.what_it_does"), 0.0, Left)],
        Page::Rules => vec![col(tr!("rtaskmgr.process"), 220.0, Left), col(tr!("rtaskmgr.condition"), 280.0, Left), col(tr!("rtaskmgr.action"), 200.0, Left), col(tr!("rtaskmgr.times_triggered"), 130.0, Right)],
        _ => vec![],
    }
}

/// Сортировка по умолчанию: (индекс колонки, по убыванию).
pub fn default_sort(p: Page) -> (usize, bool) {
    match p {
        Page::Processes | Page::Users => (2, true), // ЦП
        Page::Details => (3, true),
        Page::History => (0, true),
        _ => (0, false),
    }
}

#[derive(Clone, Default)]
pub struct Row {
    pub boost_state: Option<crate::boost::State>,
    pub key: String,
    pub depth: u8,
    pub expandable: bool,
    pub expanded: bool,
    pub icon_path: Option<String>,
    pub cells: Vec<String>,
    pub heat: Vec<Option<(f64, f64)>>, // (значение, шкала) для колонок-метрик
    pub sortv: Vec<f64>,               // числовые ключи сортировки; NaN — сортировать как текст
    pub sev: u8,
    pub tip: String,
    pub pids: Vec<u32>,
    pub header: bool, // a heading of a section ("Current windows" / "Background processes", #680): not selectable, only cells[0] is shown
    pub aux: String, // служебное: имя службы, ключ автозагрузки и т.п.
}

pub fn dec(v: f64, digits: usize) -> String {
    let s = format!("{:.*}", digits, v);
    if dot!() { s } else { s.replace('.', ",") }
}

pub fn fmt_cpu(v: f32) -> String {
    if v < 0.05 { "0%".into() } else { format!("{}%", dec(v as f64, 1)) }
}

pub fn fmt_mem_ru(b: u64) -> String {
    let mb = b as f64 / 1_048_576.0;
    if mb >= 1000.0 { trf!("rtaskmgr.mb_2", { let g = group_thousands(mb as u64); if dot!() { g } else { g.replace(',', " ") } }) } else if mb >= 100.0 { trf!("rtaskmgr.mb_2", dec(mb, 0)) } else { trf!("rtaskmgr.mb_2", dec(mb, 1)) }
}

/// Unknown until the first reading, and where Windows does not count it.
pub fn fmt_gpu_mem(b: Option<u64>) -> String {
    match b {
        None => "—".into(),
        Some(0) => trf!("rtaskmgr.mb_2", 0),
        Some(b) => fmt_mem_ru(b),
    }
}

pub fn fmt_disk_ru(bps: f64) -> String {
    let mb = bps / 1_048_576.0;
    if mb < 0.05 { tr!("rtaskmgr.k_0_mb_s").into() } else { trf!("rtaskmgr.mb_s_2", dec(mb, 1)) }
}

pub fn fmt_net_ru(bps: f64, known: bool) -> String {
    if !known {
        return "—".into();
    }
    let mbit = bps * 8.0 / 1e6;
    if mbit < 0.05 { tr!("rtaskmgr.k_0_mbps").into() } else { trf!("rtaskmgr.mbps", dec(mbit, 1)) }
}


/// Путь к исполняемому файлу из команды автозагрузки (в кавычках или до первого пробела после «.exe»).
pub fn exe_from_command(cmd: &str) -> Option<String> {
    // Run values (REG_EXPAND_SZ) and task commands arrive with their %VARIABLES% unexpanded
    let c = expand_vars(cmd);
    let c = c.trim();
    let path = if let Some(rest) = c.strip_prefix('"') {
        rest.split('"').next()?.to_string()
    } else {
        let l = c.to_ascii_lowercase();
        let ends = || l.match_indices(".exe").map(|(i, _)| i + 4);
        // the .exe that ends a word: a folder can be called "my.exe.d"
        let end = ends().find(|&e| l[e..].chars().next().is_none_or(char::is_whitespace)).or_else(|| ends().next()).unwrap_or(c.len());
        c[..end].to_string()
    };
    (!path.is_empty() && path.contains('\\')).then_some(path)
}

/// `%NAME%` replaced by the environment variable; an unknown one is left as it is.
fn expand_vars(s: &str) -> String {
    let (mut out, mut rest) = (String::new(), s);
    while let Some((before, after)) = rest.split_once('%') {
        out.push_str(before);
        match after.split_once('%').and_then(|(name, tail)| Some((std::env::var(name).ok()?, tail))) {
            Some((value, tail)) => {
                out.push_str(&value);
                rest = tail;
            }
            None => {
                out.push('%');
                rest = after; // the next % may open a name of its own
            }
        }
    }
    out + rest
}

#[cfg(test)]
mod tests {
    #[test]
    fn webview_processes_belong_to_their_app() {
        let proc = |pid, ppid, name: &str| Proc {
            pid, ppid, name: name.into(), exe: None, cmd: String::new(), start_time: 0, cpu: 0.0, avg: 0.0,
            mem: 0, commit: 0, disk: 0.0, net: 0.0, gpu: 0.0,
            reasons: vec![], title: None, user: String::new(),
        };
        let wv = "msedgewebview2.exe";
        let procs = [proc(1, 0, "app.exe"), proc(2, 1, wv), proc(3, 2, wv), proc(4, 99, wv), proc(5, 1, "child.exe")];
        let by_pid = procs.iter().map(|p| (p.pid, p)).collect();
        let host = |i: usize| host_of(&by_pid, &procs[i]).pid;
        assert_eq!((host(2), host(3), host(4)), (1, 4, 5));
    }

    #[test]
    fn exe_from_command_handles_non_ascii_paths_without_panic() {
        assert_eq!(super::exe_from_command("C:\\Users\\\u{0130}lker\\app.exe --flag").as_deref(), Some("C:\\Users\\\u{0130}lker\\app.exe"));
        assert_eq!(super::exe_from_command("C:\\Users\\\u{212A}elvin\\tool.EXE /q").as_deref(), Some("C:\\Users\\\u{212A}elvin\\tool.EXE"));
    }

    use super::*;
    use crate::data::*;
    use std::collections::HashSet;
    use super::rows::{host_of, section};

    #[test]
    fn priority_rules_show_the_action_and_disabled_state() {
        let mut d = Data::new(crate::store::Settings::default());
        crate::store::set_priority_rule(&mut d.rules, "app.exe", crate::sys::PRIORITIES[1].1);
        let expanded = HashSet::new();
        let ctx = BuildCtx { page: Page::Rules, search: "", expanded: &expanded, sort: default_sort(Page::Rules) };
        let enabled = build_rows(&d, &ctx);
        assert_eq!(enabled[0].cells[0], "app.exe");
        assert_eq!(enabled[0].cells[2], crate::sys::PRIORITIES[1].0);
        assert!(!enabled[0].cells[1].contains("CPU"));
        d.rules[0].enabled = false;
        let disabled = build_rows(&d, &ctx);
        assert_ne!(enabled[0].cells[1], disabled[0].cells[1]);
        assert_eq!(enabled[0].cells[2], disabled[0].cells[2]);
    }

    fn plain(key: &str) -> Row {
        Row { key: key.into(), ..Default::default() }
    }

    #[test]
    fn sections_have_a_heading_only_when_they_have_rows() {
        assert!(section("S", "s", 0, vec![]).is_empty());
        let rows = section("Current windows", "section:windows", 2, vec![plain("a"), plain("b")]);
        assert_eq!(rows.len(), 3);
        assert!(rows[0].header && !rows[1].header && !rows[2].header);
        assert_eq!(rows[0].cells[0], "Current windows (2)");
    }

    #[test]
    fn keys_skip_the_section_headings() {
        let head = |k: &str| Row { key: k.into(), header: true, ..Default::default() };
        // 0 heading, 1 a, 2 b, 3 heading, 4 c
        let rows = vec![head("h1"), plain("a"), plain("b"), head("h2"), plain("c")];
        assert_eq!(skip_header(&rows, 0, true), 1, "Home lands on the first process");
        assert_eq!(skip_header(&rows, 0, false), 1, "Up from the first process stays on it");
        assert_eq!(skip_header(&rows, 3, true), 4, "Down over the second heading");
        assert_eq!(skip_header(&rows, 3, false), 2, "Up over the second heading");
        assert_eq!(skip_header(&rows, 2, true), 2);
        assert_eq!(skip_header(&rows, 4, true), 4);
        assert_eq!(skip_header(&[head("h")], 0, true), 0);
    }

    #[test]
    fn processes_page_puts_windows_first_and_sorts_each_section() {
        let mut d = Data::new(crate::store::Settings::default());
        d.refresh();
        // a fake window on the first two processes, so both sections exist whatever the machine runs
        for p in d.procs.iter_mut().take(2) {
            p.title = Some("w".into());
        }
        let exp = HashSet::new();
        let rows = build_rows(&d, &BuildCtx { page: Page::Processes, search: "", expanded: &exp, sort: default_sort(Page::Processes) });
        let heads: Vec<usize> = rows.iter().enumerate().filter(|(_, r)| r.header).map(|(i, _)| i).collect();
        assert_eq!(heads.len(), 2);
        assert_eq!(rows[heads[0]].key, "section:windows");
        assert_eq!(rows[heads[1]].key, "section:background");
        for sec in [&rows[heads[0] + 1..heads[1]], &rows[heads[1] + 1..]] {
            assert!(sec.iter().all(|r| !r.header));
            let cpu: Vec<f64> = sec.iter().filter(|r| r.depth == 0).map(|r| r.sortv[2]).collect();
            assert!(cpu.windows(2).all(|w| w[0] >= w[1]), "each section is sorted by CPU");
        }
        // the processes with a window are in the first section
        let first: HashSet<u32> = rows[heads[0] + 1..heads[1]].iter().flat_map(|r| r.pids.iter().copied()).collect();
        assert!(d.procs.iter().take(2).all(|p| first.contains(&p.pid)));
        // a search that only matches a background process leaves just that section
        let pid = d.procs.iter().find(|p| !first.contains(&p.pid)).map(|p| p.pid.to_string()).expect("a process without a window");
        let found = build_rows(&d, &BuildCtx { page: Page::Processes, search: &pid, expanded: &exp, sort: default_sort(Page::Processes) });
        let at = found.iter().position(|r| !r.header && r.pids.iter().any(|p| p.to_string() == pid)).expect("the searched process is listed");
        assert_eq!(found[..at].iter().rev().find(|r| r.header).map(|r| r.key.as_str()), Some("section:background"));
    }

    #[test]
    fn processes_search_finds_the_suspicion_label() {
        let mut d = Data::new(crate::store::Settings::default());
        d.refresh();
        let me = std::process::id();
        for p in d.procs.iter_mut() {
            p.reasons = if p.pid == me { vec![crate::suspect::Reason { sev: 3, text: "x".into() }] } else { vec![] };
        }
        let exp = HashSet::new();
        let q = crate::suspect::label(3).to_uppercase();
        let rows = build_rows(&d, &BuildCtx { page: Page::Processes, search: &q, expanded: &exp, sort: default_sort(Page::Processes) });
        assert!(rows.iter().any(|r| !r.header && r.pids.contains(&me)), "the flagged process is found by its label");
        let low = build_rows(&d, &BuildCtx { page: Page::Processes, search: crate::suspect::label(1), expanded: &exp, sort: default_sort(Page::Processes) });
        assert!(low.iter().all(|r| !r.pids.contains(&me)), "another severity's label does not match it");
    }

    #[test]
    fn exe_extraction() {
        assert_eq!(exe_from_command(r#""C:\Program Files\X\x.exe" --silent"#).as_deref(), Some(r"C:\Program Files\X\x.exe"));
        assert_eq!(exe_from_command(r"C:\Tools\a.exe -k b").as_deref(), Some(r"C:\Tools\a.exe"));
        assert_eq!(exe_from_command(r"C:\Tools\my.exe.d\run.exe /x").as_deref(), Some(r"C:\Tools\my.exe.d\run.exe"));
        assert_eq!(exe_from_command(r"C:\Apps\foo.executor\bar.exe").as_deref(), Some(r"C:\Apps\foo.executor\bar.exe"));
        assert_eq!(exe_from_command(r"C:\a.exe /run C:\b.exe").as_deref(), Some(r"C:\a.exe"));
        assert_eq!(exe_from_command(r"C:\a.exe/s").as_deref(), Some(r"C:\a.exe"));
        assert_eq!(exe_from_command("cmd /c foo"), None);
    }

    #[test]
    fn exe_from_command_expands_environment_variables() {
        let var = |n: &str| std::env::var(n).unwrap();
        for (cmd, path) in [
            (r#""%ProgramFiles%\X\x.exe" /s"#, format!("{}\\X\\x.exe", var("ProgramFiles"))),
            (r"%SystemRoot%\a.exe -k", format!("{}\\a.exe", var("SystemRoot"))),
            (r"%WINDIR%\a.exe", format!("{}\\a.exe", var("WINDIR"))),
            ("%ComSpec% /c start", var("ComSpec")),
            (r"C:\100%\%windir%\a.exe", format!("C:\\100%\\{}\\a.exe", var("windir"))),
            (r"%NO_SUCH_VAR_123%\a.exe", r"%NO_SUCH_VAR_123%\a.exe".to_string()),
        ] {
            assert_eq!(exe_from_command(cmd), Some(path), "{cmd}");
        }
    }

    #[test]
    fn number_formats_use_comma() {
        assert_eq!(fmt_cpu(2.04), "2,0%");
        assert_eq!(fmt_cpu(0.01), "0%");
        assert_eq!(fmt_mem_ru(3_746_000_000), "3 572 МБ");
        assert_eq!(fmt_mem_ru(73 * 1_048_576 + 100_000), "73,1 МБ");
        assert_eq!(fmt_disk_ru(0.0), "0 МБ/с");
        assert_eq!(fmt_net_ru(1.0, false), "—");
    }

    #[test]
    fn every_page_with_table_has_valid_default_sort() {
        for p in [Page::Processes, Page::Users, Page::Details, Page::Services, Page::Startup, Page::History, Page::Rules] {
            assert!(default_sort(p).0 < columns(p).len(), "{p:?}");
        }
    }

    #[test]
    fn gpu_memory_is_added_up_for_a_program_and_unknown_until_it_is_read() {
        let mut d = idle(3, 2, false); // 4 and 12 are one program, 8 is another
        assert_eq!([GPU_COL, SUSPICIOUS_COL, GPU_MEM_COL].map(|c| columns(Page::Processes)[c].title), ["GPU", "Подозрительное", "Память GPU"]);
        let cells = |d: &Data| {
            let rows = build_rows(d, &BuildCtx { page: Page::Processes, search: "", expanded: &HashSet::new(), sort: (GPU_MEM_COL, true) });
            rows.into_iter().filter(|r| !r.header).map(|r| (r.pids, r.cells[GPU_MEM_COL].clone())).collect::<Vec<_>>()
        };
        assert!(cells(&d).iter().all(|c| c.1 == "—"));
        d.sample.gpu_mem_by_pid = Some([(4, 300 << 20), (12, 200 << 20)].into());
        assert_eq!(cells(&d), [(vec![4, 12], "500 МБ".to_string()), (vec![8], "0 МБ".to_string())]);
    }

    #[test]
    fn details_show_the_commit_size() {
        let mut d = Data::new(crate::store::Settings::default());
        d.refresh();
        let me = d.procs.iter().find(|p| p.pid == std::process::id()).expect("свой процесс");
        assert!(me.commit > 0, "a running process holds some commit charge");
        let cols = columns(Page::Details);
        let at = cols.iter().position(|c| c.title == "Выделено").expect("the Commit size column");
        let rows = build_rows(&d, &BuildCtx { page: Page::Details, search: "", expanded: &HashSet::new(), sort: default_sort(Page::Details) });
        assert!(rows.iter().all(|r| r.cells.len() == cols.len() && r.sortv.len() == cols.len() && r.heat.len() == cols.len()));
        let row = rows.iter().find(|r| r.pids == [std::process::id()]).expect("своя строка");
        assert_eq!(row.cells[at], fmt_mem_ru(me.commit));
    }

    #[test]
    fn users_page_groups_processes_by_account() {
        let mut d = Data::new(crate::store::Settings::default());
        d.refresh();
        let me = d.procs.iter().find(|p| p.pid == std::process::id()).expect("свой процесс").user.clone();
        assert!(!me.is_empty() && me != "СИСТЕМА", "свой токен должен читаться: {me}");
        let mut exp = HashSet::new();
        let rows = build_rows(&d, &BuildCtx { page: Page::Users, search: "", expanded: &exp, sort: default_sort(Page::Users) });
        assert!(rows.iter().all(|r| r.depth == 0 && r.expandable));
        let mine = rows.iter().find(|r| r.cells[0] == me).expect("строка текущего пользователя");
        assert!(mine.pids.contains(&std::process::id()));
        exp.insert(mine.key.clone());
        let rows2 = build_rows(&d, &BuildCtx { page: Page::Users, search: "", expanded: &exp, sort: default_sort(Page::Users) });
        assert!(rows2.iter().filter(|r| r.depth == 1).count() == mine.pids.len());
    }

    /// `n` idle processes of `kinds` programs, listed in another order when `turned`: what two polls of a quiet system give.
    fn idle(n: u32, kinds: u32, turned: bool) -> Data {
        let mut d = Data::new(crate::store::Settings::default());
        d.procs = (1..=n).map(|i| Proc {
            pid: i * 4, ppid: 0, name: format!("app{:02}.exe", i % kinds), exe: Some(format!(r"C:\no\such\folder\app{:02}.exe", i % kinds)), cmd: String::new(), start_time: 0, cpu: 0.0, avg: 0.0,
            mem: 50 << 20, commit: 0, disk: 0.0, net: 0.0, gpu: 0.0, reasons: vec![], title: None, user: "u".into(),
        }).collect();
        if turned {
            d.procs.reverse();
        }
        d
    }

    #[test]
    fn equal_rows_keep_their_places_from_tick_to_tick() {
        let (one, two) = (idle(120, 40, false), idle(120, 40, true));
        for page in [Page::Processes, Page::Users, Page::Details] {
            let exp = HashSet::from(["app07.exe".to_string(), "user:u".to_string()]);
            let keys = |d: &Data| build_rows(d, &BuildCtx { page, search: "", expanded: &exp, sort: default_sort(page) }).into_iter().map(|r| r.key).collect::<Vec<_>>();
            assert_eq!(keys(&one), keys(&two), "{page:?}");
        }
    }

    fn r(key: &str, depth: u8) -> Row {
        Row { key: key.into(), depth, ..Default::default() }
    }

    #[test]
    fn keep_order_stabilises_rows_while_the_list_refreshes() {
        let old: Vec<String> = ["b", "a", "c"].iter().map(|s| s.to_string()).collect();
        let rows = vec![r("a", 0), r("c", 0), r("b", 0)];
        let keys = |v: Vec<Row>| v.into_iter().map(|r| r.key).collect::<Vec<_>>();
        assert_eq!(keys(keep_order(rows, &old)), ["b", "a", "c"]);
        // an expanded group inserts its new child right under the head, not at the bottom
        let old: Vec<String> = ["b", "a", "c"].iter().map(|s| s.to_string()).collect();
        let rows = vec![r("a", 0), r("a#2", 1), r("c", 0), r("b", 0), r("new", 0), r("new2", 0)];
        assert_eq!(keys(keep_order(rows, &old)), ["b", "a", "a#2", "c", "new", "new2"]);
    }

    #[test]
    fn processes_rows_group_and_expand() {
        let mut d = Data::new(crate::store::Settings::default());
        d.refresh();
        let exp: HashSet<String> = HashSet::new();
        let ctx = BuildCtx { page: Page::Processes, search: "", expanded: &exp, sort: default_sort(Page::Processes) };
        let rows = build_rows(&d, &ctx);
        assert!(!rows.is_empty() && rows.iter().all(|r| r.depth == 0));
        let multi = rows.iter().find(|r| r.expandable).expect("есть группа из нескольких процессов");
        let mut exp2 = HashSet::new();
        exp2.insert(multi.key.clone());
        let ctx2 = BuildCtx { page: Page::Processes, search: "", expanded: &exp2, sort: default_sort(Page::Processes) };
        let rows2 = build_rows(&d, &ctx2);
        assert!(rows2.len() > rows.len());
        assert!(rows2.iter().any(|r| r.depth == 1));
        // поиск по PID находит нужную группу
        let pid = std::process::id().to_string();
        let ctx3 = BuildCtx { page: Page::Processes, search: &pid, expanded: &exp, sort: default_sort(Page::Processes) };
        assert!(build_rows(&d, &ctx3).iter().any(|r| r.pids.contains(&std::process::id())));
    }

    #[test]
    fn details_and_process_cmd_do_not_lock_sources() {
        let mut d = Data::new(crate::store::Settings::default());
        d.refresh();
        let src = d.sources();
        let (locked_tx, locked_rx) = std::sync::mpsc::channel();
        let (release_tx, release_rx) = std::sync::mpsc::channel();
        let holder = std::thread::spawn(move || {
            let _guard = src.lock().unwrap();
            locked_tx.send(()).unwrap();
            let _ = release_rx.recv();
        });
        struct Release(Option<std::sync::mpsc::Sender<()>>, Option<std::thread::JoinHandle<()>>);
        impl Drop for Release {
            fn drop(&mut self) {
                drop(self.0.take());
                if let Some(h) = self.1.take() {
                    let _ = h.join();
                }
            }
        }
        locked_rx.recv().unwrap();
        let _rel = Release(Some(release_tx), Some(holder));

        let me = std::process::id();
        let expanded = HashSet::new();
        let ctx = BuildCtx { page: Page::Details, search: "", expanded: &expanded, sort: default_sort(Page::Details) };
        let rows = build_rows(&d, &ctx);
        let row = rows.iter().find(|r| r.pids == [me]).expect("current process row");
        assert!(!row.cells[7].is_empty());
        assert_eq!(row.cells[7], process_cmd(&d, me));
        assert!(d.procs.iter().find(|p| p.pid == me).unwrap().start_time > 0);
        assert_eq!(process_cmd(&d, u32::MAX), "");
    }
}
