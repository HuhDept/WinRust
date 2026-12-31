//! Страница «Ускорение»: профили «Игра»/«Работа», кэш памяти, лишние процессы оболочки и группы debloat
//! (апдейтеры, исключения Defender, NTFS, блокировка рекламы в hosts, фоновая работа, VBS). Всё обратимо; долгие действия идут в фоновом потоке,
//! результат забирает такт окна (`take_done`).
use std::{
    fs,
    os::windows::process::CommandExt,
    path::PathBuf,
    process::Command,
    sync::Mutex,
};

mod profiles;
mod shell;

#[cfg(test)]
pub use profiles::parse_profile;
use profiles::{active_profile, donor_pids, profile_off, profile_on};
use shell::{shell_any_blocked, shell_blocked, shell_set};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Id {
    Game,
    Work,
    MemNow,
    MemAuto,
    Calm,
    Shell,
    Updaters,
    Defender,
    Ntfs,
    Dns,
    Background,
    Vbs,
}

pub const ALL: [Id; 12] = [Id::Game, Id::Work, Id::MemNow, Id::MemAuto, Id::Calm, Id::Shell, Id::Updaters, Id::Defender, Id::Ntfs, Id::Dns, Id::Background, Id::Vbs];

impl Id {
    pub fn key(self) -> &'static str {
        match self {
            Id::Game => "game",
            Id::Work => "work",
            Id::MemNow => "memnow",
            Id::MemAuto => "memauto",
            Id::Calm => "calm",
            Id::Shell => "shell",
            Id::Updaters => "updaters",
            Id::Defender => "defender",
            Id::Ntfs => "ntfs",
            Id::Dns => "dns",
            Id::Background => "background",
            Id::Vbs => "vbs",
        }
    }
    pub fn from_key(k: &str) -> Option<Id> {
        ALL.iter().copied().find(|i| i.key() == k)
    }
    pub fn title(self) -> &'static str {
        match self {
            Id::Game => tr!("rtaskmgr.game_profile"),
            Id::Work => tr!("rtaskmgr.work_profile"),
            Id::MemNow => tr!("rtaskmgr.clear_memory_cache_now"),
            Id::MemAuto => tr!("rtaskmgr.clear_memory_cache_when_it_runs_short"),
            Id::Calm => tr!("rtaskmgr.quiet_background_programs"),
            Id::Shell => tr!("rtaskmgr.block_unneeded_shell_processes"),
            Id::Updaters => tr!("rtaskmgr.one_updater_through_winget"),
            Id::Defender => tr!("rtaskmgr.defender_exclusions_for_builds_and_games"),
            Id::Ntfs => tr!("rtaskmgr.faster_ntfs"),
            Id::Dns => tr!("rtaskmgr.block_ads_hosts"),
            Id::Background => tr!("rtaskmgr.less_background_work"),
            Id::Vbs => tr!("rtaskmgr.turn_off_vbs_and_memory_integrity"),
        }
    }
    pub fn desc(self) -> &'static str {
        match self {
            Id::Game => tr!("rtaskmgr.stops_windows_update_bits_delivery_optim"),
            Id::Work => tr!("rtaskmgr.closes_steam_epic_battle_net_ea_ubisoft"),
            Id::MemNow => tr!("rtaskmgr.drops_the_standby_list_cached_file_data"),
            Id::MemAuto => tr!("rtaskmgr.the_topbar_checks_memory_every_10_s_and"),
            Id::Calm => tr!("rtaskmgr.programs_with_all_windows_minimized_get"),
            Id::Shell => tr!("rtaskmgr.the_windows_start_menu_widgets_and_phone"),
            Id::Updaters => tr!("rtaskmgr.disables_updater_services_and_tasks_of_a"),
            Id::Defender => tr!("rtaskmgr.defender_stops_scanning_the_caches_of_ca"),
            Id::Ntfs => tr!("rtaskmgr.ntfs_stops_writing_the_last_access_time"),
            Id::Dns => tr!("rtaskmgr.about_170_ad_and_tracker_domains_lead_no"),
            Id::Background => tr!("rtaskmgr.store_apps_stay_out_of_the_background_cl"),
            Id::Vbs => tr!("rtaskmgr.games_are_usually_5_10_faster_but_the_ke"),
        }
    }
    fn debloat_group(self) -> Option<&'static str> {
        matches!(self, Id::Updaters | Id::Defender | Id::Ntfs | Id::Dns | Id::Background | Id::Vbs).then(|| self.key())
    }
}

