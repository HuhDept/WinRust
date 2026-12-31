use super::*;

/// In our Program Files folder (admin-only): a .reg a user could plant would be imported by the elevated uninstall.
pub(crate) fn rx_folders_bak(i: usize) -> PathBuf {
    rx_dir().join(format!("folders-{i}.reg"))
}

fn folder_subkey(sid: &str, verb: &str) -> String {
    format!(r"{sid}\{}", verb.strip_prefix("HKCU\\").expect("per-user folder binding"))
}

pub(super) fn folder_verb_exists(sid: &str, verb: &str) -> Result<bool, String> {
    use windows_sys::Win32::System::Registry::HKEY_USERS;
    let subkey = folder_subkey(sid, verb);
    let mut handle = null_mut();
    let code = unsafe { RegOpenKeyExW(HKEY_USERS, wide(&subkey).as_ptr(), 0, KEY_QUERY_VALUE, &mut handle) };
    match code {
        ERROR_SUCCESS => {
            unsafe { RegCloseKey(handle) };
            Ok(true)
        }
        ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => Ok(false),
        _ => Err(format!(r"HKU\{subkey}: {}", std::io::Error::from_raw_os_error(code as i32))),
    }
}

fn folder_string(subkey: &str, name: &str) -> Result<folder_backup::RegistryString, String> {
    use folder_backup::RegistryString;
    use windows_sys::Win32::System::Registry::{HKEY_USERS, RRF_RT_REG_SZ};

    let value_name = wide(name);
    // Read the whole value, up to the Windows process command-line limit (including NUL).
    let mut data = vec![0u16; 32_767];
    let mut bytes = (data.len() * size_of::<u16>()) as u32;
    let code = unsafe {
        RegGetValueW(HKEY_USERS, wide(subkey).as_ptr(), value_name.as_ptr(), RRF_RT_REG_SZ, null_mut(),
            data.as_mut_ptr().cast(), &mut bytes)
    };
    let key = format!(r"HKU\{subkey}");
    let label = if name.is_empty() { "(Default)" } else { name };
    match code {
        ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => return Ok(RegistryString::Absent),
        ERROR_UNSUPPORTED_TYPE => return Ok(RegistryString::OtherType),
        ERROR_SUCCESS => {}
        _ => return Err(trim_registry_error(&key, label, code)),
    }
    let count = bytes as usize / size_of::<u16>();
    if !bytes.is_multiple_of(size_of::<u16>() as u32) || count == 0 || count > data.len() || data[count - 1] != 0 {
        return Err(trim_registry_error(&key, label, ERROR_INVALID_DATA));
    }
    String::from_utf16(&data[..count - 1]).map(RegistryString::Text).map_err(|e| format!(r"{key}\{label}: {e}"))
}

pub(super) fn our_folder_binding(sid: &str, verb: &str) -> Result<bool, String> {
    use folder_backup::RegistryString;
    let subkey = format!(r"{}\command", folder_subkey(sid, verb));
    let RegistryString::Text(command) = folder_string(&subkey, "")? else { return Ok(false) };
    let executable = rx_dir().join("rust-explorer.exe");
    if !folder_backup::uses_executable(&command, &executable.to_string_lossy()) {
        return Ok(false);
    }
    Ok(folder_string(&subkey, "DelegateExecute")?.allows_direct_command())
}

fn clear_folder_binding(sid: &str, verb: &str) -> Result<(), String> {
    if !folder_verb_exists(sid, verb)? {
        return Ok(());
    }
    let key = i18n::reg::for_user(verb, sid);
    reg_del_tree(&key)?;
    if folder_verb_exists(sid, verb)? {
        return Err(trf!("installer.could_not_remove_the_current_binding", key = key));
    }
    Ok(())
}

fn staged_folder_backup(backup: &Path) -> Result<PathBuf, String> {
    let timestamp = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH)
        .map_err(|e| e.to_string())?.as_nanos();
    Ok(backup.with_extension(format!("stage-{}-{timestamp}.reg", std::process::id())))
}

