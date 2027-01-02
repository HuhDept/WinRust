//! Snapshot and recovery for `rust-explorer` upgrades so failed or delayed updates preserve the prior working shell.
use super::*;

pub(super) struct PriorShell {
    kind: InstallKind,
    reused: bool,
    state: PersistedUpgrade,
    exe_backups: Vec<(PathBuf, PathBuf)>,
}

fn restore_if_changed<T: PartialEq>(
    current: Result<T, String>,
    expected: &T,
    errs: &mut Vec<String>,
    restore: impl FnOnce() -> Result<(), String>,
) {
    match current {
        Ok(cur) if cur == *expected => {}
        Ok(_) => if let Err(e) = restore() { errs.push(e); },
        Err(e) => errs.push(e),
    }
}

impl PriorShell {
    /// Captures the prior working shell into `upgrade-prev` before replacing files, or reuses an existing
    /// persisted backup across installer restarts without overwriting it.
    pub(super) fn capture_or_reuse(sid: &str, kind: InstallKind, pending: PendingState) -> Result<Self, String> {
        let rx = rx_dir();
        let bdir = upgrade_backup_dir(&rx);
        let state_exists = bdir.join(UPGRADE_STATE_FILE).is_file();
        let any_bak_exists = bdir.join("rust-explorer.exe").is_file() || bdir.join("rs-shell.exe").is_file();
        match backup_action(kind, pending, state_exists, any_bak_exists) {
            BackupAction::SkipFresh => Ok(Self {
                kind,
                reused: false,
                state: PersistedUpgrade {
                    sid: sid.to_string(),
                    shell_val: None,
                    task_xml: None,
                    run_val: None,
                    replace_explorer: None,
                    auto_restart: None,
                    mode: None,
                    has_rust_explorer_bak: false,
                    has_rs_shell_bak: false,
                },
                exe_backups: Vec::new(),
            }),
            BackupAction::ReuseExisting => {
                let (state, exe_backups) = load_upgrade_backup(&rx, sid)?;
                Ok(Self { kind, reused: true, state, exe_backups })
            }
            BackupAction::CorruptPending => Err(format!(
                "{}: UpgradePending is set but upgrade backup state.txt is missing; existing backup files were preserved",
                bdir.display()
            )),
            BackupAction::CaptureNew | BackupAction::CompletePartial | BackupAction::PurgeStaleThenCapture => {
                let purging = pending == PendingState::Retired;
                if purging {
                    remove_upgrade_backup(&rx)?;
                    remove_dword(RX_UPGRADE_PENDING)?;
                }
                let complete = !purging && !state_exists && any_bak_exists;
                let wl_key = i18n::reg::for_user(HKCU_WINLOGON, sid);
                let run_key = i18n::reg::for_user(RUN_KEY, sid);
                let switch_key = i18n::reg::for_user(RX_SWITCH, sid);
                let shell_val = reg_get(&wl_key, "Shell")?;
                let task_xml = crate::task::task_xml("rs-overlay")?;
                let run_val = reg_get(&run_key, "rs-overlay")?;
                let replace_explorer = reg_get(&switch_key, "ReplaceExplorer")?;
                let auto_restart = trim_read(AUTO_RESTART_SHELL.target)?;
                let sh = rx.join("rs-shell.exe");
                let sh_str = sh.to_string_lossy();
                let mode = if !sh.is_file() {
                    None
                } else if shell_val.as_ref().is_some_and(|(_, v)| folder_backup::is_our_shell_value(v, &sh_str)) {
                    Some(LaunchMode::DirectShell)
                } else if verify_overlay_task(sid, &sh) {
                    Some(LaunchMode::OverlayTask)
                } else if run_val.as_ref().is_some_and(|(_, v)| matches_overlay_run_value(v, &sh)) {
                    Some(LaunchMode::OverlayRun)
                } else {
                    None
                };
                let state = PersistedUpgrade {
                    sid: sid.to_string(),
                    shell_val,
                    task_xml,
                    run_val,
                    replace_explorer,
                    auto_restart,
                    mode,
                    has_rust_explorer_bak: rx.join("rust-explorer.exe").is_file(),
                    has_rs_shell_bak: sh.is_file(),
                };
                let (state, exe_backups) = if complete {
                    complete_partial_backup(&rx, state)?
                } else {
                    let pairs = save_upgrade_backup(&rx, &state)?;
                    (state, pairs)
                };
                Ok(Self { kind, reused: complete, state, exe_backups })
            }
        }
    }

    pub(super) fn is_reused(&self) -> bool {
        self.reused
    }

    pub(super) fn has_prior_shell(&self) -> bool {
        self.kind == InstallKind::Upgrade && self.state.mode.is_some() && self.state.has_rs_shell_bak
    }

