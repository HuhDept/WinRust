use crate::catalog::{BLOCK, DEF_PROCS, Group, HOSTS_BEGIN, UPD_TASKS, WINGET_TASK, regs, services, upd_services};
use crate::probe::{
    Val, defender_exclusions, defender_paths, has_winget, hosts_block, hosts_path, ps, psq,
    read_hosts, reg_set, reg_val, run, start_mode, task_enabled, undo_path,
    tasks, write_hosts,
};
mod log;
pub(crate) use log::Log;
use std::{env, fs, io};
use winrust_common::{tweaks::{TELEMETRY_TASKS, bg_regs, ntfs_regs, vbs_regs}, tr, trf};

pub(crate) fn plan(g: Group) {
    println!("{}", tr!("debloat.dry_run_nothing_is_changed"));
    if g == Group::Hdd { crate::hdd::plan_hdd(); return; }
    let (svcs, regs): (Vec<(&str, &str)>, Vec<(&str, &str, u32, &str)>) = match g {
        Group::Base => (services(), regs()),
        Group::Updaters => (upd_services(), vec![]),
        Group::Ntfs => (vec![], ntfs_regs()),
        Group::Background => (vec![], bg_regs()),
        Group::Vbs => (vec![], vbs_regs()),
        _ => (vec![], vec![]),
    };
    for (svc, why) in svcs {
        match start_mode(svc) {
            None => println!("{}", trf!("debloat.service_not_present", svc)),
            Some("disabled") => println!("{}", trf!("debloat.service_already_disabled", svc)),
            Some(m) => println!("{}", trf!("debloat.service_disabled", svc, m, why)),
        }
    }
    for (key, value, data, why) in regs {
        let state = match reg_val(key, value) {
            Val::Dword(d) if d == data => tr!("debloat.already_set").to_string(),
            Val::Dword(d) => trf!("debloat.label", d = d, data = data),
            Val::Missing => trf!("debloat.none", data = data),
            Val::Other => tr!("debloat.not_a_dword_left_alone").into(),
        };
        println!("{}", trf!("debloat.policy", value, state, why));
    }
    let list = match g {
        Group::Base => tasks(TELEMETRY_TASKS),
        Group::Updaters => tasks(UPD_TASKS),
        _ => vec![],
    };
    for t in list {
        println!("{}", trf!("debloat.task_disabled", t));
    }
    match g {
        Group::Updaters => {
            let winget = if has_winget() {
                tr!("debloat.weekly_winget_upgrade_all")
            } else {
                tr!("debloat.skipped_winget_is_not_installed")
            };
            println!("{}", trf!("debloat.task", WINGET_TASK, winget));
        }
        Group::Defender => {
            for p in defender_paths() {
                println!("{}", trf!("debloat.exclude", p));
            }
            for p in DEF_PROCS {
                println!("{}", trf!("debloat.exclude_process", p));
            }
        }
        Group::Dns => println!("{}", trf!("debloat.hosts_ad_tracker_domains_0", BLOCK.len())),
        _ => {}
    }
}

/// The left-margin marker of an apply line: six columns in every language, so the text after it starts in the same column.
pub(crate) fn done(ok: bool) -> &'static str {
    if ok {
        tr!("debloat.done")
    } else {
        tr!("debloat.failed")
    }
}

fn apply_services(list: &[(&str, &str)], log: &mut Log) -> Result<u32, String> {
    apply_services_with(list, log, start_mode, winrust_common::svc::set_start, winrust_common::svc::stop)
}

fn apply_services_with(list: &[(&str, &str)], log: &mut Log, mut query: impl FnMut(&str) -> Option<&'static str>, mut set_start: impl FnMut(&str, &str) -> bool, mut stop: impl FnMut(&str) -> bool) -> Result<u32, String> {
    let mut failed = 0;
    for (svc, _) in list {
        match query(svc) {
            None => println!("{}", trf!("debloat.skip_not_present", svc)),
            Some("disabled") => println!("{}", trf!("debloat.skip_already_disabled", svc)),
            Some(mode) => {
                let ok = log.record(&format!("svc|{svc}|{mode}"), || set_start(svc, "disabled"))?;
                if ok { stop(svc); }
                failed += !ok as u32;
                println!("{}", trf!("debloat.disabled", done(ok), svc, mode));
            }
        }
    }
    Ok(failed)
}