#[derive(Clone, PartialEq, Debug)]
pub enum State {
    On,
    AlreadySet, // всё уже так настроено, но не нами: файла отмены нет, выключать нечего
    Off,
    Busy,
    Info(String),        // разовое действие: что сейчас
    Unavailable(String), // почему нельзя
}

static BUSY: Mutex<Vec<Id>> = Mutex::new(vec![]);
static DONE: Mutex<Vec<String>> = Mutex::new(vec![]);

pub fn take_done() -> Vec<String> {
    std::mem::take(&mut *DONE.lock().unwrap())
}

fn program_files() -> PathBuf {
    PathBuf::from(std::env::var_os("ProgramFiles").unwrap_or_else(|| r"C:\Program Files".into()))
}

pub(super) fn program_data() -> PathBuf {
    PathBuf::from(std::env::var_os("ProgramData").unwrap_or_else(|| r"C:\ProgramData".into()))
}

fn topbar_installed() -> bool {
    program_files().join(r"topbar\topbar.exe").is_file()
}

/// debloat.exe: установленный плагин или копия рядом с диспетчером (её кладёт установщик).
fn debloat_exe() -> Option<PathBuf> {
    let near = std::env::current_exe().ok().and_then(|e| Some(e.parent()?.join("debloat.exe")));
    [Some(program_files().join(r"debloat\debloat.exe")), near].into_iter().flatten().find(|p| p.is_file())
}

fn debloat_applied(group: &str) -> bool {
    program_data().join("winrust-debloat").join(format!("undo-{group}.txt")).is_file()
}

fn is_profile(id: Id) -> bool {
    matches!(id, Id::Game | Id::Work)
}

/// Профили «Игра» и «Работа» делят один файл отмены и взаимно исключают друг друга.
fn is_busy_for(busy: &[Id], id: Id) -> bool {
    busy.iter().any(|&x| x == id || (is_profile(x) && is_profile(id)))
}

fn busy_err() -> String {
    tr!("rtaskmgr.already_running").into()
}

pub fn state(id: Id, is_admin: bool) -> State {
    if is_busy_for(&BUSY.lock().unwrap_or_else(|e| e.into_inner()), id) {
        return State::Busy;
    }
    if !is_admin {
        return State::Unavailable(tr!("rtaskmgr.administrator_needed").into());
    }
    let on = |b: bool| if b { State::On } else { State::Off };
    match id {
        Id::Game | Id::Work => on(active_profile() == Some(id)),
        Id::MemNow => match winrust_common::mem::lists() {
            Some(l) => State::Info(trf!("rtaskmgr.free_cache", crate::ui::fmt_mem(l.free), crate::ui::fmt_mem(l.standby))),
            None => State::Unavailable(tr!("rtaskmgr.no_seprofilesingleprocess_right").into()),
        },
        Id::MemAuto | Id::Calm if !topbar_installed() => State::Unavailable(tr!("rtaskmgr.needs_the_topbar").into()),
        Id::MemAuto => on(winrust_common::mem::auto_on()),
        Id::Calm => on(winrust_common::calm::auto_on()),
        // blocked while the bar was there: it must be possible to switch that off
        Id::Shell if !topbar_installed() && !shell_any_blocked() => State::Unavailable(tr!("rtaskmgr.needs_the_topbar_no_start_menu_without_i").into()),
        Id::Shell => on(shell_blocked() || (!topbar_installed() && shell_any_blocked())),
        // still "on" while an undo file exists, so that it can be turned off
        Id::Defender if !debloat_applied("defender") && !winrust_common::svc::exists("WinDefend") => State::Unavailable(tr!("rtaskmgr.microsoft_defender_is_not_installed").into()),
        _ => match (id.debloat_group(), debloat_exe()) {
            (Some(g), Some(_)) if !debloat_applied(g) && winrust_common::tweaks::already_set(g) => State::AlreadySet,
            (Some(g), Some(_)) => on(debloat_applied(g)),
            _ => State::Unavailable(tr!("rtaskmgr.no_debloat_exe_reinstall_the_task_manage").into()),
        },
    }
}

