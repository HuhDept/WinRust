//! Install and uninstall orchestration for `rust-explorer` and `rs-shell`.
use super::*;

pub(crate) fn rx_install() -> Result<(), String> {
    RX_SELF_HANDLED.store(false, Relaxed);
    let replace_shell = rx_will_replace_shell(bar_dir().join("topbar.exe").is_file());
    // Honor a GPO-pinned shell: do not replace Explorer when an administrator has set a custom user interface.
    if replace_shell && winrust_common::policy::shell_is_gpo_managed(&winrust_common::policy::read_shell_policy()) {
        WARN.lock().unwrap().push(tr!("installer.the_shell_is_set_by_policy_gpo_replacing").into());
        return Ok(());
    }
    // An older installation may already have applied the tweaks without saving the originals.
    let has_snapshot = AUTO_RESTART_SHELL.load(trim_read)?.is_some();
    let setup_pending = trim_read(RX_SETUP_PENDING)? == Some(1);
    let retired_file_exists = upgrade_backup_dir(&rx_dir()).join(UPGRADE_RETIRED_FILE).is_file();
    let upgrade_pending_state = PendingState::from_dword(trim_read(RX_UPGRADE_PENDING)?)
        .with_retired_marker(retired_file_exists);
    let upgrade_pending = replace_shell && upgrade_pending_state == PendingState::Active;
    let first_shell_setup = replace_shell && (setup_pending || (!upgrade_pending && !rx_dir().join("rs-shell.exe").is_file() && !has_snapshot));
    let kind = if first_shell_setup { InstallKind::Fresh } else { InstallKind::Upgrade };
    let session_sid = init()?.sid.as_str();
    let saved_sid = winrust_common::reg::get_text(RX_STATE, RX_USER_SID);
    let sid = folder_backup::resolve_target_sid(saved_sid.as_deref(), &export_sids(), Some(session_sid))
        .ok_or_else(mismatched_exports_msg)?;
    let sid = sid.as_str();
    ensure_user_hive_loaded(sid)?;
    // Fail fast BEFORE staging binaries, touching pending markers, or stopping existing processes
    // when Explorer replacement is requested while the user explicitly disabled the `topbar` task.
    let want_shell = replace_shell && want_explorer_replacement(sid);
    if want_shell {
        match is_topbar_user_disabled(sid) {
            Ok(true) => {
                RX_SELF_HANDLED.store(true, Relaxed);
                // Fresh install: write nothing at all (no binaries, pending markers, or Winlogon\Shell).
                // Existing install / pending recovery: keep binaries untouched and restore usable Explorer fallback
                // (clears Winlogon\Shell, unblocks Start menu, writes Paused=1 without setting TaskDisabled).
                if kind == InstallKind::Upgrade || has_snapshot || setup_pending || upgrade_pending {
                    let _ = clear_user_our_winlogon_shell(sid);
                    ensure_explorer_fallback(sid, true);
                }
                return Err(tr!("installer.topbar_task_disabled_by_user_retry").into());
            }
            Ok(false) => {}
            Err(e) => {
                RX_SELF_HANDLED.store(true, Relaxed);
                return Err(format!("topbar resume: {e}"));
            }
        }
    }
    let need: &[&str] = if replace_shell { &["rust-explorer.exe", "rs-shell.exe"] } else { &["rust-explorer.exe"] };
    let prior = if replace_shell { Some(PriorShell::capture_or_reuse(sid, kind, upgrade_pending_state)?) } else { None };
    let mut stopped = false;
    let (mut touched_shell, mut auto_restart_written, mut service_trimmed) = (false, false, false);
    let mut topbar_prep = TopbarPrepOutcome::NotPaused;
    let mut topbar_prep_err: Option<String> = None;
    let r = with_payload(need, |d| {
        // an antivirus may delete a freshly unpacked exe: find out before the running copies are stopped
        for &n in need {
            staged(&d.join(n))?;
        }
        if replace_shell && kind == InstallKind::Upgrade && !upgrade_pending {
            reg_create_key(RX_STATE)?;
            trim_write(RX_UPGRADE_PENDING, UPGRADE_PENDING_ACTIVE)?;
        }
        if replace_shell {
            let _ = run("taskkill", &["/f", "/im", "rs-shell.exe"]);
        }
        let _ = run("taskkill", &["/f", "/im", "rust-explorer.exe"]); // an update: a running exe cannot be overwritten
        stopped = true;
        fs::create_dir_all(rx_dir()).map_err(|e| e.to_string())?;
        reg_create_key(RX_STATE)?;
        if first_shell_setup && !setup_pending {
            trim_write(RX_SETUP_PENDING, 1)?;
        }
        let (fm, sh) = (rx_dir().join("rust-explorer.exe"), rx_dir().join("rs-shell.exe"));
        put(&d.join("rust-explorer.exe"), &fm)?;
        if replace_shell {
            put(&d.join("rs-shell.exe"), &sh)?;
            verify_active_exe(&sh)?;
        }
        backup_folder_bindings(sid)?;
        // Save the baseline after staging the files, immediately before the first shell change.
        if replace_shell && first_shell_setup && !has_snapshot {
            AUTO_RESTART_SHELL.capture(trim_read, trim_write)?;
        }
        if !winrust_common::reg::set_text(RX_STATE, RX_USER_SID, sid) {
            return Err(trf!("installer.could_not_save_the_user_sid", RX_STATE = RX_STATE, RX_USER_SID = RX_USER_SID));
        }
        if replace_shell {
            touched_shell = true;
        }
        for k in RX_FOLDERS {
            let key = i18n::reg::for_user(k, sid);
            let c = format!(r"{key}\command");
            reg_add_str(&c, "", &format!("\"{}\" \"%1\"", fm.display()))?;
            reg_add_str(&c, "DelegateExecute", "")?;
        }
        // the bar's Start panel and the search list Start Menu shortcuts only: without one rust-explorer has no entry (and no icon) there
        soft(tr!("installer.start_menu_shortcut_rust_explorer_was_no"), shortcut(&start_lnk("Rust Explorer"), &fm, ""));
        if !replace_shell {
            return Ok(None);
        }
        // Phase 1: if topbar was paused by fallback, bring its process and window up BEFORE rs-shell --overlay
        // so bar_up() succeeds while TOPBAR_PAUSE_KEY (Paused=1, backups, IFEO mask) stays intact until both are healthy.
        match prepare_topbar_for_overlay(sid) {
            Ok(prep) => topbar_prep = prep,
            Err(e) => {
                topbar_prep_err = Some(e);
                return Ok(None);
            }
        }
        if user_disabled_blocks_shell_replace(matches!(topbar_prep, TopbarPrepOutcome::RespectUserDisabled), want_explorer_replacement(sid)) {
            topbar_prep_err = Some(tr!("installer.topbar_task_disabled_by_user_retry").into());
            return Ok(None);
        }
        let mode = prepare_shell_launch(sid, &sh, first_shell_setup)?;
        if mode != LaunchMode::DirectShell {
            verify_active_shell(sid, &sh, mode)?;
        }
        if first_shell_setup || has_snapshot {
            trim_write(AUTO_RESTART_SHELL.target, 0)?;
            auto_restart_written = true;
        } else {
            WARN.lock().unwrap().push(MISSING_AUTO_RESTART_BACKUP.get().into());
        }
        give_back_services();
        if first_shell_setup {
            apply_service_trim();
            service_trimmed = true;
        }
        let dispatched = launch_installed_overlay(&sh, mode == LaunchMode::OverlayTask);
        // For DirectShell, launch and confirm `--overlay` BEFORE writing Winlogon\Shell because
        // `rs-shell.exe --overlay` exits immediately when Winlogon\Shell already names rs-shell.exe.
        let startup = confirm_overlay_started(sid, &sh, mode, mode != LaunchMode::DirectShell, dispatched, 20)?;
        if should_commit_direct_shell(mode, startup) {
            commit_direct_shell(sid)?;
            verify_active_shell(sid, &sh, mode)?;
        }
        if should_cleanup_after_install(startup) && first_shell_setup {
            remove_dword(RX_SETUP_PENDING)?;
        }
        Ok(Some(startup))
    });
    if let Some(e) = topbar_prep_err {
        RX_SELF_HANDLED.store(true, Relaxed);
        let fb = fallback_after_topbar_resume_failure(sid, first_shell_setup, auto_restart_written, service_trimmed, has_snapshot);
        let tail = match fb {
            Ok(()) => tr!("installer.shell_config_restored").to_string(),
            Err(fe) => trf!("installer.shell_config_restore_failed", error = fe),
        };
        return Err(format!("topbar resume: {e} {tail}"));
    }
    match r {
        Ok(None) => Ok(()),
        Ok(Some(StartupOutcome::Running)) => {
            let prior = prior.expect("prior captured when replace_shell is true");
            let retire = prior.clear_retry_state();
            if let Err(e) = &retire {
                // Backup could not be durably retired: preserve TOPBAR_PAUSE_KEY and avoid outer uninstall of confirmed v2.
                RX_SELF_HANDLED.store(true, Relaxed);
                return Err(trf!("installer.upgrade_backup_retire_failed", error = e));
            }
            if let Ok(RetryCleanup::RetiredPendingSweep(e)) = retire {
                soft("upgrade backup", Err(e));
            }
            if let Err(e) = finalize_topbar_resume(sid, topbar_prep) {
                RX_SELF_HANDLED.store(true, Relaxed);
                let fb = fallback_after_topbar_resume_failure(sid, first_shell_setup, auto_restart_written, service_trimmed, has_snapshot);
                let tail = match fb {
                    Ok(()) => tr!("installer.shell_config_restored").to_string(),
                    Err(fe) => trf!("installer.shell_config_restore_failed", error = fe),
                };
                return Err(format!("topbar resume: {e} {tail}"));
            }
            Ok(())
        }
        Ok(Some(StartupOutcome::DelayedPending)) => {
            // Preserve pending markers, files, and upgrade backups; prevent outer install_plugin() from uninstalling.
            RX_SELF_HANDLED.store(true, Relaxed);
            ensure_explorer_fallback(sid, true);
            Err(if kind == InstallKind::Upgrade {
                tr!("installer.upgrade_start_delayed_pending").into()
            } else {
                tr!("installer.install_start_delayed_pending").into()
            })
        }
        Err(err) if replace_shell && should_recover(kind, touched_shell, stopped, rx_dir().join("rs-shell.exe").is_file(), has_snapshot) => {
            let prior = prior.expect("prior captured when replace_shell is true");
            RX_SELF_HANDLED.store(true, Relaxed);
            let plan = recovery_plan(kind, prior.has_prior_shell());
            let mut restore_prep = TopbarPrepOutcome::NotPaused;
            let rb = run_recovery(
                plan,
                || prior.restore(auto_restart_written, &mut restore_prep),
                || rollback_fresh(sid, first_shell_setup, auto_restart_written, service_trimmed, has_snapshot),
            );
            finalize_recovery(
                &rb,
                || match prior.clear_retry_state() {
                    Ok(RetryCleanup::Cleared) => {}
                    Ok(RetryCleanup::RetiredPendingSweep(e)) | Err(e) => soft("upgrade backup", Err(e)),
                },
                || ensure_explorer_fallback(sid, true),
            );
            if matches!(rb, Ok(RecoveryOutcome::PreviousShellRestored))
                && let Err(e) = finalize_topbar_resume(sid, restore_prep)
            {
                let fb = fallback_after_topbar_resume_failure(sid, first_shell_setup, auto_restart_written, service_trimmed, has_snapshot);
                let tail = match fb {
                    Ok(()) => tr!("installer.shell_config_restored").to_string(),
                    Err(fe) => trf!("installer.shell_config_restore_failed", error = fe),
                };
                return Err(format!("{err} topbar resume: {e} {tail}"));
            }
            match rb {
                Ok(RecoveryOutcome::PreviousShellRestored) => Err(format!("{err} {}", tr!("installer.upgrade_previous_shell_restored"))),
                Ok(RecoveryOutcome::PreviousShellDelayed) => Err(format!("{err} {}", tr!("installer.upgrade_previous_shell_delayed"))),
                Ok(RecoveryOutcome::ExplorerRestored) => Err(format!("{err} {}", tr!("installer.shell_config_restored"))),
                Ok(RecoveryOutcome::ExplorerRestoredAfterUpgradeFailure(up_err)) => Err(format!("{err} {}", trf!("installer.upgrade_previous_shell_restore_failed", error = up_err))),
                Err(re) => Err(format!("{err} {}", trf!("installer.shell_config_restore_failed", error = re))),
            }
        }
        Err(err) => {
            if matches!(topbar_prep, TopbarPrepOutcome::Ready(_)) {
                ensure_explorer_fallback(sid, true);
            }
            if let Some(prior) = prior && should_cleanup_on_unrecovered_error(prior.is_reused()) {
                match prior.clear_retry_state() {
                    Ok(RetryCleanup::Cleared) => {}
                    Ok(RetryCleanup::RetiredPendingSweep(e)) | Err(e) => soft("upgrade backup", Err(e)),
                }
            }
            Err(err)
        }
    }
}

