//! Live Windows wiring for rollout seeds, pre-update snapshots, post-update shell health checks, and previous-version restore.
use super::{health, policy, snapshot};
use super::*;
use i18n::install::BackupHealth;

/// Stable machine seed for gradual rollout bucketing (prefers admin-owned HKLM `MachineGuid`).
pub(super) fn machine_rollout_seed() -> String {
    let guid = i18n::reg::get_text(r"HKLM\SOFTWARE\Microsoft\Cryptography", "MachineGuid");
    policy::machine_seed_in(&home(), guid.as_deref())
}

/// Every installed executable path under `%ProgramFiles%` that the updater manages.
fn managed_program_files_targets() -> Vec<PathBuf> {
    PAYLOAD
        .iter()
        .map(|(n, _)| *n)
        .chain(i18n::install::stable_installer_asset())
        .flat_map(targets)
        .collect()
}

/// Removes any stored `%ProgramFiles%\WinRust\previous` backup (e.g. after dev/manual installs or when `from_version` is revoked).
pub(super) fn clear_previous_backup() {
    if let Err(e) = snapshot::clear_snapshot_in(&home()) {
        log(&format!("autoupdate: clear previous backup: {e}"));
    }
}

/// Captures a verified snapshot of currently installed binaries into `%ProgramFiles%\WinRust\previous`
/// right before the first file of `to_version` is swapped into place.
/// Checks every installed version signal (`tracked_version()`, raw `version.txt`, and `current()` when
/// running from installed `self_exe()`): if any is revoked, clears any existing backup and skips capture.
/// Also skips snapshotting when `from_version == to_version` on Stable (no dev build).
pub(super) fn snapshot_before_update(to_version: &str) -> Result<(), String> {
    let from_version = tracked_version();
    let version_txt = fs::read_to_string(version_file()).ok();
    let running_self = env::current_exe()
        .ok()
        .and_then(|p| p.canonicalize().ok())
        .zip(self_exe().canonicalize().ok())
        .is_some_and(|(me, own)| me == own)
        .then_some(current());
    let has_dev = i18n::install::installed_dev_build().is_some();
    let revoked = i18n::install::read_revoked_versions();
    match snapshot::plan_snapshot_before_update(
        &from_version,
        version_txt.as_deref(),
        running_self,
        to_version,
        has_dev,
        &revoked,
    ) {
        snapshot::PreUpdateSnapshotPlan::ClearRevoked(rev) => {
            clear_previous_backup();
            log(&format!("autoupdate: skipped backup of revoked version {rev}"));
            return Ok(());
        }
        snapshot::PreUpdateSnapshotPlan::SkipSameVersion => {
            return Ok(());
        }
        snapshot::PreUpdateSnapshotPlan::Capture => {}
    }
    let bar = bar_dir().join("topbar.exe");
    let has_shell = bar.is_file();
    let paused = i18n::topbar_task::is_paused();
    let can_restart = has_shell && !paused && crate::task::launches_enabled("topbar", &bar);
    let topbar_running = has_shell && !paused && !can_restart && any_topbar_running();
    let initial = health::initial_backup_health(has_shell, paused, can_restart, topbar_running);
    let info = snapshot::capture_snapshot_in(
        &home(),
        &program_files(),
        &from_version,
        to_version,
        now_secs(),
        initial,
        &managed_program_files_targets(),
    )?;
    log(&format!(
        "autoupdate: saved previous-version backup {} -> {} ({} files)",
        info.from_version, info.to_version, info.file_count
    ));
    Ok(())
}

fn now_filetime_100ns() -> u64 {
    const WINDOWS_EPOCH_DIFF_100NS: u64 = 116_444_736_000_000_000;
    let unix_100ns = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| (d.as_nanos() / 100) as u64);
    unix_100ns.saturating_add(WINDOWS_EPOCH_DIFF_100NS)
}