/// Запускает включение/выключение в фоне. Err — сразу понятно, что нельзя (текст для подсказки).
pub fn start(id: Id, on: bool, donors: Vec<u32>) -> Result<(), String> {
    match state(id, true) {
        State::Busy => return Err(busy_err()),
        State::Unavailable(why) => return Err(why),
        State::AlreadySet => return Err(tr!("rtaskmgr.already_set_but_not_from_here_nothing_to").into()),
        _ => {}
    }
    if id == Id::MemNow && !on {
        return Err(tr!("rtaskmgr.a_one_time_action_nothing_to_disable").into());
    }
    {
        let mut busy = BUSY.lock().unwrap_or_else(|e| e.into_inner());
        if is_busy_for(&busy, id) {
            return Err(busy_err());
        }
        busy.push(id);
    }
    std::thread::spawn(move || {
        let r = run(id, on, &donors);
        BUSY.lock().unwrap_or_else(|e| e.into_inner()).retain(|&x| x != id);
        let head = id.title();
        DONE.lock().unwrap_or_else(|e| e.into_inner()).push(match r {
            Ok(msg) => format!("{head}: {msg}"),
            Err(e) => trf!("rtaskmgr.error", e = e, head = head),
        });
    });
    Ok(())
}

fn run(id: Id, on: bool, donors: &[u32]) -> Result<String, String> {
    match id {
        Id::Game | Id::Work if on => profile_on(id, donors),
        Id::Game | Id::Work => profile_off(donors),
        Id::MemNow => {
            let before = winrust_common::mem::lists();
            winrust_common::mem::purge_standby().map_err(|st| tf!("NTSTATUS 0x{:08X}", "NTSTATUS 0x{:08X}", ar: "NTSTATUS 0x{:08X}", ja: "NTSTATUS 0x{:08X}", pt: "NTSTATUS 0x{:08X}", zh: "NTSTATUS 0x{:08X}", es: "NTSTATUS 0x{:08X}", fr: "NTSTATUS 0x{ :08X}", tw: "NTSTATUS 0x{:08X}", uk: "NTSTATUS 0x{:08X}", de: "NTSTATUS 0x{:08X}", pl: "NTSTATUS 0x{:08X}", ko: "NTSTATUS 0x{:08X}", st as u32))?;
            let freed = match (before, winrust_common::mem::lists()) {
                (Some(a), Some(b)) => b.free.saturating_sub(a.free),
                _ => 0,
            };
            Ok(trf!("rtaskmgr.freed", crate::ui::fmt_mem(freed)))
        }
        Id::MemAuto | Id::Calm => {
            let f = if id == Id::Calm { winrust_common::calm::auto_file() } else { winrust_common::mem::auto_file() }.ok_or("ProgramData?")?;
            if on {
                fs::create_dir_all(f.parent().unwrap()).and_then(|_| fs::write(&f, "1")).map_err(|e| e.to_string())?;
                Ok(tr!("rtaskmgr.on_works_while_the_bar_runs").into())
            } else {
                let _ = fs::remove_file(&f);
                if id == Id::Calm {
                    winrust_common::calm::wake_all(); // the bar may not be running
                }
                Ok(tr!("rtaskmgr.off").into())
            }
        }
        Id::Shell => shell_set(on),
        _ => {
            let exe = debloat_exe().ok_or("debloat.exe")?;
            let g = id.debloat_group().unwrap();
            let o = Command::new(&exe).args([if on { "--apply" } else { "--undo" }, g]).creation_flags(0x0800_0000).output().map_err(|e| e.to_string())?;
            if o.status.success() {
                Ok(if on { tr!("rtaskmgr.on") } else { tr!("rtaskmgr.restored") }.into())
            } else {
                let err = String::from_utf8_lossy(&o.stderr);
                Err(err.lines().last().unwrap_or("debloat").to_string())
            }
        }
    }
}

