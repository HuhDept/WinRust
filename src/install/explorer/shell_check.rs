//! Post-install verification and rollback helpers for `rs-shell.exe` and `rs-overlay`.
use super::*;

pub(super) fn shell_issue_msg(issue: MissingShell, sh: &Path) -> String {
    let path = sh.display();
    match issue {
        MissingShell::Executable => trf!("installer.rs_shell_missing_after_install", path = path),
        MissingShell::DirectShellBinding => trf!("installer.winlogon_shell_missing_after_install", path = path),
        MissingShell::OverlayTask => trf!("installer.rs_overlay_missing_after_install", path = path),
        MissingShell::OverlayRun => trf!("installer.rs_overlay_run_missing_after_install", path = path),
    }
}

pub(super) fn verify_active_exe(sh: &Path) -> Result<(), String> {
    verify_shell_install(sh.is_file(), LaunchMode::DirectShell, true).map_err(|i| shell_issue_msg(i, sh))
}

pub(super) fn verify_active_shell(sid: &str, sh: &Path, mode: LaunchMode) -> Result<(), String> {
    let binding_ok = match mode {
        LaunchMode::DirectShell => our_winlogon_shell(sid),
        LaunchMode::OverlayTask => crate::task::launches("rs-overlay", sh),
        LaunchMode::OverlayRun => i18n::reg::get_text(&i18n::reg::for_user(RUN_KEY, sid), "rs-overlay")
            .is_some_and(|v| matches_overlay_run_value(&v, sh)),
    };
    verify_shell_install(sh.is_file(), mode, binding_ok).map_err(|i| shell_issue_msg(i, sh))
}

/// Restores the prior Windows shell, folder bindings, `AutoRestartShell`, and service settings after a failed install.
pub(super) fn rollback_failed_install(
    sid: &str,
    first_setup: bool,
    auto_restart_written: bool,
    service_trimmed: bool,
    has_snapshot: bool,
) -> Result<(), String> {
    let _ = crate::task::stop("rs-overlay");
    let _ = crate::task::delete("rs-overlay");
    let _ = reg_del_val(&i18n::reg::for_user(RUN_KEY, sid), "rs-overlay");
    let mut errs = Vec::new();
    let j = rx_journal();
    if let Err(e) = j.as_ref().map_err(Clone::clone).and_then(Journal::give_back) { errs.push(e); }
    if let Err(e) = clear_user_our_winlogon_shell(sid) { errs.push(e); }
    if let Err(e) = restore_folder_bindings(sid) { errs.push(e); }
    if auto_restart_written || first_setup {
        if let Err(e) = AUTO_RESTART_SHELL.restore(trim_read, trim_write, remove_dword) { errs.push(e); }
    }
    if service_trimmed {
        if let Err(e) = restore_service_trim() { errs.push(e); }
    }
    for n in ["rs-shell.exe", "rust-explorer.exe"] {
        let _ = run("taskkill", &["/f", "/im", n]);
    }
    winrust_common::settings::ensure_explorer_shell();
    if errs.is_empty() {
        let _ = fs::remove_file(rx_lnk());
        let _ = fs::remove_file(start_lnk("Rust Explorer"));
        if first_setup && !has_snapshot {
            let _ = remove_dword(RX_SETUP_PENDING);
            let _ = reg_del_tree(RX_STATE);
        }
        if let Ok(j) = j { j.finish_if(!rx_dir().join("rs-shell.exe").is_file()); }
        Ok(())
    } else {
        Err(errs.join("; "))
    }
}