fn apply_regs(list: &[(&str, &str, u32, &str)], log: &mut Log) -> Result<u32, String> {
    let mut failed = 0;
    for (key, value, data, _) in list {
        let old = match reg_val(key, value) {
            Val::Dword(d) if d == *data => {
                println!("{}", trf!("debloat.skip_already", value = value, data = data));
                continue;
            }
            Val::Other => {
                println!("{}", trf!("debloat.skip_not_a_dword_left", value = value));
                continue;
            }
            Val::Dword(d) => d.to_string(),
            Val::Missing => "-".into(),
        };
        let ok = log.record(&format!("reg|{key}|{value}|{old}"), || reg_set(key, value, *data))?;
        failed += !ok as u32;
        println!("{}", trf!("debloat.label_2", done(ok), value = value, data = data));
    }
    Ok(failed)
}

fn apply_tasks(list: &[&str], log: &mut Log) -> Result<u32, String> {
    let mut failed = 0;
    for t in tasks(list) {
        if task_enabled(&t) != Some(true) {
            println!("{}", trf!("debloat.skip_already_disabled_2", t = t));
            continue;
        }
        let ok = log.record(&format!("task|{t}"), || run("schtasks.exe", &["/change", "/tn", &t, "/disable"]).0)?;
        failed += !ok as u32;
        println!("{}", trf!("debloat.disabled_2", done(ok), t = t));
    }
    Ok(failed)
}

pub(crate) fn can_replace_updaters(winget_present: bool) -> Result<(), String> {
    if winget_present {
        Ok(())
    } else {
        Err(trf!("debloat.skip_winget_is_not_installed", WINGET_TASK = WINGET_TASK))
    }
}