/// Возвращает всё включённое здесь (удаление диспетчера). Синхронно; список ошибок.
pub fn undo_all() -> Vec<String> {
    let mut errs = vec![];
    for id in ALL {
        let applied = match id {
            Id::Game => active_profile() == Some(Id::Game),
            Id::Work => active_profile() == Some(Id::Work),
            Id::MemNow => false, // очистка — разовое действие
            Id::MemAuto => winrust_common::mem::auto_on(),
            Id::Calm => winrust_common::calm::auto_on(),
            Id::Shell => shell_any_blocked(),
            _ => id.debloat_group().is_some_and(debloat_applied),
        };
        if applied {
            let donors = if is_profile(id) { donor_pids() } else { vec![] };
            if let Err(e) = run(id, false, &donors) {
                errs.push(format!("{}: {e}", id.title()));
            }
        }
    }
    errs
}


#[cfg(test)]
mod tests {
    use super::*;
    use std::path::Path;
    use super::profiles::{GAME_PROCS, WORK_PROCS, admin_owned, profile_text};

    #[test]
    fn profile_file_round_trip() {
        let t = "game\nsvc|wuauserv\nrun|\"C:\\Users\\a\\OneDrive.exe\" /background\nsvc|BITS\n";
        let (id, svcs, runs) = parse_profile(t).unwrap();
        assert_eq!(id, Id::Game);
        assert_eq!(svcs, ["wuauserv", "BITS"]);
        assert_eq!(runs, ["\"C:\\Users\\a\\OneDrive.exe\" /background"]);
        assert_eq!(parse_profile("junk\n"), None);
        assert_eq!(parse_profile(""), None);
        let written = profile_text(Id::Work, &["BITS"], &["\"a.exe\"".into()]);
        assert_eq!(parse_profile(&written), Some((Id::Work, vec!["BITS".into()], vec!["\"a.exe\"".into()])));
        assert!(!admin_owned(Path::new(r"C:\no such file")));
    }

    #[test]
    fn keys_round_trip_and_lists_are_lower_case() {
        for id in ALL {
            assert_eq!(Id::from_key(id.key()), Some(id));
            assert!(!id.title().is_empty() && !id.desc().is_empty());
        }
        for (p, _) in GAME_PROCS.iter().chain(WORK_PROCS) {
            assert_eq!(*p, p.to_lowercase(), "имена процессов сравниваются в нижнем регистре");
        }
        assert!(shell::ours(r"C:\WINDOWS\System32\systray.exe") && !shell::ours("cmd.exe /c exit"));
    }

    #[test]
    fn needs_admin_without_it() {
        assert!(matches!(state(Id::Game, false), State::Unavailable(_)));
    }

    #[test]
    fn profile_busy_is_mutually_exclusive() {
        for id in ALL {
            assert!(!is_busy_for(&[], id));
        }
        assert!(is_busy_for(&[Id::Game], Id::Game));
        assert!(is_busy_for(&[Id::Game], Id::Work));
        assert!(!is_busy_for(&[Id::Game], Id::MemNow));
        assert!(!is_busy_for(&[Id::Game], Id::Shell));

        assert!(is_busy_for(&[Id::Work], Id::Work));
        assert!(is_busy_for(&[Id::Work], Id::Game));
        assert!(!is_busy_for(&[Id::Work], Id::Dns));

        assert!(is_busy_for(&[Id::Shell], Id::Shell));
        assert!(!is_busy_for(&[Id::Shell], Id::Game));
        assert!(!is_busy_for(&[Id::Shell], Id::Work));
    }
}
