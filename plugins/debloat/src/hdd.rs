use crate::apply::{Log, done};
use crate::probe::{Val, ps, reg_set, reg_val};
use winrust_common::{reg, tr, trf};

pub(crate) const DO_POLICY_KEY: &str = r"HKLM\SOFTWARE\Policies\Microsoft\Windows\DeliveryOptimization";

/// Registry tweaks exclusive to the `hdd` profile (disjoint from `ntfs` and `background` so per-group
/// undo journals never overwrite each other's saved original values).
pub(crate) fn hdd_regs() -> Vec<(&'static str, &'static str, u32, &'static str)> {
    vec![(
        DO_POLICY_KEY,
        "DOAbsoluteMaxCacheSize",
        2,
        tr!("debloat.caps_delivery_optimization_cache_at"),
    )]
}

pub(crate) fn all_hdd_regs() -> Vec<(&'static str, &'static str, u32, &'static str)> {
    hdd_regs()
}

pub(crate) fn created_key_allowed(key: &str) -> bool {
    key.eq_ignore_ascii_case(DO_POLICY_KEY)
}

/// Whitelisted MMAgent features. Only `ApplicationPreLaunch` may ever be toggled; `SysMain` and `MemoryCompression`
/// are strictly preserved. Commands are compile-time string literals: no undo text is ever interpolated into PowerShell.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum MmAgentFeature {
    ApplicationPreLaunch,
}

impl MmAgentFeature {
    pub(crate) fn parse(s: &str) -> Option<Self> {
        if s.eq_ignore_ascii_case("ApplicationPreLaunch") {
            Some(Self::ApplicationPreLaunch)
        } else {
            None
        }
    }

    pub(crate) fn as_str(self) -> &'static str {
        match self {
            Self::ApplicationPreLaunch => "ApplicationPreLaunch",
        }
    }

    pub(crate) fn query_cmd(self) -> &'static str {
        match self {
            Self::ApplicationPreLaunch => "(Get-MMAgent).ApplicationPreLaunch",
        }
    }

    pub(crate) fn disable_cmd(self) -> &'static str {
        match self {
            Self::ApplicationPreLaunch => "Disable-MMAgent -ApplicationPreLaunch",
        }
    }

    pub(crate) fn enable_cmd(self) -> &'static str {
        match self {
            Self::ApplicationPreLaunch => "Enable-MMAgent -ApplicationPreLaunch",
        }
    }
}

pub(crate) fn parse_mmagent_bool((ok, out): (bool, String)) -> Result<bool, String> {
    if !ok {
        return Err(out.trim().to_string());
    }
    match out.trim().to_ascii_lowercase().as_str() {
        "true" => Ok(true),
        "false" => Ok(false),
        other => Err(format!("unexpected Get-MMAgent output: {other}")),
    }
}

pub(crate) fn plan_hdd() {
    println!("{}", tr!("debloat.profile_safe_hdd_optimization_sysmain"));
    for (key, value, data, why) in hdd_regs() {
        let state = match reg_val(key, value) {
            Val::Dword(d) if d == data => tr!("debloat.already_set").to_string(),
            Val::Dword(d) => format!("{d} -> {data}"),
            Val::Missing => trf!("debloat.none", data = data),
            Val::Other => tr!("debloat.not_a_dword_left_alone").into(),
        };
        println!("{}", trf!("debloat.policy", value, state, why));
    }
    let mm_state = match parse_mmagent_bool(ps(MmAgentFeature::ApplicationPreLaunch.query_cmd())) {
        Ok(true) => tr!("debloat.on_off"),
        Ok(false) => tr!("debloat.already_off"),
        Err(_) => tr!("debloat.unavailable_will_be_skipped"),
    };
    let mm_why = tr!("debloat.app_prelaunch_off_sysmain_and");
    println!("{}", trf!("debloat.mmagent", MmAgentFeature::ApplicationPreLaunch.as_str(), mm_state, mm_why));
}