fn want_explorer_replacement(sid: &str) -> bool {
    let gpo_managed = winrust_common::policy::shell_is_gpo_managed(&winrust_common::policy::read_shell_policy());
    let switch_key = i18n::reg::for_user(RX_SWITCH, sid);
    !gpo_managed
        && winrust_common::reg::get_dword(&switch_key, "ReplaceExplorer").unwrap_or(1) == 1
        && winrust_common::reg::get_dword(&switch_key, "NativeDesktop") != Some(1)
}

fn backup_folder_bindings(sid: &str) -> Result<(), String> {
    for (i, k) in RX_FOLDERS.iter().enumerate() {
        let bak = rx_folders_bak(i);
        let exists = bak.try_exists().map_err(|e| format!("{}: {e}", bak.display()))?;
        if exists || (folder_verb_exists(sid, k)? && !our_folder_binding(sid, k)?) {
            if !exists {
                export_folder_binding(&i18n::reg::for_user(k, sid), &bak)?;
            }
            let bytes = fs::read(&bak).map_err(|e| format!("{}: {e}", bak.display()))?;
            let verb = k.strip_prefix("HKCU\\").expect("per-user folder binding");
            folder_backup::retarget(&bytes, sid, verb).map_err(|e| format!("{}: {e}", bak.display()))?;
        }
    }
    Ok(())
}