fn fresh_topbar_pids() -> Vec<u32> {
    use std::os::windows::fs::MetadataExt;
    let path = bar_dir().join("topbar.exe");
    let target = path.to_string_lossy().to_lowercase();
    let mtime = fs::metadata(&path).ok().map(|m| m.last_write_time());
    let procs = i18n::install::running_exe_snapshot();
    health::fresh_target_pids(&procs, &target, mtime, i18n::install::is_running_stale)
}

fn aged_fresh_topbar_pids() -> Vec<u32> {
    use std::os::windows::fs::MetadataExt;
    let path = bar_dir().join("topbar.exe");
    let target = path.to_string_lossy().to_lowercase();
    let mtime = fs::metadata(&path).ok().map(|m| m.last_write_time());
    let procs = i18n::install::running_exe_snapshot();
    health::fresh_target_pids_aged(
        &procs,
        &target,
        mtime,
        now_filetime_100ns(),
        health::WATCH_MIN_AGE_100NS,
        i18n::install::is_running_stale,
    )
}

fn any_topbar_running() -> bool {
    let target = bar_dir().join("topbar.exe").to_string_lossy().to_lowercase();
    i18n::install::running_exe_snapshot()
        .into_iter()
        .any(|(_, p, _)| i18n::install::matches_exe_or_old(&p, &target))
}

/// Marks a pending post-update snapshot as verified once Stage 2 plugin refresh is complete, `topbar` is not
/// recovery-paused, and a fresh non-stale `topbar.exe` has been continuously alive for at least 5 seconds.
pub(super) fn check_pending_health_on_watch() {
    if i18n::install::plugins_refresh_pending() || i18n::topbar_task::is_paused() {
        return;
    }
    let Some(info) = i18n::install::previous_backup_info() else { return };
    if info.health != BackupHealth::Pending {
        return;
    }
    let aged = aged_fresh_topbar_pids();
    if health::can_mark_passive_verified(false, false, &aged) {
        let _ = snapshot::set_snapshot_health_in(&home(), BackupHealth::Verified);
        let _ = i18n::install::clear_blocked_version_in(&home());
        log(&format!("autoupdate: marked {} shell health verified", info.to_version));
    }
}

fn acquire_lock_retry() -> Option<UpdateLock> {
    for _ in 0..10 {
        if let Some(l) = UpdateLock::acquire() {
            return Some(l);
        }
        thread::sleep(std::time::Duration::from_millis(150));
    }
    None
}

pub(super) fn has_topbar_scheduled_task() -> bool {
    if i18n::topbar_task::is_paused() {
        return false;
    }
    let (state, cmd_ok) = crate::task::inspect_task_for_exe("topbar", &bar_dir().join("topbar.exe"));
    health::can_restart_topbar_task(false, state, cmd_ok)
}

fn restart_topbar_after_restore() {
    let has_task = has_topbar_scheduled_task();
    match i18n::install::restart_stale_topbar_if(has_task, |t| crate::task::run(t).is_ok()) {
        Some(true) => {}
        Some(false) => log("autoupdate restore: topbar stopped, its task did not start it"),
        None if has_task && bar_dir().join("topbar.exe").is_file() && fresh_topbar_pids().is_empty() => {
            if let Err(e) = crate::task::run("topbar") {
                log(&format!("autoupdate restore: could not start topbar task: {e}"));
            }
        }
        None => {}
    }
}

fn restore_previous_locked(block_reason: &str, ensure_topbar_running: bool) -> Result<snapshot::RestoreReport, String> {
    let rep = snapshot::restore_snapshot_in(&home(), &program_files(), block_reason, |src, dst| {
        apply_targets(src, std::slice::from_ref(&dst.to_path_buf()), &put)
    })?;
    sync_arp_version(&rep.restored_version);
    sync_updater_presence(&self_exe());
    crate::install::repair_tm_debugger();
    if ensure_topbar_running {
        restart_topbar_after_restore();
    } else if i18n::install::restart_stale_topbar_if(has_topbar_scheduled_task(), |t| crate::task::run(t).is_ok()) == Some(false) {
        log("autoupdate restore: topbar stopped, its task did not start it");
    }
    Ok(rep)
}

