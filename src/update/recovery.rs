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

/// Captures a verified snapshot of currently installed binaries into `%ProgramFiles%\WinRust\previous`
/// right before the first file of `to_version` is swapped into place.
pub(super) fn snapshot_before_update(to_version: &str) -> Result<(), String> {
    let from_version = tracked_version();
    let has_shell = bar_dir().join("topbar.exe").is_file() || rx_dir().join("rs-shell.exe").is_file();
    let initial = if has_shell { BackupHealth::Pending } else { BackupHealth::Verified };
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

fn fresh_topbar_pids() -> Vec<u32> {
    use std::os::windows::fs::MetadataExt;
    let path = bar_dir().join("topbar.exe");
    let target = path.to_string_lossy().to_lowercase();
    let mtime = fs::metadata(&path).ok().map(|m| m.last_write_time());
    let procs = i18n::install::running_exe_snapshot();
    health::fresh_target_pids(&procs, &target, mtime, i18n::install::is_running_stale)
}

/// Marks a pending post-update snapshot as verified once a fresh non-stale `topbar.exe` is observed running.
pub(super) fn check_pending_health_on_watch() {
    let Some(info) = i18n::install::previous_backup_info() else { return };
    if info.health != BackupHealth::Pending {
        return;
    }
    if !fresh_topbar_pids().is_empty() {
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

fn restart_topbar_after_restore() {
    match i18n::install::restart_stale_topbar(|t| crate::task::run(t).is_ok()) {
        Some(true) => {}
        Some(false) => log("autoupdate restore: topbar stopped, its task did not start it"),
        None if bar_dir().join("topbar.exe").is_file() && fresh_topbar_pids().is_empty() => {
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
    } else if i18n::install::restart_stale_topbar(|t| crate::task::run(t).is_ok()) == Some(false) {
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
    let Some(info) = i18n::install::previous_backup_info() else {
        return Ok(());
    };
    if info.health != BackupHealth::Pending {
        return Ok(());
    }
    let Some(task_started) = topbar_restarted else {
        if !fresh_topbar_pids().is_empty() {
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