pub(super) fn export_folder_binding(verb: &str, backup: &Path) -> Result<(), String> {
    let staging = staged_folder_backup(backup)?;
    let result = (|| {
        run("reg", &["export", verb, &staging.display().to_string(), "/y"])?;
        fs::OpenOptions::new().write(true).open(&staging)
            .and_then(|file| file.sync_all()).map_err(|e| e.to_string())?;
        // Publish a complete export and never overwrite the first copy.
        match fs::hard_link(&staging, backup) {
            Ok(()) => Ok(()),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => Ok(()),
            Err(e) => Err(e.to_string()),
        }
    })();
    let _ = fs::remove_file(&staging);
    result.map_err(|e| format!("{}: {e}", backup.display()))
}

fn restore_folder_binding(sid: &str, verb: &str, backup: &Path) -> Result<(), String> {
    let source = match fs::read(backup) {
        Ok(source) => source,
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => {
            // Older installs had no export when the verb originally did not exist.
            // With no snapshot, only remove a binding that still points to our executable.
            return if our_folder_binding(sid, verb)? { clear_folder_binding(sid, verb) } else { Ok(()) };
        }
        Err(e) => return Err(format!("{}: {e}", backup.display())),
    };
    let staging = staged_folder_backup(backup)?;
    let result = folder_backup::restore_export(
        &source,
        sid,
        verb.strip_prefix("HKCU\\").expect("per-user folder binding"),
        |data| {
            let mut f = fs::OpenOptions::new().write(true).create_new(true).open(&staging).map_err(|e| e.to_string())?;
            f.write_all(&data).map_err(|e| e.to_string())
        },
        || clear_folder_binding(sid, verb),
        |()| {
            run("reg", &["import", &staging.display().to_string()])?;
            if !folder_verb_exists(sid, verb)? {
                return Err(trf!("installer.binding_missing_after_import", verb = verb));
            }
            Ok(())
        },
    );
    let _ = fs::remove_file(&staging);
    result.map_err(|e| format!("{}: {e}", backup.display()))
}

pub(super) fn export_sids() -> Vec<String> {
    RX_FOLDERS.iter().enumerate().filter_map(|(i, k)| {
        let bytes = fs::read(rx_folders_bak(i)).ok()?;
        let verb = k.strip_prefix("HKCU\\")?;
        folder_backup::export_sid(&bytes, verb)
    }).collect()
}

pub(super) fn clear_user_switches(sid: &str) {
    let run_key = i18n::reg::for_user(RUN_KEY, sid);
    let _ = reg_del_val(&run_key, "rs-overlay");
    // Only undo the installer-owned switch. NativeDesktop is a user preference that must survive a reinstall.
    let _ = winrust_common::reg::delete_value(&i18n::reg::for_user(RX_SWITCH, sid), "ReplaceExplorer");
}

const USER_WINLOGON_KEY: &str = r"HKCU\Software\Microsoft\Windows NT\CurrentVersion\Winlogon";

pub(super) fn our_winlogon_shell(sid: &str) -> bool {
    let key = i18n::reg::for_user(USER_WINLOGON_KEY, sid);
    let exe = rx_dir().join("rs-shell.exe").to_string_lossy().into_owned();
    i18n::reg::get_text(&key, "Shell").is_some_and(|v| folder_backup::is_our_shell_value(&v, &exe))
}

/// Registers per-user `HKU\<sid>\...\Winlogon\Shell` to `exe` unless another custom shell is already configured.
/// Returns `Ok(true)` when registered, or `Ok(false)` when an existing third-party shell was preserved.
pub(super) fn set_user_winlogon_shell(sid: &str, exe: &Path) -> Result<bool, String> {
    let key = i18n::reg::for_user(USER_WINLOGON_KEY, sid);
    let exe_str = exe.to_string_lossy();
    let existing = i18n::reg::get_text(&key, "Shell");
    if existing.is_none() && i18n::reg::exists(&key, Some("Shell")) {
        return Ok(false);
    }
    if !folder_backup::can_set_winlogon_shell(existing.as_deref(), &exe_str) {
        return Ok(false);
    }
    let quoted = format!("\"{exe_str}\"");
    reg_add_str(&key, "Shell", &quoted)?;
    Ok(true)
}