/// Verifies shell health after `autoupdate` restarted `topbar.exe`.
/// If the updated `topbar.exe` fails to launch or crashes during the stability window, automatically restores
/// the saved previous-version snapshot, blocks the failing version from unattended re-install, and restarts `topbar`.
pub(super) fn verify_post_update_shell_or_restore(
    topbar_restarted: Option<bool>,
    held_lock: Option<UpdateLock>,
) -> Result<(), String> {
    let Some(info) = i18n::install::previous_backup_info_raw_in(&home()) else {
        return Ok(());
    };
    if info.health != BackupHealth::Pending
        || i18n::install::installed_dev_build_in(&home()).is_some()
        || i18n::topbar_task::is_paused()
    {
        return Ok(());
    }
    let Some(task_started) = topbar_restarted else {
        let pending_refresh = i18n::install::plugins_refresh_pending();
        if !pending_refresh && health::can_mark_passive_verified(false, false, &aged_fresh_topbar_pids()) {
            let _ = snapshot::set_snapshot_health_in(&home(), BackupHealth::Verified);
            let _ = i18n::install::clear_blocked_version_in(&home());
        }
        return Ok(());
    };
    match health::evaluate_shell_health(task_started, health::HealthConfig::DEFAULT, fresh_topbar_pids, || {
        thread::sleep(std::time::Duration::from_millis(500));
    }) {
        health::HealthVerdict::Healthy { pid } => {
            let _ = snapshot::set_snapshot_health_in(&home(), BackupHealth::Verified);
            let _ = i18n::install::clear_blocked_version_in(&home());
            log(&format!("autoupdate: shell health verified for {} (topbar pid={pid})", info.to_version));
            Ok(())
        }
        health::HealthVerdict::Failed(failure) => {
            let reason = failure.summary();
            log(&format!(
                "autoupdate: shell health check failed for {} ({reason}); restoring {}",
                info.to_version, info.from_version
            ));
            let _lock = match held_lock.or_else(acquire_lock_retry) {
                Some(l) => l,
                None => return Err(format!("shell health check failed ({reason}), and update lock was busy during auto-restore")),
            };
            match restore_previous_locked("health-check", true) {
                Ok(rep) => {
                    let msg = trf!(
                        "installer.health_check_restored",
                        to = rep.blocked_version,
                        reason = reason,
                        from = rep.restored_version
                    );
                    log(&format!("autoupdate: {msg}"));
                    save_state(None, &msg);
                    Err(msg)
                }
                Err(re) => {
                    let msg = format!("shell health check failed ({reason}); automatic restore also failed: {re}");
                    log(&format!("autoupdate: ERROR {msg}"));
                    save_state(None, &msg);
                    Err(msg)
                }
            }
        }
    }
}

/// Explicitly restores the saved previous WinRust version from `%ProgramFiles%\WinRust\previous`.
pub(crate) fn restore_previous_version() -> Result<String, String> {
    let Some(_lock) = UpdateLock::acquire() else {
        return Err(tr!("installer.autoupdate_already_running").into());
    };
    if i18n::install::previous_backup_info().is_none() {
        return Err(tr!("installer.no_previous_version_backup").into());
    }
    match restore_previous_locked("manual-rollback", false) {
        Ok(rep) => {
            let msg = trf!(
                "installer.restored_previous_version",
                from = rep.restored_version,
                count = rep.files_restored
            );
            log(&format!("autoupdate restore-previous: {msg} (blocked {})", rep.blocked_version));
            save_state(None, &msg);
            Ok(msg)
        }
        Err(e) => {
            log(&format!("autoupdate restore-previous: ERROR {e}"));
            save_state(None, &i18n::install::friendly_update_error(&e));
            Err(e)
        }
    }
}