fn prepare_shell_launch(sid: &str, sh: &Path, first_setup: bool) -> Result<LaunchMode, String> {
    let run_key = i18n::reg::for_user(RUN_KEY, sid);
    let switch_key = i18n::reg::for_user(RX_SWITCH, sid);
    if first_setup || winrust_common::reg::get_dword(&switch_key, "ReplaceExplorer").is_none() {
        reg_add_dword(&switch_key, "ReplaceExplorer", 1)?;
    }
    let gpo_managed = winrust_common::policy::shell_is_gpo_managed(&winrust_common::policy::read_shell_policy());
    let want_shell = !gpo_managed
        && winrust_common::reg::get_dword(&switch_key, "ReplaceExplorer") == Some(1)
        && winrust_common::reg::get_dword(&switch_key, "NativeDesktop") != Some(1);
    let j = rx_journal()?;
    let wl_key = i18n::reg::for_user(HKCU_WINLOGON, sid);
    if want_shell {
        // Temporarily clear our own prior Winlogon\Shell so launching `--overlay` works on upgrades too.
        clear_user_our_winlogon_shell(sid)?;
        let existing = i18n::reg::get_text(&wl_key, "Shell");
        let exists = i18n::reg::exists(&wl_key, Some("Shell"));
        if !(existing.is_none() && exists) && folder_backup::can_set_winlogon_shell(existing.as_deref(), &sh.to_string_lossy()) {
            return Ok(LaunchMode::DirectShell);
        }
    } else {
        clear_user_our_winlogon_shell(sid)?;
        j.give_back()?;
    }
    if (crate::task::Task { name: "rs-overlay", exe: sh, args: "--overlay", user: Some(sid), highest: false, when: crate::task::When::Logon }).register().is_ok() {
        soft("rs-overlay", reg_del_val(&run_key, "rs-overlay"));
        Ok(LaunchMode::OverlayTask)
    } else {
        WARN.lock().unwrap().push(tr!("installer.rs_overlay_task_was_not_created_it_start").into());
        reg_add_str(&run_key, "rs-overlay", &format!("\"{}\" --overlay", sh.display()))?;
        Ok(LaunchMode::OverlayRun)
    }
}

