//! rust-explorer: the file manager that replaces Explorer as folder handler and (with rs-shell) as the shell.
use crate::*;
use windows_sys::Win32::System::Registry::{
    HKEY_LOCAL_MACHINE, KEY_QUERY_VALUE, KEY_SET_VALUE, REG_DWORD, RRF_RT_REG_DWORD,
    RegCloseKey, RegDeleteValueW, RegFlushKey, RegGetValueW, RegOpenKeyExW, RegSetValueExW,
};

mod dword_snapshot;
mod guests;
mod service_control;
mod service_state;
use dword_snapshot::{Dword, backup_and_set, restore, restore_once};
use service_control::{change_start, current_state, ensure_state, is_stopped};

pub(crate) fn rx_dir() -> PathBuf {
    program_files().join("rust-explorer")
}

// ---------- rust-explorer: file manager + Explorer replacement ----------
//
// Install: our files in Program Files, folders / drives opened from any program go to rust-explorer (HKCU class verbs of the
// installing user), and per-user HKCU\...\Winlogon\Shell launches rs-shell directly at sign-in (falling back to --overlay when
// another custom shell or NativeDesktop/ReplaceExplorer=0 compatibility mode is active). AutoRestartShell is set to 0.
// Uninstall puts everything back and starts Explorer again. rs-shell itself hands the session back to Explorer if topbar dies.
pub(crate) const RX_STATE: &str = r"HKLM\SOFTWARE\plugin-launcher\rust-explorer";
const RX_USER_SID: &str = "UserSid";
pub(crate) const WINLOGON_KEY: &str = r"HKLM\SOFTWARE\Microsoft\Windows NT\CurrentVersion\Winlogon";
const RX_SETUP_PENDING: Dword<'static> = (RX_STATE, "SetupPending");
const RX_UPGRADE_PENDING: Dword<'static> = (RX_STATE, "UpgradePending");
static RX_SELF_HANDLED: AtomicBool = AtomicBool::new(false);

pub(crate) fn take_rx_self_handled() -> bool {
    RX_SELF_HANDLED.swap(false, Relaxed)
}
const AUTO_RESTART_SHELL: dword_snapshot::OptionalDwordBackup<'static> = dword_snapshot::OptionalDwordBackup {
    target: (WINLOGON_KEY, "AutoRestartShell"),
    saved: (RX_STATE, "AutoRestartShell"),
    absent: (RX_STATE, "AutoRestartShellAbsent"),
};
const MISSING_AUTO_RESTART_BACKUP: Tr = Tr(
    "нет копии AutoRestartShell: значение оставлено как есть",
    "no AutoRestartShell backup: the value was left in place",
    "AutoRestartShell のバックアップがないため、現在の値を維持しました",
    "não há backup de AutoRestartShell; o valor atual foi mantido",
    "未备份 AutoRestartShell；已保留当前值",
);
pub(crate) const RX_SWITCH: &str = r"HKCU\Software\rs-shell";
pub(crate) const RX_FOLDERS: [&str; 3] = [r"HKCU\Software\Classes\Directory\shell\open", r"HKCU\Software\Classes\Folder\shell\open", r"HKCU\Software\Classes\Drive\shell\open"];

mod folder_backup;
mod folder_bindings;
mod lifecycle;
mod service_trim;
mod shell_check;
mod shell_opt_in;
mod shell_overlay;
mod shell_overlay_verify;
mod shell_verify;
mod topbar_pause;
mod upgrade_backup;

