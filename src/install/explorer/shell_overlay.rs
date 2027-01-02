//! Full Explorer shell replacement for rust-explorer (used only when topbar is installed).
use super::*;

/// Whether rust-explorer currently has the full shell overlay installed.
pub(crate) fn rx_shell_replaced() -> bool {
    rx_dir().join("rs-shell.exe").is_file()
        || !matches!(AUTO_RESTART_SHELL.load(trim_read), Ok(None))
        || rx_journal_file().is_file()
}

/// Whether installing rust-explorer with the given topbar presence will replace Explorer as the Windows shell.
pub(crate) fn rx_will_replace_shell(topbar_present: bool) -> bool {
    topbar_present
}

/// Tears down the shell overlay while keeping rust-explorer.exe and its folder bindings intact.
/// Called when topbar is uninstalled while rust-explorer stays installed, so the native Windows taskbar comes back.
pub(crate) fn rx_disable_shell_overlay() -> Result<(), String> {
    if !rx_shell_replaced() {
        return Ok(());
    }
    let service_restore = restore_service_trim();
    let auto_restart_restore = AUTO_RESTART_SHELL.restore(trim_read, trim_write, remove_dword);
    if matches!(auto_restart_restore, Ok(false)) && rx_dir().join("rs-shell.exe").is_file() {
        WARN.lock().unwrap().push(MISSING_AUTO_RESTART_BACKUP.get().into());
    }
    let saved_sid = winrust_common::reg::get_text(RX_STATE, RX_USER_SID);
    let session_sid = init().ok().map(|s| s.sid.as_str());
    let target_sid = folder_backup::resolve_target_sid(saved_sid.as_deref(), &export_sids(), session_sid);
    if let Some(ref sid) = target_sid {
        let _ = ensure_user_hive_loaded(sid);
        clear_user_switches(sid);
    }
    if let Some(sid) = session_sid.filter(|s| target_sid.as_deref() != Some(*s)) {
        clear_user_switches(sid);
    }
    // Stop the logon task first, then restore HKCU\...\Winlogon\Shell before launching Explorer.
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
    let _ = run("taskkill", &["/f", "/im", "rs-shell.exe"]);
    // Stop rs-desktop (Progman) before starting Explorer so Explorer can reclaim GetShellWindow() (#5485).
    winrust_common::proc::kill_desktop(&rx_dir().join("rust-explorer.exe"));
    winrust_common::settings::ensure_explorer_shell();
    let mut errs = Vec::new();
    for r in [auto_restart_restore.map(|_| ()), shell_restore, service_restore] {
        if let Err(e) = r {
            errs.push(e);
        }
    }
    let _ = fs::remove_file(rx_dir().join("rs-shell.exe"));
    let _ = fs::remove_file(rx_lnk());
    let shell_gone = !rx_dir().join("rs-shell.exe").is_file();
    if errs.is_empty() && shell_gone {
        match retire_upgrade_backup() {
            Ok(RetryCleanup::Cleared) => {
                let _ = remove_dword(RX_SETUP_PENDING);
            }
            Ok(RetryCleanup::RetiredPendingSweep(e)) => {
                soft("upgrade backup", Err(e));
                let _ = remove_dword(RX_SETUP_PENDING);
            }
            Err(e) => errs.push(e),
        }
    }
    if let Ok(j) = &j {
        j.finish_if(errs.is_empty() && shell_gone);
    }
    if !errs.is_empty() {
        return Err(errs.join("; "));
    }
    Ok(())
}

/// Warning shown for rust-explorer when topbar is not installed or selected (folder-replacement-only mode).
pub(crate) fn rx_folder_only_warn() -> &'static str {
    tr!("installer.folder_only_warning")
}
