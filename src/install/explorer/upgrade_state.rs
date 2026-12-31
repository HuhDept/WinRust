//! Persisted upgrade-backup state and retry lifecycle rules (also tested via `explorer-shell-verify`, std only).
use std::{fs, io::Write, path::{Path, PathBuf}};
use super::{InstallKind, LaunchMode, StartupOutcome};

pub(crate) const UPGRADE_BACKUP_DIR: &str = "upgrade-prev";
pub(crate) const UPGRADE_STATE_FILE: &str = "state.txt";
pub(crate) const UPGRADE_PENDING_ACTIVE: u32 = 1;
pub(crate) const UPGRADE_PENDING_RETIRED: u32 = 2;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum PendingState {
    None,
    Active,
    Retired,
}

impl PendingState {
    pub(crate) fn from_dword(val: Option<u32>) -> Self {
        match val {
            Some(UPGRADE_PENDING_ACTIVE) => Self::Active,
            Some(UPGRADE_PENDING_RETIRED) => Self::Retired,
            _ => Self::None,
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct PersistedUpgrade {
    pub(crate) sid: String,
    pub(crate) shell_val: Option<(String, String)>,
    pub(crate) task_xml: Option<String>,
    pub(crate) run_val: Option<(String, String)>,
    pub(crate) replace_explorer: Option<(String, String)>,
    pub(crate) auto_restart: Option<u32>,
    pub(crate) mode: Option<LaunchMode>,
    pub(crate) has_rust_explorer_bak: bool,
    pub(crate) has_rs_shell_bak: bool,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum BackupAction {
    SkipFresh,
    CaptureNew,
    CompletePartial,
    PurgeStaleThenCapture,
    ReuseExisting,
    CorruptPending,
}

pub(crate) fn upgrade_backup_dir(rx_dir: &Path) -> PathBuf {
    rx_dir.join(UPGRADE_BACKUP_DIR)
}

/// Selects how to handle `upgrade-prev` before modifying files:
/// - `PendingState::Retired` -> previous install already succeeded; purge stale backup before capturing a fresh one.
/// - `state.txt` present (not retired) -> always reuse without overwriting.
/// - Backup exe(s) exist without `state.txt` and not active -> complete missing files/state without overwriting existing backups.
/// - `PendingState::Active` without `state.txt` -> refuse to overwrite or synthesize state from possibly upgraded files.
pub(crate) fn backup_action(
    kind: InstallKind,
    pending: PendingState,
    state_exists: bool,
    any_bak_exists: bool,
) -> BackupAction {
    if kind == InstallKind::Fresh {
        BackupAction::SkipFresh
    } else if pending == PendingState::Retired {
        BackupAction::PurgeStaleThenCapture
    } else if state_exists {
        BackupAction::ReuseExisting
    } else if any_bak_exists {
        if pending == PendingState::Active { BackupAction::CorruptPending } else { BackupAction::CompletePartial }
    } else if pending == PendingState::Active {
        BackupAction::CorruptPending
    } else {
        BackupAction::CaptureNew
    }
}

/// Retires upgrade retry state safely:
/// 1. When backup files exist, marks `RX_UPGRADE_PENDING = 2` (retired) BEFORE attempting deletion.
/// 2. Removes `upgrade-prev`. If deletion fails, returns `Err` and leaves `RX_UPGRADE_PENDING = 2`
///    so future upgrades purge the stale backup instead of reusing it or being blocked.
/// 3. Deletes `RX_UPGRADE_PENDING` ONLY after `remove_backup()` succeeds.
pub(crate) fn clear_retry_state_with(
    has_backup: bool,
    pending: PendingState,
    mark_retired: impl FnOnce() -> Result<(), String>,
    remove_backup: impl FnOnce() -> Result<(), String>,
    clear_pending: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    if !has_backup && pending == PendingState::None {
        return Ok(());
    }
    if has_backup && pending != PendingState::Retired {
        mark_retired()?;
    }
    remove_backup()?;
    if pending != PendingState::None || has_backup {
        clear_pending()?;
    }
    Ok(())
}

/// Only confirmed startup clears pending markers and retained upgrade backups.
pub(crate) fn should_cleanup_after_install(outcome: StartupOutcome) -> bool {
    outcome == StartupOutcome::Running
}

/// Never delete an existing backup reused from an earlier interrupted or delayed upgrade.
pub(crate) fn should_cleanup_on_unrecovered_error(reused_backup: bool) -> bool {
    !reused_backup
}

fn escape_val(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for ch in s.chars() {
        match ch {
            '\\' => out.push_str(r"\\"),
            '\r' => out.push_str(r"\r"),
            '\n' => out.push_str(r"\n"),
            '\t' => out.push_str(r"\t"),
            c => out.push(c),
        }
    }
    out
}

fn unescape_val(s: &str) -> Result<String, String> {
    let mut out = String::with_capacity(s.len());
    let mut chars = s.chars();
    while let Some(ch) = chars.next() {
        if ch != '\\' {
            out.push(ch);
            continue;
        }
        match chars.next() {
            Some('\\') => out.push('\\'),
            Some('r') => out.push('\r'),
            Some('n') => out.push('\n'),
            Some('t') => out.push('\t'),
            Some(other) => return Err(format!("invalid escape '\\{other}' in upgrade state")),
            None => return Err("truncated escape in upgrade state".into()),
        }
    }
    Ok(out)
}

fn mode_str(mode: Option<LaunchMode>) -> &'static str {
    match mode {
        Some(LaunchMode::DirectShell) => "direct",
        Some(LaunchMode::OverlayTask) => "task",
        Some(LaunchMode::OverlayRun) => "run",
        None => "none",
    }
}

fn parse_mode(s: &str) -> Result<Option<LaunchMode>, String> {
    match s {
        "direct" => Ok(Some(LaunchMode::DirectShell)),
        "task" => Ok(Some(LaunchMode::OverlayTask)),
        "run" => Ok(Some(LaunchMode::OverlayRun)),
        "none" => Ok(None),
        _ => Err(format!("unknown mode '{s}' in upgrade state")),
    }
}

fn parse_pair(raw: &str, key: &str) -> Result<(String, String), String> {
    let (ty, data) = raw.split_once('\t').ok_or_else(|| format!("malformed '{key}' in upgrade state"))?;
    Ok((unescape_val(ty)?, unescape_val(data)?))
}

fn parse_flag(raw: &str, key: &str) -> Result<bool, String> {
    match raw {
        "1" => Ok(true),
        "0" => Ok(false),
        _ => Err(format!("invalid '{key}' flag in upgrade state")),
    }
}

pub(crate) fn format_state(s: &PersistedUpgrade) -> String {
    let mut lines = vec![
        "version=1".to_string(),
        format!("sid={}", escape_val(&s.sid)),
        format!("mode={}", mode_str(s.mode)),
        format!("has_rust_explorer={}", u8::from(s.has_rust_explorer_bak)),
        format!("has_rs_shell={}", u8::from(s.has_rs_shell_bak)),
    ];
    if let Some(v) = s.auto_restart {
        lines.push(format!("auto_restart={v}"));
    }
    if let Some((ty, data)) = &s.shell_val {
        lines.push(format!("shell={}\t{}", escape_val(ty), escape_val(data)));
    }
    if let Some((ty, data)) = &s.run_val {
        lines.push(format!("run={}\t{}", escape_val(ty), escape_val(data)));
    }
    if let Some((ty, data)) = &s.replace_explorer {
        lines.push(format!("replace_explorer={}\t{}", escape_val(ty), escape_val(data)));
    }
    if let Some(xml) = &s.task_xml {
        lines.push(format!("task_xml={}", escape_val(xml)));
    }
    lines.join("\n") + "\n"
}

pub(crate) fn parse_state(text: &str) -> Result<PersistedUpgrade, String> {
    let (mut version, mut sid, mut mode) = (None, None, None);
    let (mut has_re, mut has_sh) = (None, None);
    let (mut auto_restart, mut shell_val, mut run_val, mut replace_explorer, mut task_xml) = (None, None, None, None, None);
    for line in text.lines().filter(|l| !l.trim().is_empty()) {
        let (k, v) = line.split_once('=').ok_or_else(|| "malformed line in upgrade state".to_string())?;
        match k {
            "version" => version = Some(v),
            "sid" => sid = Some(unescape_val(v)?),
            "mode" => mode = Some(parse_mode(v)?),
            "has_rust_explorer" => has_re = Some(parse_flag(v, k)?),
            "has_rs_shell" => has_sh = Some(parse_flag(v, k)?),
            "auto_restart" => auto_restart = Some(v.parse::<u32>().map_err(|_| "invalid auto_restart in upgrade state".to_string())?),
            "shell" => shell_val = Some(parse_pair(v, k)?),
            "run" => run_val = Some(parse_pair(v, k)?),
            "replace_explorer" => replace_explorer = Some(parse_pair(v, k)?),
            "task_xml" => task_xml = Some(unescape_val(v)?),
            _ => return Err(format!("unknown key '{k}' in upgrade state")),
        }
    }
    if version != Some("1") {
        return Err("unsupported upgrade state version".into());
    }
    let sid = sid.filter(|s| !s.trim().is_empty()).ok_or_else(|| "missing sid in upgrade state".to_string())?;
    Ok(PersistedUpgrade {
        sid,
        shell_val,
        task_xml,
        run_val,
        replace_explorer,
        auto_restart,
        mode: mode.ok_or_else(|| "missing mode in upgrade state".to_string())?,
        has_rust_explorer_bak: has_re.ok_or_else(|| "missing has_rust_explorer in upgrade state".to_string())?,
        has_rs_shell_bak: has_sh.ok_or_else(|| "missing has_rs_shell in upgrade state".to_string())?,
    })
}

fn write_file_atomic(dst: &Path, bytes: &[u8]) -> Result<(), String> {
    let tmp = dst.with_added_extension(format!("tmp-{}", std::process::id()));
    let res = (|| {
        let mut f = fs::OpenOptions::new().write(true).create(true).truncate(true).open(&tmp)
            .map_err(|e| format!("{}: {e}", tmp.display()))?;
        f.write_all(bytes).and_then(|()| f.sync_all()).map_err(|e| format!("{}: {e}", tmp.display()))?;
        drop(f);
        fs::rename(&tmp, dst).map_err(|e| format!("{}: {e}", dst.display()))
    })();
    if res.is_err() {
        let _ = fs::remove_file(&tmp);
    }
    res
}

fn copy_file_new_atomic(src: &Path, dst: &Path) -> Result<(), String> {
    if dst.exists() {
        return Err(format!("{}: backup already exists and will not be overwritten", dst.display()));
    }
    let tmp = dst.with_added_extension(format!("tmp-{}", std::process::id()));
    let res = (|| {
        fs::copy(src, &tmp).map_err(|e| format!("{}: {e}", tmp.display()))?;
        let f = fs::OpenOptions::new().write(true).open(&tmp).map_err(|e| format!("{}: {e}", tmp.display()))?;
        f.sync_all().map_err(|e| format!("{}: {e}", tmp.display()))?;
        drop(f);
        fs::hard_link(&tmp, dst).map_err(|e| format!("{}: {e}", dst.display()))
    })();
    let _ = fs::remove_file(&tmp);
    res
}

/// Saves original executables and metadata under `rx_dir\upgrade-prev` without overwriting or deleting pre-existing backups.
pub(crate) fn save_upgrade_backup(rx_dir: &Path, state: &PersistedUpgrade) -> Result<Vec<(PathBuf, PathBuf)>, String> {
    save_or_complete_backup(rx_dir, state, false)
}

/// Completes an interrupted backup where executable backup(s) exist without `state.txt`.
/// Existing backup executables are preserved verbatim; only missing executables and `state.txt` are created.
pub(crate) fn complete_partial_backup(rx_dir: &Path, mut state: PersistedUpgrade) -> Result<(PersistedUpgrade, Vec<(PathBuf, PathBuf)>), String> {
    let dir = upgrade_backup_dir(rx_dir);
    state.has_rust_explorer_bak |= dir.join("rust-explorer.exe").is_file();
    state.has_rs_shell_bak |= dir.join("rs-shell.exe").is_file();
    let pairs = save_or_complete_backup(rx_dir, &state, true)?;
    Ok((state, pairs))
}

fn save_or_complete_backup(
    rx_dir: &Path,
    state: &PersistedUpgrade,
    allow_existing_exes: bool,
) -> Result<Vec<(PathBuf, PathBuf)>, String> {
    let dir = upgrade_backup_dir(rx_dir);
    let created_dir = !dir.exists();
    fs::create_dir_all(&dir).map_err(|e| format!("{}: {e}", dir.display()))?;
    let state_path = dir.join(UPGRADE_STATE_FILE);
    if state_path.exists() {
        return Err(format!("{}: backup state already exists and will not be overwritten", state_path.display()));
    }
    let mut created_files = Vec::new();
    let mut pairs = Vec::new();
    let specs = [
        ("rust-explorer.exe", state.has_rust_explorer_bak),
        ("rs-shell.exe", state.has_rs_shell_bak),
    ];
    let res = (|| {
        for (name, wanted) in specs {
            if !wanted {
                continue;
            }
            let live = rx_dir.join(name);
            let bak = dir.join(name);
            if allow_existing_exes && bak.is_file() {
                pairs.push((live, bak));
                continue;
            }
            copy_file_new_atomic(&live, &bak)?;
            created_files.push(bak.clone());
            pairs.push((live, bak));
        }
        write_file_atomic(&state_path, format_state(state).as_bytes())?;
        created_files.push(state_path.clone());
        Ok(())
    })();
    if let Err(e) = res {
        // Delete only artifacts created during this call; never destroy pre-existing valid backups.
        for p in created_files {
            let _ = fs::remove_file(p);
        }
        if created_dir {
            let _ = fs::remove_dir(&dir);
        }
        return Err(e);
    }
    Ok(pairs)
}

/// Loads a previously persisted upgrade backup, checking user SID and required backup executables.
pub(crate) fn load_upgrade_backup(rx_dir: &Path, expected_sid: &str) -> Result<(PersistedUpgrade, Vec<(PathBuf, PathBuf)>), String> {
    let dir = upgrade_backup_dir(rx_dir);
    let state_path = dir.join(UPGRADE_STATE_FILE);
    let text = fs::read_to_string(&state_path).map_err(|e| format!("{}: {e}", state_path.display()))?;
    let state = parse_state(&text)?;
    if !state.sid.eq_ignore_ascii_case(expected_sid) {
        return Err(format!("upgrade backup belongs to a different user ({})", state.sid));
    }
    let mut pairs = Vec::new();
    for (name, expected) in [("rust-explorer.exe", state.has_rust_explorer_bak), ("rs-shell.exe", state.has_rs_shell_bak)] {
        if !expected {
            continue;
        }
        let bak = dir.join(name);
        if !bak.is_file() {
            return Err(format!("{}: missing persisted upgrade backup executable", bak.display()));
        }
        pairs.push((rx_dir.join(name), bak));
    }
    Ok((state, pairs))
}

/// Removes persisted upgrade backup files and the `upgrade-prev` directory, propagating non-`NotFound` errors.
pub(crate) fn remove_upgrade_backup(rx_dir: &Path) -> Result<(), String> {
    let dir = upgrade_backup_dir(rx_dir);
    let mut errs = Vec::new();
    for name in ["rust-explorer.exe", "rs-shell.exe", UPGRADE_STATE_FILE] {
        let p = dir.join(name);
        if let Err(e) = fs::remove_file(&p) && e.kind() != std::io::ErrorKind::NotFound {
            errs.push(format!("{}: {e}", p.display()));
        }
    }
    if let Err(e) = fs::remove_dir(&dir)
        && !matches!(e.kind(), std::io::ErrorKind::NotFound | std::io::ErrorKind::DirectoryNotEmpty)
    {
        errs.push(format!("{}: {e}", dir.display()));
    }
    if errs.is_empty() { Ok(()) } else { Err(errs.join("; ")) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::{AtomicU64, Ordering};

    fn temp_dir(tag: &str) -> PathBuf {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let dir = std::env::temp_dir().join(format!("winrust-upstate-{tag}-{}-{id}", std::process::id()));
        let _ = fs::remove_dir_all(&dir);
        fs::create_dir_all(&dir).unwrap();
        dir
    }

    fn sample_state(sid: &str) -> PersistedUpgrade {
        PersistedUpgrade {
            sid: sid.to_string(),
            shell_val: Some(("REG_SZ".into(), r#""C:\Program Files\rust-explorer\rs-shell.exe""#.into())),
            task_xml: Some("<Task>\r\n  <LogonTrigger><UserId>PC\\user</UserId></LogonTrigger>\n\t<!-- note -->\n</Task>".into()),
            run_val: Some(("REG_SZ".into(), r#""C:\Program Files\rust-explorer\rs-shell.exe" --overlay"#.into())),
            replace_explorer: Some(("REG_DWORD".into(), "1".into())),
            auto_restart: Some(1),
            mode: Some(LaunchMode::OverlayTask),
            has_rust_explorer_bak: true,
            has_rs_shell_bak: true,
        }
    }

    #[test]
    fn backup_action_and_cleanup_rules_preserve_pending_upgrade_backups() {
        assert_eq!(backup_action(InstallKind::Fresh, PendingState::Active, true, true), BackupAction::SkipFresh);
        assert_eq!(backup_action(InstallKind::Upgrade, PendingState::None, false, false), BackupAction::CaptureNew);
        assert_eq!(backup_action(InstallKind::Upgrade, PendingState::Active, true, true), BackupAction::ReuseExisting);
        assert_eq!(backup_action(InstallKind::Upgrade, PendingState::None, true, false), BackupAction::ReuseExisting);
        assert_eq!(backup_action(InstallKind::Upgrade, PendingState::None, false, true), BackupAction::CompletePartial);
        assert_eq!(backup_action(InstallKind::Upgrade, PendingState::Active, false, true), BackupAction::CorruptPending);
        assert_eq!(backup_action(InstallKind::Upgrade, PendingState::Active, false, false), BackupAction::CorruptPending);
        assert_eq!(backup_action(InstallKind::Upgrade, PendingState::Retired, true, true), BackupAction::PurgeStaleThenCapture);
        assert_eq!(backup_action(InstallKind::Upgrade, PendingState::Retired, false, true), BackupAction::PurgeStaleThenCapture);
        assert_eq!(backup_action(InstallKind::Upgrade, PendingState::Retired, false, false), BackupAction::PurgeStaleThenCapture);
        assert_eq!(PendingState::from_dword(None), PendingState::None);
        assert_eq!(PendingState::from_dword(Some(UPGRADE_PENDING_ACTIVE)), PendingState::Active);
        assert_eq!(PendingState::from_dword(Some(UPGRADE_PENDING_RETIRED)), PendingState::Retired);
        assert!(should_cleanup_after_install(StartupOutcome::Running));
        assert!(!should_cleanup_after_install(StartupOutcome::DelayedPending));
        assert!(should_cleanup_on_unrecovered_error(false));
        assert!(!should_cleanup_on_unrecovered_error(true));
    }

    #[test]
    fn partial_cleanup_failure_marks_retired_keeps_flag_and_allows_subsequent_upgrade() {
        use std::cell::{Cell, RefCell};
        // Case 1: Nothing on disk or in registry -> no-op.
        clear_retry_state_with(false, PendingState::None, || panic!("no mark"), || panic!("no rm"), || panic!("no clear")).unwrap();

        // Case 2: mark_retired() fails -> neither remove_backup nor clear_pending runs.
        let err = clear_retry_state_with(
            true,
            PendingState::Active,
            || Err("registry denied".into()),
            || panic!("must not remove before retiring"),
            || panic!("must not clear before retiring"),
        );
        assert_eq!(err, Err("registry denied".into()));

        // Case 3: remove_upgrade_backup() fails -> marks Retired BEFORE delete, NEVER clears RX_UPGRADE_PENDING.
        let pending = Cell::new(PendingState::Active);
        let steps = RefCell::new(Vec::new());
        let err = clear_retry_state_with(
            true,
            pending.get(),
            || { steps.borrow_mut().push("mark_retired"); pending.set(PendingState::Retired); Ok(()) },
            || { steps.borrow_mut().push("remove_backup"); Err("rs-shell.exe locked".into()) },
            || { steps.borrow_mut().push("clear_pending"); pending.set(PendingState::None); Ok(()) },
        );
        assert_eq!(err, Err("rs-shell.exe locked".into()));
        assert_eq!(*steps.borrow(), vec!["mark_retired", "remove_backup"]);
        assert_eq!(pending.get(), PendingState::Retired, "pending flag must remain Retired when backup delete fails");

        // Next upgrade sees Retired (even with stale state.txt OR missing state.txt + leftover exe) -> PurgeStaleThenCapture.
        assert_eq!(backup_action(InstallKind::Upgrade, pending.get(), true, true), BackupAction::PurgeStaleThenCapture);
        assert_eq!(backup_action(InstallKind::Upgrade, pending.get(), false, true), BackupAction::PurgeStaleThenCapture);

        // Case 4: Subsequent cleanup after lock releases clears backup FIRST, then removes RX_UPGRADE_PENDING.
        steps.borrow_mut().clear();
        clear_retry_state_with(
            true,
            pending.get(),
            || { steps.borrow_mut().push("mark_retired"); Ok(()) },
            || { steps.borrow_mut().push("remove_backup"); Ok(()) },
            || { steps.borrow_mut().push("clear_pending"); pending.set(PendingState::None); Ok(()) },
        ).unwrap();
        assert_eq!(*steps.borrow(), vec!["remove_backup", "clear_pending"]);
        assert_eq!(pending.get(), PendingState::None);

        // Case 5: Even if backup dir was already gone while Retired flag lingered, next upgrade purges flag cleanly.
        assert_eq!(backup_action(InstallKind::Upgrade, PendingState::Retired, false, false), BackupAction::PurgeStaleThenCapture);
        let mut cleared = false;
        clear_retry_state_with(false, PendingState::Retired, || panic!("no mark"), || Ok(()), || { cleared = true; Ok(()) }).unwrap();
        assert!(cleared);
    }

    #[test]
    fn retired_stale_backup_is_purged_and_replaced_by_fresh_v2_backup() {
        let rx = temp_dir("purge-stale");
        let sid = "S-1-5-21-1001";
        fs::write(rx.join("rust-explorer.exe"), b"v1-explorer").unwrap();
        fs::write(rx.join("rs-shell.exe"), b"v1-shell").unwrap();
        save_upgrade_backup(&rx, &sample_state(sid)).unwrap();
        // v2 is now installed and confirmed; stale v1 backup lingered under PendingState::Retired.
        fs::write(rx.join("rust-explorer.exe"), b"v2-explorer").unwrap();
        fs::write(rx.join("rs-shell.exe"), b"v2-shell").unwrap();

        let bdir = upgrade_backup_dir(&rx);
        assert_eq!(
            backup_action(InstallKind::Upgrade, PendingState::Retired, bdir.join(UPGRADE_STATE_FILE).is_file(), true),
            BackupAction::PurgeStaleThenCapture
        );
        remove_upgrade_backup(&rx).unwrap();
        save_upgrade_backup(&rx, &sample_state(sid)).unwrap();
        assert_eq!(fs::read(bdir.join("rust-explorer.exe")).unwrap(), b"v2-explorer");
        assert_eq!(fs::read(bdir.join("rs-shell.exe")).unwrap(), b"v2-shell");
        let _ = fs::remove_dir_all(&rx);
    }

    #[test]
    fn state_serialization_round_trips_and_rejects_corrupt_data() {
        let s = sample_state("S-1-5-21-1001");
        assert_eq!(parse_state(&format_state(&s)).unwrap(), s);

        let empty = PersistedUpgrade {
            sid: "S-1-5-21-1002".into(),
            shell_val: None,
            task_xml: None,
            run_val: None,
            replace_explorer: None,
            auto_restart: None,
            mode: None,
            has_rust_explorer_bak: false,
            has_rs_shell_bak: false,
        };
        assert_eq!(parse_state(&format_state(&empty)).unwrap(), empty);
        assert!(parse_state("version=2\nsid=S-1-5-21-1\nmode=none\nhas_rust_explorer=0\nhas_rs_shell=0\n").is_err());
        assert!(parse_state("version=1\nsid=\nmode=none\nhas_rust_explorer=0\nhas_rs_shell=0\n").is_err());
        assert!(parse_state("version=1\nsid=S-1-5-21-1\nmode=bogus\nhas_rust_explorer=0\nhas_rs_shell=0\n").is_err());
        assert!(parse_state("version=1\nsid=S-1-5-21-1\nmode=task\nhas_rust_explorer=0\nhas_rs_shell=0\nunknown=1\n").is_err());
        assert!(parse_state("version=1\nsid=S-1-5-21-1\nmode=task\nhas_rust_explorer=0\nhas_rs_shell=0\nauto_restart=abc\n").is_err());
    }

    #[test]
    fn delayed_upgrade_restart_reuses_original_backup_never_overwrites_and_cleans_after_confirmed_retry() {
        let rx = temp_dir("lifecycle");
        let sid = "S-1-5-21-1001";
        let re_live = rx.join("rust-explorer.exe");
        let sh_live = rx.join("rs-shell.exe");
        fs::write(&re_live, b"v1-explorer").unwrap();
        fs::write(&sh_live, b"v1-shell").unwrap();
        let v1_state = sample_state(sid);

        // Run 1: first upgrade captures v1 backup before replacing executables.
        assert_eq!(backup_action(InstallKind::Upgrade, PendingState::None, false, false), BackupAction::CaptureNew);
        save_upgrade_backup(&rx, &v1_state).unwrap();
        // Attempting to capture again over existing backup is refused.
        assert!(save_upgrade_backup(&rx, &v1_state).is_err());
        // Overwrite live binaries with v2; startup returns DelayedPending -> backup stays intact.
        fs::write(&re_live, b"v2-explorer").unwrap();
        fs::write(&sh_live, b"v2-shell").unwrap();
        assert!(!should_cleanup_after_install(StartupOutcome::DelayedPending));

        // Run 2 (simulated installer restart): pending state selects ReuseExisting and preserves v1 bytes.
        let bdir = upgrade_backup_dir(&rx);
        assert_eq!(
            backup_action(InstallKind::Upgrade, PendingState::Active, bdir.join(UPGRADE_STATE_FILE).is_file(), bdir.join("rs-shell.exe").is_file()),
            BackupAction::ReuseExisting
        );
        let (loaded, pairs) = load_upgrade_backup(&rx, sid).unwrap();
        assert_eq!(loaded, v1_state);
        assert_eq!(fs::read(bdir.join("rust-explorer.exe")).unwrap(), b"v1-explorer");
        assert_eq!(fs::read(bdir.join("rs-shell.exe")).unwrap(), b"v1-shell");
        // Another user's SID cannot consume the backup.
        assert!(load_upgrade_backup(&rx, "S-1-5-21-9999").is_err());

        // Simulated failed retry recovers original v1 binaries, not v2.
        for (live, bak) in &pairs {
            fs::copy(bak, live).unwrap();
        }
        assert_eq!(fs::read(&re_live).unwrap(), b"v1-explorer");
        assert_eq!(fs::read(&sh_live).unwrap(), b"v1-shell");

        // Run 3 (successful retry with confirmed StartupOutcome::Running): backup cleans up completely.
        assert!(should_cleanup_after_install(StartupOutcome::Running));
        remove_upgrade_backup(&rx).unwrap();
        assert!(!bdir.exists());
        // Repeated cleanup is idempotent.
        remove_upgrade_backup(&rx).unwrap();
        let _ = fs::remove_dir_all(&rx);
    }

    #[test]
    fn load_upgrade_backup_rejects_missing_persisted_executable() {
        let rx = temp_dir("missing-bak");
        let sid = "S-1-5-21-1001";
        fs::write(rx.join("rust-explorer.exe"), b"v1-explorer").unwrap();
        fs::write(rx.join("rs-shell.exe"), b"v1-shell").unwrap();
        save_upgrade_backup(&rx, &sample_state(sid)).unwrap();
        fs::remove_file(upgrade_backup_dir(&rx).join("rs-shell.exe")).unwrap();
        assert!(load_upgrade_backup(&rx, sid).is_err());
        let _ = fs::remove_dir_all(&rx);
    }

    #[test]
    fn partial_backup_without_state_preserves_existing_exe_and_refused_save_keeps_valid_backup() {
        let rx = temp_dir("partial");
        let sid = "S-1-5-21-1001";
        let bdir = upgrade_backup_dir(&rx);
        fs::create_dir_all(&bdir).unwrap();
        fs::write(rx.join("rust-explorer.exe"), b"v1-live-explorer").unwrap();
        fs::write(rx.join("rs-shell.exe"), b"v1-live-shell").unwrap();
        // Simulate interrupted backup after rs-shell.exe was copied, before rust-explorer.exe or state.txt.
        fs::write(bdir.join("rs-shell.exe"), b"v1-original-shell").unwrap();

        assert_eq!(backup_action(InstallKind::Upgrade, PendingState::None, false, true), BackupAction::CompletePartial);
        let (completed, pairs) = complete_partial_backup(&rx, PersistedUpgrade {
            has_rust_explorer_bak: true,
            has_rs_shell_bak: false,
            ..sample_state(sid)
        }).unwrap();
        assert!(completed.has_rust_explorer_bak && completed.has_rs_shell_bak);
        assert_eq!(pairs.len(), 2);
        // Existing backup executable must NOT be overwritten; missing one is copied; state.txt is written.
        assert_eq!(fs::read(bdir.join("rs-shell.exe")).unwrap(), b"v1-original-shell");
        assert_eq!(fs::read(bdir.join("rust-explorer.exe")).unwrap(), b"v1-live-explorer");
        assert!(bdir.join(UPGRADE_STATE_FILE).is_file());

        // Refusing to overwrite an existing valid backup must NOT delete it.
        assert!(save_upgrade_backup(&rx, &sample_state(sid)).is_err());
        assert_eq!(fs::read(bdir.join("rs-shell.exe")).unwrap(), b"v1-original-shell");
        assert_eq!(fs::read(bdir.join("rust-explorer.exe")).unwrap(), b"v1-live-explorer");
        assert!(bdir.join(UPGRADE_STATE_FILE).is_file());

        // Pending upgrade missing state.txt must report CorruptPending rather than synthesizing from live files.
        fs::remove_file(bdir.join(UPGRADE_STATE_FILE)).unwrap();
        assert_eq!(backup_action(InstallKind::Upgrade, PendingState::Active, false, true), BackupAction::CorruptPending);
        let _ = fs::remove_dir_all(&rx);
    }
}
