//! Post-install verification, overlay startup confirmation, and rollback helpers for `rs-shell.exe` and `rs-overlay`.
use super::*;

pub(super) fn shell_issue_msg(issue: MissingShell, sh: &Path) -> String {
    let path = sh.display();
    match issue {
        MissingShell::Executable => trf!("installer.rs_shell_missing_after_install", path = path),
        MissingShell::DirectShellBinding => trf!("installer.winlogon_shell_missing_after_install", path = path),
        MissingShell::OverlayTask => trf!("installer.rs_overlay_missing_after_install", path = path),
        MissingShell::OverlayRun => trf!("installer.rs_overlay_run_missing_after_install", path = path),
        MissingShell::OverlayStart => trf!("installer.overlay_start_failed", path = path),
    }
}

pub(super) fn verify_overlay_task(sid: &str, sh: &Path) -> bool {
    crate::task::verify_logon_task("rs-overlay", sh, "--overlay", sid, |raw, want_sid| {
        raw.eq_ignore_ascii_case(want_sid) || name_sid(raw).is_some_and(|s| s.eq_ignore_ascii_case(want_sid))
    })
}

pub(super) fn verify_active_exe(sh: &Path) -> Result<(), String> {
    verify_shell_install(sh.is_file(), LaunchMode::DirectShell, true).map_err(|i| shell_issue_msg(i, sh))
}

pub(super) fn verify_active_shell_kind(sid: &str, sh: &Path, mode: LaunchMode) -> Result<(), MissingShell> {
    let binding_ok = match mode {
        LaunchMode::DirectShell => our_winlogon_shell(sid),
        LaunchMode::OverlayTask => verify_overlay_task(sid, sh),
        LaunchMode::OverlayRun => i18n::reg::get_text(&i18n::reg::for_user(RUN_KEY, sid), "rs-overlay")
            .is_some_and(|v| matches_overlay_run_value(&v, sh)),
    };
    verify_shell_install(sh.is_file(), mode, binding_ok)
}

pub(super) fn verify_active_shell(sid: &str, sh: &Path, mode: LaunchMode) -> Result<(), String> {
    verify_active_shell_kind(sid, sh, mode).map_err(|i| shell_issue_msg(i, sh))
}

pub(super) fn overlay_process_running(sid: &str, sh: &Path) -> bool {
    let target_session = current_session_id();
    winrust_common::proc::pids("rs-shell.exe").into_iter().any(|pid| {
        let exe = winrust_common::proc::exe_path(pid);
        let cmd = winrust_common::proc::cmdline(pid);
        let sess = process_session_id(pid);
        let user = process_sid(pid);
        matches_overlay_process(
            OverlayProcess {
                exe_path: exe.as_deref(),
                cmdline: cmd.as_deref(),
                session_id: sess,
                user_sid: user.as_deref(),
            },
            sh,
            target_session,
            sid,
            winrust_common::proc::split_exe,
        )
    })
}

pub(super) fn dispatch_overlay(sh: &Path, task_ok: bool) -> bool {
    if task_ok && crate::task::run("rs-overlay").is_ok() {
        return true;
    }
    if winrust_common::launch::session_user_args(sh, &["--overlay"]) {
        return true;
    }
    Command::new(winrust_common::launch::system_program("explorer.exe")).arg(rx_lnk()).spawn().is_ok()
}

pub(super) fn confirm_overlay_started(
    sid: &str,
    sh: &Path,
    mode: LaunchMode,
    binding_written: bool,
    launch_dispatched: bool,
    max_polls: usize,
) -> Result<StartupOutcome, String> {
    let outcome = wait_for_overlay_start(
        launch_dispatched,
        max_polls,
        6,
        || overlay_process_running(sid, sh),
        || if binding_written {
            verify_active_shell_kind(sid, sh, mode)
        } else {
            verify_shell_install(sh.is_file(), mode, true)
        },
        || std::thread::sleep(std::time::Duration::from_millis(150)),
    ).map_err(|i| shell_issue_msg(i, sh))?;
    if outcome == StartupOutcome::DelayedPending {
        WARN.lock().unwrap().push(trf!("installer.overlay_start_delayed", path = sh.display()));
    }
    Ok(outcome)
}

pub(super) fn ensure_explorer_fallback(sid: &str, restore_auto_restart: bool) {
    pause_topbar_and_restore_explorer(sid, restore_auto_restart);
}

/// Falls back cleanly to native Windows Explorer when `topbar` fails to resume after `rs-shell` started.
/// On upgrades, preserves `rx_dir` files and the `AutoRestartShell` snapshot so future retries keep working.
pub(super) fn fallback_after_topbar_resume_failure(
    sid: &str,
    first_setup: bool,
    auto_restart_written: bool,
    service_trimmed: bool,
    has_snapshot: bool,
) -> Result<(), String> {
    if first_setup {
        return rollback_fresh(sid, first_setup, auto_restart_written, service_trimmed, has_snapshot);
    }
    let mut errs = Vec::new();
    let push = |errs: &mut Vec<String>, r: Result<(), String>| {
        if let Err(e) = r {
            errs.push(e);
        }
    };
    push(&mut errs, crate::task::stop_if_present("rs-overlay"));
    push(&mut errs, crate::task::delete_if_present("rs-overlay"));
    push(&mut errs, reg_del_val(&i18n::reg::for_user(RUN_KEY, sid), "rs-overlay"));
    push(&mut errs, rx_journal().and_then(|j| j.give_back()));
    push(&mut errs, clear_user_our_winlogon_shell(sid));
    push(&mut errs, restore_folder_bindings(sid));
    for n in ["rs-shell.exe", "rust-explorer.exe"] {
        push(&mut errs, kill_and_confirm(&rx_dir().join(n)));
    }
    ensure_explorer_fallback(sid, true);
    join_errors(errs)
}