pub(crate) use folder_bindings::rx_folders_bak;
pub(crate) use lifecycle::{rx_install, rx_uninstall};
pub(crate) use shell_overlay::{
    native_tray_visible, rx_folder_only_warn, rx_shell_replaced, rx_stop_shell_overlay,
    rx_will_replace_shell, show_native_tray_and_announce,
};
pub(crate) use shell_overlay_verify::{
    is_tray_on_screen, resolve_restore_outcome, should_remove_overlay_files, verify_native_shell_recovery,
};
pub(crate) use topbar_pause::clear_topbar_pause_state;
use topbar_pause::{TopbarPrepOutcome, finalize_topbar_resume, is_topbar_user_disabled, pause_topbar_and_restore_explorer, prepare_topbar_for_overlay};
use shell_verify::fallback_state::{
    FallbackReadiness, TopbarResumePlan, matches_topbar_process, merged_shell_mask,
    should_pause_topbar, should_restore_ifeo_bit, should_save_run_backup, topbar_task_query_plan,
    unpaused_topbar_is_user_disabled, user_disabled_blocks_shell_replace, wait_for_topbar_healthy,
};
use shell_check::{
    confirm_overlay_started, dispatch_overlay, ensure_explorer_fallback,
    fallback_after_topbar_resume_failure, kill_and_confirm, restore_folders, rollback_fresh,
    shell_issue_msg, verify_active_exe, verify_active_shell, verify_overlay_task,
};
use folder_bindings::{any_our_winlogon_shell, clear_all_our_winlogon_shells, clear_remaining_our_bindings, clear_user_our_winlogon_shell, clear_user_switches, ensure_user_hive_loaded, export_folder_binding, export_sids, folder_verb_exists, our_folder_binding, our_winlogon_shell, restore_folder_bindings};
use service_trim::{
    apply_service_trim, give_back_services, restore_service_trim, trim_read, trim_registry_error, trim_subkey,
    trim_write,
};
use shell_opt_in::{
    HKCU_WINLOGON, SHELL_FALLBACK_KEY, SHELL_FALLBACK_VAL, SKIP_EXPLORER_KEY, SKIP_EXPLORER_VAL,
    expanded_shell_path, should_apply_shell_opt_in, should_skip_uninstall,
};
pub(crate) use shell_verify::should_skip_outer_rollback;
use shell_verify::{
    InstallKind, LaunchMode, MissingShell, OverlayProcess, RecoveryOutcome, StartupOutcome,
    finalize_recovery, join_errors, matches_overlay_process, matches_overlay_run_value,
    recovery_plan, run_recovery, should_commit_direct_shell, should_recover,
    verify_shell_install, wait_for_overlay_start,
};
use upgrade_backup::{PriorShell, retire_upgrade_backup};
use shell_verify::upgrade_state::{
    BackupAction, PendingState, PersistedUpgrade, RetryCleanup, UPGRADE_PENDING_ACTIVE,
    UPGRADE_PENDING_RETIRED, UPGRADE_RETIRED_FILE, UPGRADE_STATE_FILE, backup_action,
    clear_retry_state_with, complete_partial_backup, load_upgrade_backup, remove_upgrade_backup,
    save_upgrade_backup, should_cleanup_after_install, should_cleanup_on_unrecovered_error,
    upgrade_backup_dir,
};

pub(crate) fn rx_journal() -> Result<Journal, String> {
    Journal::open(RUST_EXPLORER, Vec::new)
}

fn rx_journal_file() -> PathBuf {
    program_files().join(r"WinRust\journal").join(format!("{RUST_EXPLORER}.txt"))
}

fn fallback_key_for_session() -> String {
    match init() {
        Ok(s) => i18n::reg::for_user(SHELL_FALLBACK_KEY, &s.sid),
        Err(_) => SHELL_FALLBACK_KEY.to_string(),
    }
}

/// Opt-in advanced setting: skip launching Windows Explorer at logon via `HKCU\...\Winlogon\Shell`. Off by default,
/// and treated as off if `rs-shell`'s crash-loop fallback disarmed the shell for this user.
pub(crate) fn skip_explorer_shell() -> bool {
    if i18n::reg::get_dword(SKIP_EXPLORER_KEY, SKIP_EXPLORER_VAL) != Some(1) {
        return false;
    }
    i18n::reg::get_dword(&fallback_key_for_session(), SHELL_FALLBACK_VAL) != Some(1)
}