pub(crate) fn apply_hdd(log: &mut Log) -> Result<u32, String> {
    apply_hdd_with(
        log,
        |k| reg::exists(&reg::user_path(k), None),
        reg_val,
        reg_set,
        ps,
    )
}

pub(crate) fn apply_hdd_with(
    log: &mut Log,
    mut key_exists: impl FnMut(&str) -> bool,
    mut query_reg: impl FnMut(&str, &str) -> Val,
    mut write_reg: impl FnMut(&str, &str, u32) -> bool,
    mut run_ps: impl FnMut(&'static str) -> (bool, String),
) -> Result<u32, String> {
    let mut failed = 0;
    let do_key_existed = key_exists(DO_POLICY_KEY);
    let mut do_key_logged = false;
    for (key, value, data, _) in hdd_regs() {
        let old = match query_reg(key, value) {
            Val::Dword(d) if d == data => {
                println!("{}", trf!("debloat.skip_already_2", value = value, d = d));
                continue;
            }
            Val::Other => {
                println!("{}", trf!("debloat.skip_not_a_dword_left", value = value));
                continue;
            }
            Val::Dword(d) => d.to_string(),
            Val::Missing => "-".into(),
        };
        let before_key = log.len()?;
        let need_key_entry = !do_key_existed && !do_key_logged && key.eq_ignore_ascii_case(DO_POLICY_KEY);
        if need_key_entry {
            log.line(&format!("regkey|{DO_POLICY_KEY}"))?;
        }
        let ok = log.record(&format!("reg|{key}|{value}|{old}"), || write_reg(key, value, data))?;
        if need_key_entry {
            if ok { do_key_logged = true; } else { log.cut(before_key)?; }
        }
        failed += !ok as u32;
        println!("{}", trf!("debloat.label_4", done(ok), value = value, data = data));
    }
    failed += apply_mmagent_with(MmAgentFeature::ApplicationPreLaunch, log, &mut run_ps)?;
    Ok(failed)
}

fn apply_mmagent_with(
    feature: MmAgentFeature,
    log: &mut Log,
    run_ps: &mut impl FnMut(&'static str) -> (bool, String),
) -> Result<u32, String> {
    match parse_mmagent_bool(run_ps(feature.query_cmd())) {
        Err(_) => {
            println!("{}", trf!("debloat.warn_mmagent_unavailable_skipped_without", feature.as_str()));
            Ok(0)
        }
        Ok(false) => {
            println!("{}", trf!("debloat.skip_mmagent_already_off", feature.as_str()));
            Ok(0)
        }
        Ok(true) => {
            let entry = format!("mmagent|{}|true", feature.as_str());
            let ok = log.record(&entry, || run_ps(feature.disable_cmd()).0)?;
            if ok {
                println!("{}", trf!("debloat.mmagent_off", done(true), feature.as_str()));
            } else {
                println!("{}", trf!("debloat.warn_could_not_disable_mmagent", feature.as_str()));
            }
            Ok(!ok as u32)
        }
    }
}

pub(crate) fn restore_mmagent(feature: MmAgentFeature, enabled: bool) -> bool {
    restore_mmagent_with(feature, enabled, ps)
}

pub(crate) fn restore_mmagent_with(
    feature: MmAgentFeature,
    enabled: bool,
    mut run_ps: impl FnMut(&'static str) -> (bool, String),
) -> bool {
    let cmd = if enabled { feature.enable_cmd() } else { feature.disable_cmd() };
    run_ps(cmd).0
}

pub(crate) fn restore_created_key(key: &str) -> bool {
    restore_created_key_with(
        key,
        |k| reg::exists(&reg::user_path(k), None),
        |k| reg::values(&reg::user_path(k)).is_empty() && reg::subkeys(&reg::user_path(k)).is_empty(),
        |k| reg::delete_tree(&reg::user_path(k)).is_ok(),
    )
}

pub(crate) fn restore_created_key_with(
    key: &str,
    exists: impl FnOnce(&str) -> bool,
    is_empty: impl FnOnce(&str) -> bool,
    delete_tree: impl FnOnce(&str) -> bool,
) -> bool {
    if !created_key_allowed(key) {
        return false;
    }
    if !exists(key) || !is_empty(key) {
        return true;
    }
    delete_tree(key)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::undo::{UndoEntry, known, parse_undo_line, undo_journal};
    use std::{
        cell::{Cell, RefCell},
        collections::HashMap,
        env,
        fs::{self, OpenOptions},
        path::PathBuf,
        sync::atomic::{AtomicU64, Ordering},
    };

    fn temp_log() -> (Log, PathBuf) {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = env::temp_dir().join(format!("winrust-debloat-hdd-{}-{id}.txt", std::process::id()));
        let f = OpenOptions::new().create(true).truncate(true).write(true).open(&path).unwrap();
        drop(f);
        (Log::open(&path).unwrap(), path)
    }

    #[test]
    fn undo_whitelists_reject_forbidden_services_regs_and_mmagent() {
        for svc in ["DoSvc", "dosvc", "DefragSvc", "SysMain", "sysmain"] {
            let line = format!("svc|{svc}|auto");
            let entry = parse_undo_line(&line).unwrap();
            assert!(!known(&entry), "undo::known must reject {svc}");
        }
        for (k, v) in [
            (r"HKLM\SYSTEM\CurrentControlSet\Control\Session Manager\Memory Management", "PagingFiles"),
            (r"HKLM\SYSTEM\CurrentControlSet\Enum\SCSI\Disk\Device Parameters\Disk", "CacheIsPowerProtected"),
        ] {
            let line = format!("reg|{k}|{v}|0");
            let entry = parse_undo_line(&line).unwrap();
            assert!(!known(&entry), "undo::known must reject {k}\\{v}");
        }
        assert!(MmAgentFeature::parse("MemoryCompression").is_none());
        assert!(parse_undo_line("mmagent|MemoryCompression|true").is_none());
        assert!(parse_undo_line("mmagent|ApplicationPreLaunch; calc|true").is_none());
    }

    #[test]
    fn mmagent_parsing_handles_true_false_and_errors() {
        assert_eq!(parse_mmagent_bool((true, "True\r\n".into())), Ok(true));
        assert_eq!(parse_mmagent_bool((true, "  false \n".into())), Ok(false));
        assert!(parse_mmagent_bool((false, "Access denied".into())).is_err());
        assert!(parse_mmagent_bool((true, String::new())).is_err());
        assert!(parse_mmagent_bool((true, "maybe".into())).is_err());
    }

    #[test]
    fn mmagent_failure_warns_truncates_and_does_not_abort_registry_tweaks() {
        let (mut log, path) = temp_log();
        let mut written = Vec::new();
        let failed = apply_hdd_with(
            &mut log,
            |_| false,
            |_, _| Val::Missing,
            |k, v, d| {
                written.push((k.to_string(), v.to_string(), d));
                true
            },
            |cmd| {
                if cmd.contains("Get-MMAgent") {
                    (true, "True\r\n".into())
                } else {
                    (false, "Disable-MMAgent failed".into())
                }
            },
        ).unwrap();
        assert_eq!(failed, 1, "Disable-MMAgent failure must count as failed after Get-MMAgent returned true");
        assert_eq!(written.len(), 1);
        drop(log);
        let text = fs::read_to_string(&path).unwrap();
        assert!(!text.contains("mmagent|"), "failed MMAgent entry must be truncated from undo log");
        assert!(text.contains(&format!("regkey|{DO_POLICY_KEY}\n")));
        let _ = fs::remove_file(path);
    }

    #[test]
    fn apply_and_undo_round_trip_lifo_and_delete_newly_created_policy_key() {
        let (mut log, path) = temp_log();
        let store: RefCell<HashMap<(String, String), u32>> = RefCell::new(HashMap::new());
        let do_key_exists = Cell::new(false);
        let mut prelaunch = true;

        let failed = apply_hdd_with(
            &mut log,
            |k| if k.eq_ignore_ascii_case(DO_POLICY_KEY) { do_key_exists.get() } else { true },
            |k, v| store.borrow().get(&(k.into(), v.into())).copied().map_or(Val::Missing, Val::Dword),
            |k, v, d| {
                if k.eq_ignore_ascii_case(DO_POLICY_KEY) {
                    do_key_exists.set(true);
                }
                store.borrow_mut().insert((k.into(), v.into()), d);
                true
            },
            |cmd| {
                if cmd.contains("Get-MMAgent") {
                    (true, if prelaunch { "True\r\n" } else { "False\r\n" }.into())
                } else if cmd.contains("Disable-MMAgent -ApplicationPreLaunch") {
                    prelaunch = false;
                    (true, String::new())
                } else {
                    panic!("unexpected PS cmd: {cmd}");
                }
            },
        ).unwrap();
        assert_eq!(failed, 0);
        drop(log);
        assert!(do_key_exists.get());
        assert!(!prelaunch);
        assert_eq!(store.borrow().get(&(DO_POLICY_KEY.into(), "DOAbsoluteMaxCacheSize".into())), Some(&2));

        let mut steps = Vec::new();
        undo_journal(&path, fs::read_to_string(&path), |entry| {
            assert!(known(&entry));
            match entry {
                UndoEntry::MmAgent { feature, enabled } => {
                    steps.push(format!("mmagent:{}:{enabled}", feature.as_str()));
                    restore_mmagent_with(feature, enabled, |cmd| {
                        assert_eq!(cmd, "Enable-MMAgent -ApplicationPreLaunch");
                        prelaunch = true;
                        (true, String::new())
                    })
                }
                UndoEntry::Registry { key, value, previous: "-" } => {
                    steps.push(format!("del:{value}"));
                    store.borrow_mut().remove(&(key.into(), value.into()));
                    true
                }
                UndoEntry::Registry { key, value, previous } => {
                    let v: u32 = previous.parse().unwrap();
                    steps.push(format!("set:{value}={v}"));
                    store.borrow_mut().insert((key.into(), value.into()), v);
                    true
                }
                UndoEntry::CreatedRegKey(key) => {
                    steps.push(format!("delkey:{key}"));
                    restore_created_key_with(
                        key,
                        |_| do_key_exists.get(),
                        |k| store.borrow().keys().all(|(sk, _)| !sk.eq_ignore_ascii_case(k)),
                        |_| {
                            do_key_exists.set(false);
                            true
                        },
                    )
                }
                _ => panic!("unexpected undo entry"),
            }
        }).unwrap();

        assert!(!path.exists(), "undo file removed after full restore");
        assert!(!do_key_exists.get(), "newly created DeliveryOptimization key deleted once empty");
        assert!(prelaunch, "ApplicationPreLaunch re-enabled");
        assert!(!store.borrow().contains_key(&(DO_POLICY_KEY.into(), "DOAbsoluteMaxCacheSize".into())));
        assert_eq!(steps.last().unwrap(), &format!("delkey:{DO_POLICY_KEY}"));
    }

    #[test]
    fn restore_created_key_keeps_non_empty_and_rejects_unknown_keys() {
        assert!(!restore_created_key_with(r"HKLM\SOFTWARE\Other", |_| true, |_| true, |_| panic!("must not delete")));
        assert!(restore_created_key_with(DO_POLICY_KEY, |_| true, |_| false, |_| panic!("must not delete non-empty")));
        assert!(restore_created_key_with(DO_POLICY_KEY, |_| false, |_| true, |_| panic!("already absent")));
        let mut deleted = false;
        assert!(restore_created_key_with(DO_POLICY_KEY, |_| true, |_| true, |_| {
            deleted = true;
            true
        }));
        assert!(deleted);
    }
}