pub(super) fn remove_file_if_present(path: &Path) -> Result<(), String> {
    match fs::remove_file(path) {
        Ok(()) => Ok(()),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Ok(()),
        Err(e) => Err(format!("{}: {e}", path.display())),
    }
}

pub(super) fn kill_and_confirm(path: &Path) -> Result<(), String> {
    let Some(name) = path.file_name().map(|n| n.to_string_lossy().into_owned()) else {
        return Ok(());
    };
    let want = path.to_string_lossy();
    let matching = || -> Vec<u32> {
        winrust_common::proc::pids(&name)
            .into_iter()
            .filter(|&pid| winrust_common::proc::exe_path(pid).is_some_and(|p| p.eq_ignore_ascii_case(&want)))
            .collect()
    };
    let mut live = matching();
    if live.is_empty() {
        return Ok(());
    }
    for &pid in &live {
        winrust_common::proc::kill(pid);
    }
    for _ in 0..10 {
        std::thread::sleep(std::time::Duration::from_millis(50));
        live = matching();
        if live.is_empty() {
            return Ok(());
        }
    }
    Err(format!("{}: process still running (pid {:?})", path.display(), live))
}

/// Full rollback to stock Windows Explorer for failed fresh installs (or failed upgrade recovery fallback).
/// Never silently discards cleanup failures or removes retry state when any step fails.
pub(super) fn rollback_fresh(
    sid: &str,
    first_setup: bool,
    auto_restart_written: bool,
    service_trimmed: bool,
    has_snapshot: bool,
) -> Result<(), String> {
    let mut errs = Vec::new();
    let push = |errs: &mut Vec<String>, r: Result<(), String>| {
        if let Err(e) = r {
            errs.push(e);
        }
    };
    push(&mut errs, crate::task::stop_if_present("rs-overlay"));
    push(&mut errs, crate::task::delete_if_present("rs-overlay"));
    push(&mut errs, reg_del_val(&i18n::reg::for_user(RUN_KEY, sid), "rs-overlay"));
    let j = rx_journal();
    push(&mut errs, j.as_ref().map_err(Clone::clone).and_then(Journal::give_back));
    push(&mut errs, clear_user_our_winlogon_shell(sid));
    push(&mut errs, restore_folder_bindings(sid));
    if auto_restart_written || first_setup {
        push(&mut errs, AUTO_RESTART_SHELL.restore(trim_read, trim_write, remove_dword).map(|_| ()));
    }
    if service_trimmed {
        push(&mut errs, restore_service_trim());
    }
    for n in ["rs-shell.exe", "rust-explorer.exe"] {
        push(&mut errs, kill_and_confirm(&rx_dir().join(n)));
    }
    // On upgrade fallback to Explorer, restore AutoRestartShell while keeping the backup snapshot for future update/uninstall.
    ensure_explorer_fallback(sid, !first_setup);
    if !errs.is_empty() {
        return join_errors(errs);
    }
    push(&mut errs, remove_file_if_present(&rx_lnk()));
    push(&mut errs, remove_file_if_present(&start_lnk("Rust Explorer")));
    if first_setup && !has_snapshot {
        push(&mut errs, remove_dword(RX_SETUP_PENDING));
        push(&mut errs, reg_del_tree(RX_STATE));
    }
    if let Ok(j) = j {
        push(&mut errs, j.finish_checked(!rx_dir().join("rs-shell.exe").is_file()));
    }
    join_errors(errs)
}

pub(super) fn restore_folders(backup_probe: Result<bool, String>, mut skip_sids: Vec<String>, target_sid: Option<&str>) -> Result<(), String> {
    match backup_probe {
        Err(e) => Err(e),
        Ok(has_backup) if target_sid.is_none() && skip_sids.is_empty() && has_backup => {
            // Unparseable or legacy HKCU backups exist without a known user SID; keep bindings and backups intact.
            Err(init().err().unwrap_or_else(mismatched_exports_msg))
        }
        Ok(_) => {
            let mut errs = Vec::new();
            if let Some(sid) = target_sid {
                skip_sids.push(sid.to_string());
                if let Err(e) = restore_folder_bindings(sid) {
                    errs.push(e);
                }
            } else if !skip_sids.is_empty() {
                errs.push(mismatched_exports_msg());
            }
            if let Err(e) = clear_remaining_our_bindings(&skip_sids) {
                errs.push(e);
            }
            join_errors(errs)
        }
    }
}