/// Toggles the opt-in `HKCU\...\Winlogon\Shell` setting. When `rust-explorer` is already installed, applies or reverts
/// it immediately through `Journal` (honoring GPO) and switches between direct Winlogon shell and `rs-overlay` task.
pub(crate) fn set_skip_explorer_shell(on: bool) -> Result<(), String> {
    let session_sid = init()?.sid.as_str();
    let gpo_managed = winrust_common::policy::shell_is_gpo_managed(&winrust_common::policy::read_shell_policy());
    if on && gpo_managed {
        return Err(tr!("installer.the_shell_is_set_by_policy_gpo_winlogon").into());
    }
    let fb_key = i18n::reg::for_user(SHELL_FALLBACK_KEY, session_sid);
    if on {
        let _ = reg_del_val(&fb_key, SHELL_FALLBACK_VAL);
    }
    let sh = rx_dir().join("rs-shell.exe");
    if sh.is_file() {
        let saved_sid = winrust_common::reg::get_text(RX_STATE, RX_USER_SID);
        let sid = folder_backup::resolve_target_sid(saved_sid.as_deref(), &export_sids(), Some(session_sid))
            .ok_or_else(mismatched_exports_msg)?;
        ensure_user_hive_loaded(&sid)?;
        let j = rx_journal()?;
        let run_key = i18n::reg::for_user(RUN_KEY, &sid);
        if should_apply_shell_opt_in(on, gpo_managed) {
            let wl_key = i18n::reg::for_user(HKCU_WINLOGON, &sid);
            let sh_path = expanded_shell_path(&rx_dir())?;
            j.set_reg(&wl_key, "Shell", "REG_SZ", &sh_path)?;
            // Do not let the overlay logon task race Winlogon's direct rs-shell launch for the supervisor mutex.
            let _ = crate::task::delete("rs-overlay");
            let _ = reg_del_val(&run_key, "rs-overlay");
        } else {
            j.give_back()?;
            crate::task::Task { name: "rs-overlay", exe: &sh, args: "--overlay", user: Some(&sid), highest: false, when: crate::task::When::Logon }.register()?;
            verify_shell_install(sh.is_file(), LaunchMode::OverlayTask, verify_overlay_task(&sid, &sh))
                .map_err(|issue| shell_issue_msg(issue, &sh))?;
        }
    }
    reg_add_dword(SKIP_EXPLORER_KEY, SKIP_EXPLORER_VAL, u32::from(on))?;
    log(&format!("rust-explorer: {SKIP_EXPLORER_VAL}={}", on as u8));
    Ok(())
}

pub(crate) fn rx_lnk() -> PathBuf {
    program_data().join(r"plugin-launcher\rs-overlay.lnk")
}

fn remove_dword((key, name): Dword<'_>) -> Result<(), String> {
    let subkey = trim_subkey(key);
    let value_name = wide(name);
    let mut handle = null_mut();
    let code = unsafe { RegOpenKeyExW(HKEY_LOCAL_MACHINE, subkey.as_ptr(), 0, KEY_SET_VALUE, &mut handle) };
    match code {
        ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => return Ok(()),
        ERROR_SUCCESS => {}
        _ => return Err(trim_registry_error(key, name, code)),
    }
    let code = unsafe { RegDeleteValueW(handle, value_name.as_ptr()) };
    unsafe { RegCloseKey(handle) };
    if !matches!(code, ERROR_SUCCESS | ERROR_FILE_NOT_FOUND) {
        return Err(trim_registry_error(key, name, code));
    }
    if trim_read((key, name))?.is_some() {
        return Err(trf!("installer.could_not_verify_the_deletion_of", key = key, name = name));
    }
    Ok(())
}

pub(crate) fn rx_installed() -> bool {
    // An interrupted or damaged installation can still have registry changes to undo.
    rx_dir().join("rust-explorer.exe").is_file()
        || !matches!(AUTO_RESTART_SHELL.load(trim_read), Ok(None))
}

pub(crate) fn rx_leftovers() -> bool {
    tool_files("rust-explorer").is_ok_and(|f| !f.is_empty())
        || rx_lnk().is_file()
        || start_lnk("Rust Explorer").is_file()
        || crate::task::launches("rs-overlay", &rx_dir().join("rs-shell.exe"))
        || i18n::reg::exists(RX_STATE, None)
        || any_our_winlogon_shell()
        || upgrade_backup_dir(&rx_dir()).is_dir()
        || (0..RX_FOLDERS.len()).any(|i| rx_folders_bak(i).is_file())
}

/// Installed programs that stop working once Explorer is replaced, as a note for the question before the install.
/// Per-user installs are looked up in every signed-in user's hive: the elevated account may be another one.
pub(crate) fn rx_guests_note() -> Option<String> {
    use i18n::reg::{get_text, subkeys};
    let list = r"Microsoft\Windows\CurrentVersion\Uninstall";
    let mut roots = vec![format!(r"HKLM\SOFTWARE\{list}"), format!(r"HKLM\SOFTWARE\WOW6432Node\{list}")];
    roots.extend(subkeys("HKU").iter().map(|user| format!(r"HKU\{user}\Software\{list}")));
    guests::note(roots.iter().flat_map(|r| subkeys(r).into_iter().filter_map(move |k| get_text(&format!(r"{r}\{k}"), "DisplayName"))))
}

fn mismatched_exports_msg() -> String {
    tr!("installer.folder_backup_exports_belong_to_differen").into()
}