/// Removes `HKU\<sid>\...\Winlogon\Shell` for a single user if it still points to our `rs-shell.exe`.
pub(super) fn clear_user_our_winlogon_shell(sid: &str) -> Result<(), String> {
    if our_winlogon_shell(sid) {
        let key = i18n::reg::for_user(USER_WINLOGON_KEY, sid);
        reg_del_val(&key, "Shell")?;
    }
    Ok(())
}

/// Removes `HKU\<sid>\...\Winlogon\Shell` for every loaded user hive where it points to our `rs-shell.exe`.
/// Another program's custom shell is left untouched.
pub(super) fn clear_all_our_winlogon_shells() -> Result<(), String> {
    let mut errors = Vec::new();
    for sid in winrust_common::reg::subkeys("HKU") {
        if !winrust_common::reg::valid_sid(&sid) || matches!(sid.as_str(), "S-1-5-18" | "S-1-5-19" | "S-1-5-20") {
            continue;
        }
        if our_winlogon_shell(&sid) {
            let key = i18n::reg::for_user(USER_WINLOGON_KEY, &sid);
            if let Err(e) = reg_del_val(&key, "Shell") {
                errors.push(e);
            }
        }
    }
    if errors.is_empty() { Ok(()) } else { Err(errors.join("; ")) }
}

pub(super) fn any_our_winlogon_shell() -> bool {
    winrust_common::reg::subkeys("HKU").into_iter().any(|sid| {
        winrust_common::reg::valid_sid(&sid)
            && !matches!(sid.as_str(), "S-1-5-18" | "S-1-5-19" | "S-1-5-20")
            && our_winlogon_shell(&sid)
    })
}

pub(super) fn ensure_user_hive_loaded(sid: &str) -> Result<(), String> {
    use windows_sys::Win32::System::Registry::HKEY_USERS;
    let mut handle = null_mut();
    let code = unsafe { RegOpenKeyExW(HKEY_USERS, wide(sid).as_ptr(), 0, KEY_QUERY_VALUE, &mut handle) };
    match code {
        ERROR_SUCCESS => {
            unsafe { RegCloseKey(handle) };
            Ok(())
        }
        ERROR_FILE_NOT_FOUND | ERROR_PATH_NOT_FOUND => Err(trf!("installer.hku_user_hive_is_not_loaded_sign_in_as_t", sid = sid)),
        _ => Err(trim_registry_error(&format!(r"HKU\{sid}"), "(key)", code)),
    }
}

pub(super) fn restore_folder_bindings(sid: &str) -> Result<(), String> {
    ensure_user_hive_loaded(sid)?;
    let errors: Vec<_> = RX_FOLDERS.iter().enumerate()
        .filter_map(|(i, verb)| restore_folder_binding(sid, verb, &rx_folders_bak(i)).err()).collect();
    if errors.is_empty() { Ok(()) } else { Err(errors.join("; ")) }
}

pub(super) fn clear_remaining_our_bindings(skip_sids: &[String]) -> Result<(), String> {
    let mut errors = Vec::new();
    for sid in winrust_common::reg::subkeys("HKU") {
        if !winrust_common::reg::valid_sid(&sid)
            || matches!(sid.as_str(), "S-1-5-18" | "S-1-5-19" | "S-1-5-20")
            || skip_sids.iter().any(|s| s.eq_ignore_ascii_case(&sid))
        {
            continue;
        }
        for verb in RX_FOLDERS {
            match our_folder_binding(&sid, verb) {
                Ok(true) => {
                    if let Err(e) = clear_folder_binding(&sid, verb) {
                        errors.push(e);
                    }
                }
                Ok(false) => {}
                Err(e) => WARN.lock().unwrap().push(e),
            }
        }
    }
    if errors.is_empty() { Ok(()) } else { Err(errors.join("; ")) }
}
