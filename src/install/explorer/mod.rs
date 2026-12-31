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
mod service_trim;
mod shell_opt_in;

pub(crate) use folder_bindings::rx_folders_bak;
use folder_bindings::{any_our_winlogon_shell, clear_all_our_winlogon_shells, clear_remaining_our_bindings, clear_user_our_winlogon_shell, clear_user_switches, ensure_user_hive_loaded, export_folder_binding, export_sids, folder_verb_exists, our_folder_binding, restore_folder_bindings, set_user_winlogon_shell};
use service_trim::{
    apply_service_trim, give_back_services, restore_service_trim, trim_read, trim_registry_error, trim_subkey,
    trim_write,
};
use shell_opt_in::{
    HKCU_WINLOGON, SHELL_FALLBACK_KEY, SHELL_FALLBACK_VAL, SKIP_EXPLORER_KEY, SKIP_EXPLORER_VAL,
    expanded_shell_path, should_apply_shell_opt_in, should_skip_uninstall,
};

pub(crate) fn rx_journal() -> Result<Journal, String> {
    Journal::open(RUST_EXPLORER, Vec::new)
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
            let _ = crate::task::Task { name: "rs-overlay", exe: &sh, args: "--overlay", user: Some(&sid), highest: false, when: crate::task::When::Logon }.register();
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

pub(crate) fn rx_install() -> Result<(), String> {
    // Honor a GPO-pinned shell: do not replace Explorer when an administrator has set a custom user interface.
    if winrust_common::policy::shell_is_gpo_managed(&winrust_common::policy::read_shell_policy()) {
        WARN.lock().unwrap().push(tr!("installer.the_shell_is_set_by_policy_gpo_replacing").into());
        return Ok(());
    }
    if !bar_dir().join("topbar.exe").is_file() {
        return Err(tr!("installer.install_topbar_first_without_it_there_wi").into());
    }
    // An older installation may already have applied the tweaks without saving the originals.
    let has_snapshot = AUTO_RESTART_SHELL.load(trim_read)?.is_some();
    let setup_pending = trim_read(RX_SETUP_PENDING)? == Some(1);
    let first_setup = setup_pending || (!rx_dir().join("rust-explorer.exe").is_file() && !has_snapshot);
    let session_sid = init()?.sid.as_str();
    let saved_sid = winrust_common::reg::get_text(RX_STATE, RX_USER_SID);
    let sid = folder_backup::resolve_target_sid(saved_sid.as_deref(), &export_sids(), Some(session_sid))
        .ok_or_else(mismatched_exports_msg)?;
    let sid = sid.as_str();
    ensure_user_hive_loaded(sid)?;
    let mut stopped = false;
    let r = with_payload(&["rust-explorer.exe", "rs-shell.exe"], |d| {
        // an antivirus may delete a freshly unpacked exe: find out before the running copies are stopped
        for n in ["rust-explorer.exe", "rs-shell.exe"] {
            staged(&d.join(n))?;
        }
        for n in ["rs-shell.exe", "rust-explorer.exe"] {
            let _ = run("taskkill", &["/f", "/im", n]); // an update: a running exe cannot be overwritten
        }
        stopped = true;
        fs::create_dir_all(rx_dir()).map_err(|e| e.to_string())?;
        if first_setup && !setup_pending {
            reg_create_key(RX_STATE)?;
            trim_write(RX_SETUP_PENDING, 1)?;
        }
        let (fm, sh) = (rx_dir().join("rust-explorer.exe"), rx_dir().join("rs-shell.exe"));
        put(&d.join("rust-explorer.exe"), &fm)?;
        put(&d.join("rs-shell.exe"), &sh)?;
        // folders and drives opened by other programs, the desktop, Win+R: rust-explorer. DelegateExecute is emptied on purpose:
        // while it is set, Windows ignores the command and uses Explorer's built-in handler.
        // Another file manager's verbs (Directory Opus, Total Commander) are exported first, once, and imported back on uninstall.
        for (i, k) in RX_FOLDERS.iter().enumerate() {
            let bak = rx_folders_bak(i);
            let exists = bak.try_exists().map_err(|e| format!("{}: {e}", bak.display()))?;
            if exists || (folder_verb_exists(sid, k)? && !our_folder_binding(sid, k)?) {
                if !exists {
                    export_folder_binding(&i18n::reg::for_user(k, sid), &bak)?;
                }
                // Check the same format and scope that uninstall requires before replacing a binding.
                let bytes = fs::read(&bak).map_err(|e| format!("{}: {e}", bak.display()))?;
                let verb = k.strip_prefix("HKCU\\").expect("per-user folder binding");
                folder_backup::retarget(&bytes, sid, verb).map_err(|e| format!("{}: {e}", bak.display()))?;
            }
        }
        // Save the baseline after staging the files, immediately before the first shell change.
        if first_setup && !has_snapshot {
            AUTO_RESTART_SHELL.capture(trim_read, trim_write)?;
        }
        if !winrust_common::reg::set_text(RX_STATE, RX_USER_SID, sid) {
            return Err(trf!("installer.could_not_save_the_user_sid", RX_STATE = RX_STATE, RX_USER_SID = RX_USER_SID));
        }
        for k in RX_FOLDERS {
            let key = i18n::reg::for_user(k, sid);
            let c = format!(r"{key}\command");
            reg_add_str(&c, "", &format!("\"{}\" \"%1\"", fm.display()))?;
            reg_add_str(&c, "DelegateExecute", "")?;
        }
        let run_key = i18n::reg::for_user(RUN_KEY, sid);
        let switch_key = i18n::reg::for_user(RX_SWITCH, sid);
        // on by default, but an update keeps the user's choice: turning it off in the gear menu must survive a reinstall
        if first_setup || winrust_common::reg::get_dword(&switch_key, "ReplaceExplorer").is_none() {
            reg_add_dword(&switch_key, "ReplaceExplorer", 1)?;
        }
        let gpo_managed = winrust_common::policy::shell_is_gpo_managed(&winrust_common::policy::read_shell_policy());
        let want_shell = !gpo_managed
            && winrust_common::reg::get_dword(&switch_key, "ReplaceExplorer") == Some(1)
            && winrust_common::reg::get_dword(&switch_key, "NativeDesktop") != Some(1);
        // Register per-user HKCU\...\Winlogon\Shell so Winlogon starts rs-shell directly without Explorer flashing on logon.
        // Never touch HKLM\...\Winlogon\Shell; use --overlay if GPO pins the shell, ReplaceExplorer is off, NativeDesktop is on, or another custom shell is set.
        let shell_set = if want_shell {
            set_user_winlogon_shell(sid, &sh)?
        } else {
            let _ = clear_user_our_winlogon_shell(sid);
            false
        };
        let task_ok = if shell_set {
            let _ = crate::task::delete("rs-overlay");
            let _ = reg_del_val(&run_key, "rs-overlay");
            false
        } else {
            let ok = crate::task::Task { name: "rs-overlay", exe: &sh, args: "--overlay", user: Some(sid), highest: false, when: crate::task::When::Logon }.register().is_ok();
            if ok {
                let _ = reg_del_val(&run_key, "rs-overlay");
            } else {
                WARN.lock().unwrap().push(tr!("installer.rs_overlay_task_was_not_created_it_start").into());
                reg_add_str(&run_key, "rs-overlay", &format!("\"{}\" --overlay", sh.display()))?;
            }
            ok
        };
        // Record per-user HKCU\...\Winlogon\Shell in Journal so uninstall restores the exact prior state.
        let j = rx_journal()?;
        if shell_set {
            let wl_key = i18n::reg::for_user(HKCU_WINLOGON, sid);
            let sh_path = expanded_shell_path(&rx_dir())?;
            j.set_reg(&wl_key, "Shell", "REG_SZ", &format!("\"{sh_path}\""))?;
        } else if !want_shell {
            j.give_back()?;
        }
        if first_setup || has_snapshot {
            trim_write(AUTO_RESTART_SHELL.target, 0)?;
        } else {
            WARN.lock().unwrap().push(MISSING_AUTO_RESTART_BACKUP.get().into());
        }
        give_back_services();
        if first_setup {
            apply_service_trim();
            remove_dword(RX_SETUP_PENDING)?;
        }
        // the bar's Start panel and the search list Start Menu shortcuts only: without one rust-explorer has no entry (and no icon) there
        soft(tr!("installer.start_menu_shortcut_rust_explorer_was_no"), shortcut(&start_lnk("Rust Explorer"), &fm, ""));
        // Start rs-shell --overlay for the current live session using the session user's normal token (next logon uses Winlogon\Shell);
        // `explorer.exe <shortcut>` is only the last-resort fallback.
        let lnk = rx_lnk();
        let _ = fs::create_dir_all(lnk.parent().unwrap());
        soft(tr!("installer.overlay_is_not_running_now_it_starts_at"), shortcut(&lnk, &sh, "--overlay"));
        if !(task_ok && crate::task::run("rs-overlay").is_ok())
            && !winrust_common::launch::session_user_args(&sh, &["--overlay"])
        {
            let _ = Command::new(winrust_common::launch::system_program("explorer.exe")).arg(&lnk).spawn();
        }
        Ok(())
    });
    // An update that failed after the overlay was stopped (the antivirus took the new rs-shell.exe, a registry write was
    // denied): start the installed one again instead of leaving the session without its desktop until the next sign-in.
    if r.is_err() && stopped && !first_setup && rx_dir().join("rs-shell.exe").is_file()
        && crate::task::run("rs-overlay").is_err()
        && !winrust_common::launch::session_user_args(&rx_dir().join("rs-shell.exe"), &["--overlay"])
    {
        let _ = Command::new(winrust_common::launch::system_program("explorer.exe")).arg(rx_lnk()).spawn();
    }
    r
}

pub(crate) fn rx_uninstall() -> Result<(), String> {
    let has_snapshot = AUTO_RESTART_SHELL.load(trim_read)?.is_some();
    if !has_snapshot && trim_read(RX_SETUP_PENDING)? == Some(1) {
        // The installer writes the shell associations only after it captures the baseline.
        super::owned::remove(&rx_dir(), &tool_files("rust-explorer")?)?;
        return remove_dword(RX_SETUP_PENDING);
    }
    let has_journal = program_data().join("plugin-launcher").join(format!("journal-{RUST_EXPLORER}.txt")).is_file();
    if should_skip_uninstall(has_snapshot, rx_dir().join("rust-explorer.exe").is_file(), has_journal) && !rx_leftovers() {
        return Ok(());
    }
    let service_restore = restore_service_trim();
    // Windows may restart its shell again; our hooks off; then the shell back, unelevated, only if none is running.
    // Defer errors until after stopping rs-shell and calling ensure_explorer_shell() so a failure never leaves the user without Explorer.
    let auto_restart_restore = AUTO_RESTART_SHELL.restore(trim_read, trim_write, remove_dword);
    if matches!(auto_restart_restore, Ok(false)) && rx_dir().join("rust-explorer.exe").is_file() {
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
    if let Some(ref sid) = target_sid {
        let _ = ensure_user_hive_loaded(sid);
        clear_user_switches(sid);
    }
    // Stop the logon task first, then restore HKCU\...\Winlogon\Shell before launching Explorer so Explorer comes back as the shell, not a folder window.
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
    let mut skip_sids = exports;
    let folder_restore = match backup_probe {
        Err(e) => Err(e),
        Ok(has_backup) if target_sid.is_none() && skip_sids.is_empty() && has_backup => {
            // Unparseable or legacy HKCU backups exist without a known user SID; keep bindings and backups intact.
            Err(init().err().unwrap_or_else(mismatched_exports_msg))
        }
        Ok(_) => {
            let mut errs = Vec::new();
            if let Some(sid) = target_sid.as_deref() {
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
            if errs.is_empty() { Ok(()) } else { Err(errs.join("; ")) }
        }
    };
    for n in ["rs-shell.exe", "rust-explorer.exe"] {
        let _ = run("taskkill", &["/f", "/im", n]);
    }
    winrust_common::settings::ensure_explorer_shell();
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
    if let Some(sid) = session_sid.filter(|s| target_sid.as_deref() != Some(*s)) {
        clear_user_switches(sid);
    }
    let _ = fs::remove_file(rx_lnk());
    let _ = fs::remove_file(start_lnk("Rust Explorer"));
    // The directory can predate setup. Keep the snapshot for retry if an owned file is busy.
    super::owned::remove(&rx_dir(), &tool_files("rust-explorer")?)?;
    let remove_snapshot = reg_del_tree(RX_STATE);
    if has_snapshot || saved_sid.is_some() {
        remove_snapshot?;
    }
    if let Ok(j) = j {
        j.finish_if(!rx_dir().join("rs-shell.exe").is_file());
    }
    Ok(())
}