fn apply_updaters(log: &mut Log) -> Result<u32, String> {
    can_replace_updaters(has_winget())?;
    // our task first: without it the apps' own updaters have to stay on
    if task_enabled(WINGET_TASK).is_some() {
        println!("{}", trf!("debloat.skip_already_there", WINGET_TASK = WINGET_TASK));
    } else {
        // as the signed-in user (winget is a per-user app), elevated so installers do not ask; no window (conhost --headless).
        // Nothing is looked up in folders the user can write (PATH, the WindowsApps alias, their PowerShell modules): a planted
        // winget.cmd there would run as administrator. winget.exe is taken from the installed package itself.
        let user = env::var(winrust_common::reg::SID_ENV).ok().filter(|s| winrust_common::reg::valid_sid(s)).map_or("([Security.Principal.WindowsIdentity]::GetCurrent().Name)".to_string(), |s| psq(&s));
        let system32 = format!(r"{}\System32", env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into()));
        let upgrade = r"$env:PSModulePath=$PSHOME+'\Modules'; $p=Get-AppxPackage Microsoft.DesktopAppInstaller | Where-Object {$_.PackageFamilyName -eq 'Microsoft.DesktopAppInstaller_8wekyb3d8bbwe'} | Select-Object -First 1; & ($p.InstallLocation+'\winget.exe') upgrade --all --silent --accept-source-agreements --accept-package-agreements --disable-interactivity";
        let conhost = psq(&format!(r"{system32}\conhost.exe"));
        let argument = psq(&format!(r#"--headless {system32}\WindowsPowerShell\v1.0\powershell.exe -NoProfile -NonInteractive -Command "{upgrade}""#));
        let dir = psq(&system32);
        let script = format!(
            "$a=New-ScheduledTaskAction -Execute {conhost} -WorkingDirectory {dir} -Argument {argument}; \
             $t=New-ScheduledTaskTrigger -Weekly -DaysOfWeek Sunday -At 12:00; \
             $s=New-ScheduledTaskSettingsSet -StartWhenAvailable -RunOnlyIfNetworkAvailable -AllowStartIfOnBatteries -ExecutionTimeLimit (New-TimeSpan -Hours 2); \
             $p=New-ScheduledTaskPrincipal -UserId {user} -LogonType Interactive -RunLevel Highest; \
             Register-ScheduledTask -TaskPath '\\WinRust\\' -TaskName 'Update apps' -Action $a -Trigger $t -Settings $s -Principal $p -Force -ErrorAction Stop | Out-Null"
        );
        let ok = log.record(&format!("newtask|{WINGET_TASK}"), || ps(&script).0)?;
        println!("{}", trf!("debloat.weekly_winget_upgrade_all_sunday", done(ok), WINGET_TASK = WINGET_TASK));
        if !ok { return Ok(1); }
    }
    Ok(apply_services(&upd_services(), log)? + apply_tasks(UPD_TASKS, log)?)
}

fn apply_defender(log: &mut Log) -> Result<u32, String> {
    let have = defender_exclusions()?;
    let paths: Vec<String> = defender_paths().into_iter().filter(|p| !have.contains(&p.to_lowercase())).collect();
    let procs: Vec<&str> = DEF_PROCS.iter().copied().filter(|p| !have.contains(&p.to_lowercase())).collect();
    if paths.is_empty() && procs.is_empty() {
        println!("{}", tr!("debloat.skip_nothing_new_to_exclude"));
        return Ok(0);
    }
    let before = log.len()?;
    for p in &paths {
        log.line(&format!("mpx|path|{p}"))?;
    }
    for p in &procs {
        log.line(&format!("mpx|proc|{p}"))?;
    }
    let list = |v: &[&str]| v.iter().map(|s| psq(s)).collect::<Vec<_>>().join(",");
    let mut cmd = "Add-MpPreference -ErrorAction Stop".to_string();
    if !paths.is_empty() {
        cmd += &format!(" -ExclusionPath {}", list(&paths.iter().map(String::as_str).collect::<Vec<_>>()));
    }
    if !procs.is_empty() {
        cmd += &format!(" -ExclusionProcess {}", list(&procs));
    }
    let ok = ps(&cmd).0;
    if !ok {
        let _ = ps(&cmd.replacen("Add-", "Remove-", 1)); // in case a part of them got in
        log.cut(before)?;
    }
    for p in paths.iter().map(String::as_str).chain(procs.iter().copied()) {
        println!("{}", trf!("debloat.exclude_2", done(ok), p));
    }
    Ok(!ok as u32)
}

fn apply_dns(log: &mut Log) -> Result<u32, String> {
    let path = hosts_path();
    let text = match read_hosts(&path) {
        Ok(text) => text,
        Err(e) if e.kind() == io::ErrorKind::NotFound => String::new(),
        Err(e) => return Err(format!("{}: {e}", path.display())), // unreadable is not empty: writing would wipe it
    };
    if text.contains(HOSTS_BEGIN) {
        println!("{}", tr!("debloat.skip_hosts_the_block_is"));
        return Ok(0);
    }
    let before = log.len()?;
    log.line("hosts|block")?;
    let new = format!("{}\r\n\r\n{}", text.trim_end_matches(['\r', '\n']), hosts_block());
    let ok = write_hosts(&path, new.trim_start_matches(['\r', '\n'])).is_ok();
    if !ok && !read_hosts(&path).is_ok_and(|now| now.contains(HOSTS_BEGIN)) {
        log.cut(before)?;
    }
    let _ = run("ipconfig.exe", &["/flushdns"]);
    println!("{}", trf!("debloat.hosts_domains_blocked", done(ok), BLOCK.len()));
    Ok(!ok as u32)
}

pub(crate) fn apply(g: Group) -> Result<(), String> {
    let path = undo_path(g);
    let dir = path.parent().unwrap();
    // a junction put there by another user must not be followed (and re-permissioned below)
    if fs::symlink_metadata(dir).is_ok_and(|m| m.file_type().is_symlink()) {
        let _ = fs::remove_dir(dir);
    }
    fs::create_dir_all(dir).map_err(|e| trf!("debloat.cannot_create_run_as_admin", dir.display(), e = e))?;
    // only administrators may write here: the undo files are replayed elevated
    let d = dir.display().to_string();
    let _ = run("icacls.exe", &[&d, "/setowner", "*S-1-5-32-544", "/Q"]);
    let _ = run("icacls.exe", &[&d, "/inheritance:r", "/grant:r", "*S-1-5-32-544:(OI)(CI)F", "*S-1-5-18:(OI)(CI)F", "*S-1-5-32-545:(OI)(CI)RX", "/Q"]);
    let mut log = Log::open(&path).map_err(|e| trf!("debloat.label_3", path.display(), e = e))?;
    let result = (|| Ok::<u32, String>(match g {
        Group::Base => {
            let failed = apply_services(&services(), &mut log)? + apply_regs(&regs(), &mut log)?;
            apply_tasks(TELEMETRY_TASKS, &mut log)?; // a task this Windows refuses to disable is printed, but must not fail the install
            failed
        }
        Group::Updaters => apply_updaters(&mut log)?,
        Group::Defender => apply_defender(&mut log)?,
        Group::Ntfs => apply_regs(&ntfs_regs(), &mut log)?,
        Group::Dns => apply_dns(&mut log)?,
        Group::Background => apply_regs(&bg_regs(), &mut log)?,
        Group::Vbs => apply_regs(&vbs_regs(), &mut log)?,
        Group::Hdd => crate::hdd::apply_hdd(&mut log)?,
    }))();
    // nothing was changed (all skipped, or an error before the first change): no undo file, so the group does not show as applied
    let cleanup = log.finish(&path);
    let failed = result?;
    cleanup?;
    println!("{}", trf!("debloat.undo_information_saved_to_some", path.display()));
    if failed > 0 { Err(trf!("debloat.change_s_failed_run_as", failed = failed)) } else { Ok(()) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::{fs::OpenOptions, path::{Path, PathBuf}};
    use std::sync::atomic::{AtomicU64, Ordering};

    fn temp_log() -> (Log, PathBuf) {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = env::temp_dir().join(format!("winrust-debloat-apply-{}-{id}.txt", std::process::id()));
        let f = OpenOptions::new().create(true).truncate(true).write(true).open(&path).unwrap();
        drop(f);
        (Log::open(&path).unwrap(), path)
    }

    #[test]
    fn empty_journal_is_removed_before_releasing_the_writer() {
        let (log, path) = temp_log();
        log.finish(&path).unwrap();
        assert!(!path.exists());
        assert!(crate::undo::undo_file(&path, |_| panic!("unexpected restore")).is_ok());
    }

    fn second_apply(path: &Path) -> Result<bool, String> {
        Log::open(path).map_err(|e| e.to_string())?.record("reg|HKLM\\Example|Second|7", || true)
    }

    #[test]
    fn overlapping_apply_cannot_erase_a_successful_record() {
        let (mut log, path) = temp_log();
        log.line("reg|HKLM\\Example|Original|5").unwrap();
        assert!(!log.record("reg|HKLM\\Example|First|1", || {
            assert!(second_apply(&path).is_err());
            assert!(crate::undo::undo_file(&path, |_| panic!("busy journal replayed")).is_err());
            false
        }).unwrap());
        drop(log);
        assert!(second_apply(&path).unwrap());
        assert_eq!(fs::read_to_string(&path).unwrap(), "reg|HKLM\\Example|Original|5\nreg|HKLM\\Example|Second|7\n");
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn overlapping_undo_cannot_erase_a_successful_record() {
        let (mut log, path) = temp_log();
        log.line("reg|HKLM\\Example|First|1").unwrap();
        drop(log);
        crate::undo::undo_file(&path, |_| {
            assert!(second_apply(&path).is_err());
            assert!(crate::undo::undo_file(&path, |_| panic!("double undo")).is_err());
            true
        }).unwrap();
        assert!(!path.exists());
        assert!(second_apply(&path).unwrap());
        assert_eq!(fs::read_to_string(&path).unwrap(), "reg|HKLM\\Example|Second|7\n");
        fs::remove_file(path).unwrap();
    }

    #[test]
    fn record_truncates_failed_entry_leaving_no_phantom_undo() {
        let (mut log, path) = temp_log();
        assert_eq!(log.len().unwrap(), 0);
        let ok = log.record(r"reg|HKLM\Example|Value|-", || {
            assert_eq!(fs::read_to_string(&path).unwrap(), "reg|HKLM\\Example|Value|-\n");
            false
        }).unwrap();
        assert!(!ok);
        assert_eq!(log.len().unwrap(), 0);
        drop(log);
        assert_eq!(fs::read_to_string(&path).unwrap(), "");
        let _ = fs::remove_file(path);
    }

    #[test]
    fn record_keeps_only_succeeded_entries() {
        let (mut log, path) = temp_log();
        assert!(log.record(r"reg|HKLM\Example|First|-", || true).unwrap());
        let after_first = log.len().unwrap();
        assert!(!log.record(r"task|\Vendor\Update", || false).unwrap());
        assert_eq!(log.len().unwrap(), after_first);
        assert_eq!(fs::read_to_string(&path).unwrap(), "reg|HKLM\\Example|First|-\n");

        assert!(log.record("svc|DiagTrack|auto", || true).unwrap());
        drop(log);
        assert_eq!(fs::read_to_string(&path).unwrap(), "reg|HKLM\\Example|First|-\nsvc|DiagTrack|auto\n");
        let _ = fs::remove_file(path);
    }

    #[test]
    fn base_debloat_leaves_windows_error_reporting_available() {
        let (mut log, path) = temp_log();
        let mut changes = Vec::new();
        apply_services_with(
            &services(),
            &mut log,
            |svc| svc.eq_ignore_ascii_case("WerSvc").then_some("demand"),
            |svc, mode| {
                changes.push((svc.to_owned(), mode.to_owned()));
                true
            },
            |_| true,
        ).unwrap();
        drop(log);
        fs::remove_file(path).unwrap();
        assert!(changes.is_empty(), "changed WerSvc startup: {changes:?}");
    }

    #[test]
    fn apply_services_skips_stop_and_rolls_back_when_set_start_fails() {
        let (mut log, path) = temp_log();
        let mut stopped = Vec::new();
        let failed = apply_services_with(
            &[("FailSvc", "why")],
            &mut log,
            |_| Some("auto"),
            |_, _| false,
            |svc| {
                stopped.push(svc.to_owned());
                true
            },
        ).unwrap();
        assert_eq!(failed, 1);
        assert!(stopped.is_empty());
        assert_eq!(log.len().unwrap(), 0);
        drop(log);
        assert_eq!(fs::read_to_string(&path).unwrap(), "");
        let _ = fs::remove_file(path);

        let (mut log, path) = temp_log();
        let mut stopped = Vec::new();
        let failed = apply_services_with(
            &[("Missing", ""), ("AlreadyOff", ""), ("OkSvc", ""), ("FailSvc", "")],
            &mut log,
            |svc| match svc {
                "Missing" => None,
                "AlreadyOff" => Some("disabled"),
                "OkSvc" => Some("auto"),
                "FailSvc" => Some("demand"),
                _ => unreachable!(),
            },
            |svc, mode| {
                assert_eq!(mode, "disabled");
                svc == "OkSvc"
            },
            |svc| {
                stopped.push(svc.to_owned());
                true
            },
        ).unwrap();
        assert_eq!(failed, 1);
        assert_eq!(stopped, ["OkSvc"]);
        drop(log);
        assert_eq!(fs::read_to_string(&path).unwrap(), "svc|OkSvc|auto\n");
        let _ = fs::remove_file(path);
    }
}