fn commit_direct_shell(sid: &str) -> Result<(), String> {
    let run_key = i18n::reg::for_user(RUN_KEY, sid);
    let wl_key = i18n::reg::for_user(HKCU_WINLOGON, sid);
    let j = rx_journal()?;
    let sh_path = expanded_shell_path(&rx_dir())?;
    // Record the pre-existing Winlogon\Shell value in the journal before overwriting it.
    j.set_reg(&wl_key, "Shell", "REG_SZ", &format!("\"{sh_path}\""))?;
    soft("rs-overlay", crate::task::delete_if_present("rs-overlay"));
    soft("rs-overlay", reg_del_val(&run_key, "rs-overlay"));
    Ok(())
}

fn launch_installed_overlay(sh: &Path, task_ok: bool) -> bool {
    let lnk = rx_lnk();
    let _ = fs::create_dir_all(lnk.parent().unwrap());
    soft(tr!("installer.overlay_is_not_running_now_it_starts_at"), shortcut(&lnk, sh, "--overlay"));
    dispatch_overlay(sh, task_ok)
}

pub(crate) fn rx_uninstall() -> Result<(), String> {
    let has_snapshot = AUTO_RESTART_SHELL.load(trim_read)?.is_some();
    if !has_snapshot && trim_read(RX_SETUP_PENDING)? == Some(1) && winrust_common::reg::get_text(RX_STATE, RX_USER_SID).is_none() {
        // The installer writes folder associations only after RX_USER_SID is saved.
        super::super::owned::remove(&rx_dir(), &tool_files("rust-explorer")?)?;
        return remove_dword(RX_SETUP_PENDING);
    }
    let shell_replaced = rx_shell_replaced();
    let has_journal = rx_journal_file().is_file();
    if should_skip_uninstall(has_snapshot, rx_dir().join("rust-explorer.exe").is_file(), has_journal) && !rx_leftovers() {
        return Ok(());
    }
    let service_restore = if shell_replaced { restore_service_trim() } else { Ok(()) };
    // Windows may restart its shell again; our hooks off; then the shell back, unelevated, only if none is running.
    // Defer errors until after stopping rs-shell and calling ensure_explorer_shell() so a failure never leaves the user without Explorer.
    let auto_restart_restore = if shell_replaced {
        AUTO_RESTART_SHELL.restore(trim_read, trim_write, remove_dword)
    } else {
        Ok(true)
    };
    if shell_replaced && matches!(auto_restart_restore, Ok(false)) && rx_dir().join("rs-shell.exe").is_file() {
        WARN.lock().unwrap().push(MISSING_AUTO_RESTART_BACKUP.get().into());
    }
    let saved_sid = winrust_common::reg::get_text(RX_STATE, RX_USER_SID);
    let exports = export_sids();
    let backup_probe: Result<bool, String> = (0..RX_FOLDERS.len()).try_fold(false, |acc, i| {
        let bak = rx_folders_bak(i);
        bak.try_exists().map(|e| acc | e).map_err(|e| format!("{}: {e}", bak.display()))
    });
    let session_sid = init().ok().map(|s| s.sid.as_str());
    let target_sid = folder_backup::resolve_target_sid(saved_sid.as_deref(), &exports, session_sid);
    // Stop the logon task first, then restore HKCU\...\Winlogon\Shell before launching Explorer so Explorer comes back as the shell, not a folder window.
    let (shell_restore, j) = if shell_replaced {
        if let Some(ref sid) = target_sid {
            let _ = ensure_user_hive_loaded(sid);
            clear_user_switches(sid);
        }
        let _ = crate::task::stop("rs-overlay");
        let _ = crate::task::delete("rs-overlay");
        let j = rx_journal();
        let journal_restore = match &j {
            Ok(j) => j.give_back(),
            Err(e) => Err(e.clone()),
        };
        let clear_restore = clear_all_our_winlogon_shells();
        let shell_restore = match (journal_restore, clear_restore) {
            (Ok(()), Ok(())) => Ok(()),
            (Err(e), Ok(())) | (Ok(()), Err(e)) => Err(e),
            (Err(e1), Err(e2)) => Err(format!("{e1}; {e2}")),
        };
        (shell_restore, j.ok())
    } else {
        (Ok(()), None)
    };
    let folder_restore = restore_folders(backup_probe, exports, target_sid.as_deref());
    if shell_replaced {
        let _ = run("taskkill", &["/f", "/im", "rs-shell.exe"]);
    }
    let _ = run("taskkill", &["/f", "/im", "rust-explorer.exe"]);
    if shell_replaced {
        winrust_common::settings::ensure_explorer_shell();
    }
    // Hand back the shell even on failure. Keep the executables, snapshots and journal for retry if any restore step failed.
    let mut restore_errs = Vec::new();
    for r in [auto_restart_restore.map(|_| ()), shell_restore, folder_restore, service_restore] {
        if let Err(e) = r {
            restore_errs.push(e);
        }
    }
    if !restore_errs.is_empty() {
        return Err(restore_errs.join("; "));
    }
    if shell_replaced {
        if let Some(sid) = session_sid.filter(|s| target_sid.as_deref() != Some(*s)) {
            clear_user_switches(sid);
        }
        let _ = fs::remove_file(rx_lnk());
    }
    let _ = fs::remove_file(start_lnk("Rust Explorer"));
    super::super::owned::remove(&rx_dir(), &tool_files("rust-explorer")?)?;
    if shell_replaced {
        remove_upgrade_backup(&rx_dir())?;
    }
    let remove_snapshot = reg_del_tree(RX_STATE);
    if has_snapshot || saved_sid.is_some() {
        remove_snapshot?;
    }
    if let Some(j) = j {
        j.finish_if(!rx_dir().join("rs-shell.exe").is_file());
    }
    Ok(())
}