    /// Restores the captured prior executables and registrations without deleting existing working shell state.
    pub(super) fn restore(&self, auto_restart_written: bool, topbar_prep: &mut TopbarPrepOutcome) -> Result<StartupOutcome, String> {
        let mut errs = Vec::new();
        for n in ["rs-shell.exe", "rust-explorer.exe"] {
            if let Err(e) = kill_and_confirm(&rx_dir().join(n)) {
                errs.push(e);
            }
        }
        for (live, bak) in &self.exe_backups {
            if let Err(e) = put(bak, live) {
                errs.push(e);
            }
        }
        let sid = &self.state.sid;
        let wl_key = i18n::reg::for_user(HKCU_WINLOGON, sid);
        restore_if_changed(reg_get(&wl_key, "Shell"), &self.state.shell_val, &mut errs, || match &self.state.shell_val {
            Some((ty, data)) => reg_add_typed(&wl_key, "Shell", ty, data),
            None => clear_user_our_winlogon_shell(sid),
        });
        restore_if_changed(crate::task::task_xml("rs-overlay"), &self.state.task_xml, &mut errs, || match &self.state.task_xml {
            Some(xml) => crate::task::register_xml("rs-overlay", xml, Some(sid)),
            None => crate::task::stop_if_present("rs-overlay")
                .and_then(|()| crate::task::delete_if_present("rs-overlay")),
        });
        let run_key = i18n::reg::for_user(RUN_KEY, sid);
        restore_if_changed(reg_get(&run_key, "rs-overlay"), &self.state.run_val, &mut errs, || match &self.state.run_val {
            Some((ty, data)) => reg_add_typed(&run_key, "rs-overlay", ty, data),
            None => reg_del_val(&run_key, "rs-overlay"),
        });
        let switch_key = i18n::reg::for_user(RX_SWITCH, sid);
        restore_if_changed(reg_get(&switch_key, "ReplaceExplorer"), &self.state.replace_explorer, &mut errs, || match &self.state.replace_explorer {
            Some((ty, data)) => reg_add_typed(&switch_key, "ReplaceExplorer", ty, data),
            None => reg_del_val(&switch_key, "ReplaceExplorer"),
        });
        if auto_restart_written || self.reused {
            restore_if_changed(trim_read(AUTO_RESTART_SHELL.target), &self.state.auto_restart, &mut errs, || match self.state.auto_restart {
                Some(val) => trim_write(AUTO_RESTART_SHELL.target, val),
                None => remove_dword(AUTO_RESTART_SHELL.target),
            });
        }
        join_errors(errs)?;
        let mode = self.state.mode.ok_or_else(|| "no prior working WinRust shell registration to restore".to_string())?;
        let sh = rx_dir().join("rs-shell.exe");
        // Bring paused topbar (and its window) up BEFORE starting rs-shell --overlay, keeping Paused=1 intact.
        *topbar_prep = prepare_topbar_for_overlay(sid).map_err(|e| format!("topbar resume: {e}"))?;
        if user_disabled_blocks_shell_replace(matches!(*topbar_prep, TopbarPrepOutcome::RespectUserDisabled), mode == LaunchMode::DirectShell) {
            return Err(format!("topbar resume: {}", tr!("installer.topbar_task_disabled_by_user")));
        }
        if mode == LaunchMode::DirectShell {
            // `rs-shell.exe --overlay` exits immediately if HKCU\...\Winlogon\Shell already names rs-shell.exe.
            clear_user_our_winlogon_shell(sid)?;
            let dispatched = dispatch_overlay(&sh, false);
            let outcome = confirm_overlay_started(sid, &sh, mode, false, dispatched, 15)?;
            if outcome == StartupOutcome::Running {
                if let Some((ty, data)) = &self.state.shell_val {
                    reg_add_typed(&wl_key, "Shell", ty, data)?;
                }
                verify_active_shell(sid, &sh, mode)?;
            }
            return Ok(outcome);
        }
        verify_active_shell(sid, &sh, mode)?;
        let dispatched = dispatch_overlay(&sh, mode == LaunchMode::OverlayTask);
        confirm_overlay_started(sid, &sh, mode, true, dispatched, 15)
    }

    /// Retires the persisted upgrade backup safely via BOTH `RX_UPGRADE_PENDING = 2` and `upgrade-prev\retired`.
    /// Returns `Err` only if neither retirement marker could be persisted (so callers never report clean success
    /// while leaving an active stale backup behind).
    pub(super) fn clear_retry_state(&self) -> Result<RetryCleanup, String> {
        retire_upgrade_backup()
    }
}

/// Shared durable retirement for `upgrade-prev` used after installs, recovery, and overlay teardown.
pub(super) fn retire_upgrade_backup() -> Result<RetryCleanup, String> {
    let rx = rx_dir();
    let bdir = upgrade_backup_dir(&rx);
    let has_backup = bdir.exists();
    let retired_file = bdir.join(UPGRADE_RETIRED_FILE);
    let retired_file_exists = retired_file.is_file();
    let pending = PendingState::from_dword(trim_read(RX_UPGRADE_PENDING)?);
    clear_retry_state_with(
        has_backup,
        pending,
        retired_file_exists,
        || {
            reg_create_key(RX_STATE)?;
            trim_write(RX_UPGRADE_PENDING, UPGRADE_PENDING_RETIRED)
        },
        || fs::write(&retired_file, b"1").map_err(|e| format!("{}: {e}", retired_file.display())),
        || remove_upgrade_backup(&rx),
        || remove_dword(RX_UPGRADE_PENDING),
    )
}
