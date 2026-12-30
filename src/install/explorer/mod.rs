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
// installing user), rs-shell --overlay starts at sign-in and, with the ReplaceExplorer switch, ends the shell Explorer once topbar
// and the rust-explorer desktop are on screen. AutoRestartShell is set to 0 so Windows does not bring Explorer back.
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
mod shell_overlay;

pub(crate) use folder_bindings::rx_folders_bak;
pub(crate) use shell_overlay::{rx_disable_shell_overlay, rx_folder_only_warn, rx_shell_replaced, rx_will_replace_shell};
use folder_bindings::{any_our_winlogon_shell, clear_all_our_winlogon_shells, clear_remaining_our_bindings, clear_user_switches, ensure_user_hive_loaded, export_folder_binding, export_sids, folder_verb_exists, our_folder_binding, restore_folder_bindings};
use service_trim::{
    apply_service_trim, give_back_services, restore_service_trim, trim_read, trim_registry_error, trim_subkey,
    trim_write,
};
use shell_overlay::install_shell_overlay;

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
        return Err(tf!("{key}: не удалось подтвердить удаление {name}", "{key}: could not verify the deletion of {name}", ar: "{key}: تعذر التحقق من حذف {name}", es: "{key}: no se pudo comprobar la eliminación de {name}", de: "{key}: Löschen von {name} konnte nicht überprüft werden", fr: "{key} : impossible de vérifier la suppression de {name}", tr: "{key}: silme işlemi doğrulanamadı {name}", tw: "{key}：無法驗證 {name} 的刪除結果", uk: "{key}: не вдалося підтвердити видалення {name}", pl: "{key}: nie udało się potwierdzić usunięcia {name}"));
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
    t!("копии привязок папок относятся к разным учётным записям", "folder backup exports belong to different user accounts", ar: "تنتمي ملفات تصدير النسخ الاحتياطية للمجلدات إلى حسابات مستخدمين مختلفة", ja: "フォルダー関連付けのバックアップが異なるアカウントに属しています", pt: "os backups de associação de pastas pertencem a contas diferentes", zh: "文件夹关联备份属于不同的用户帐户", es: "las copias de asociaciones de carpetas pertenecen a distintas cuentas de usuario", de: "Ordnerzuordnungs-Sicherungen gehören zu verschiedenen Benutzerkonten", fr: "les sauvegardes d’associations de dossiers appartiennent à des comptes différents", tr: "klasör bağlama yedekleri farklı kullanıcı hesaplarına ait", tw: "資料夾關聯備份屬於不同的使用者帳戶", uk: "резервні копії прив’язок тек належать різним обліковим записам", cs: "zálohy přiřazení složek patří různým uživatelským účtům", ko: "폴더 연결 백업이 서로 다른 사용자 계정에 속해 있습니다", pl: "kopie zapasowe folderów należą do różnych kont użytkowników").into()
}

pub(crate) fn rx_install() -> Result<(), String> {
    let replace_shell = rx_will_replace_shell(bar_dir().join("topbar.exe").is_file());
    // Honor a GPO-pinned shell: do not replace Explorer as the shell when an administrator has set a custom UI.
    if replace_shell && winrust_common::policy::shell_is_gpo_managed(&winrust_common::policy::read_shell_policy()) {
        WARN.lock().unwrap().push(t!(
            "оболочка задана политикой (GPO): замена Explorer пропущена",
            "the shell is set by policy (GPO): replacing Explorer was skipped", ar: "الصدفة مضبوطة بالنهج (GPO): تم تخطي استبدال مستكشف الملفات", ja: "シェルはポリシー (GPO) で設定されています: Explorer の置き換えをスキップしました", pt: "o shell é definido por política (GPO): a substituição do Explorer foi ignorada", zh: "shell 由策略 (GPO) 设置：已跳过替换 Explorer", es: "el shell está definido por una política (GPO): se omitió la sustitución del Explorador", de: "die Shell ist durch eine Richtlinie (GPO) festgelegt: das Ersetzen des Explorers wurde übersprungen", fr: "l’interpréteur est défini par une stratégie (GPO) : le remplacement de l’Explorateur a été ignoré", tr: "kabuk bir ilke (GPO) tarafından ayarlanmış: Explorer'ın değiştirilmesi atlandı", tw: "殼層由原則 (GPO) 設定：已跳過取代檔案總管", uk: "оболонку задано політикою (GPO): заміну Провідника пропущено", pl: "powłokę określają zasady (GPO): pominięto zastąpienie Eksploratora"
        ).into());
        return Ok(());
    }
    // An older installation may already have applied the tweaks without saving the originals.
    let has_snapshot = AUTO_RESTART_SHELL.load(trim_read)?.is_some();
    let setup_pending = trim_read(RX_SETUP_PENDING)? == Some(1);
    let first_shell_setup = replace_shell && (setup_pending || (!rx_dir().join("rs-shell.exe").is_file() && !has_snapshot));
    let session_sid = init()?.sid.as_str();
    let saved_sid = winrust_common::reg::get_text(RX_STATE, RX_USER_SID);
    let sid = folder_backup::resolve_target_sid(saved_sid.as_deref(), &export_sids(), Some(session_sid))
        .ok_or_else(mismatched_exports_msg)?;
    let sid = sid.as_str();
    ensure_user_hive_loaded(sid)?;
    let need: &[&str] = if replace_shell { &["rust-explorer.exe", "rs-shell.exe"] } else { &["rust-explorer.exe"] };
    let mut stopped = false;
    let r = with_payload(need, |d| {
        // an antivirus may delete a freshly unpacked exe: find out before the running copies are stopped
        for &n in need {
            staged(&d.join(n))?;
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
        }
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
        if !winrust_common::reg::set_text(RX_STATE, RX_USER_SID, sid) {
            return Err(tf!(r"{RX_STATE}\{RX_USER_SID}: не удалось сохранить SID пользователя", r"{RX_STATE}\{RX_USER_SID}: could not save the user SID", ar: "{RX_STATE}\\{RX_USER_SID}: تعذر حفظ SID للمستخدم", ja: r"{RX_STATE}\{RX_USER_SID}: ユーザー SID を保存できませんでした", pt: r"{RX_STATE}\{RX_USER_SID}: não foi possível salvar o SID do usuário", zh: r"{RX_STATE}\{RX_USER_SID}：无法保存用户 SID", es: r"{RX_STATE}\{RX_USER_SID}: no se pudo guardar el SID del usuario", de: r"{RX_STATE}\{RX_USER_SID}: Benutzer-SID konnte nicht gespeichert werden", fr: "{RX_STATE}\\{RX_USER_SID}\u{00a0}: impossible d’enregistrer le SID utilisateur", tr: r"{RX_STATE}\{RX_USER_SID}: kullanıcı SID değeri kaydedilemedi", tw: r"{RX_STATE}\{RX_USER_SID}：無法儲存使用者 SID", uk: r"{RX_STATE}\{RX_USER_SID}: не вдалося зберегти SID користувача", cs: r"{RX_STATE}\{RX_USER_SID}: nepodařilo se uložit SID uživatele", ko: r"{RX_STATE}\{RX_USER_SID}: 사용자 SID를 저장하지 못했습니다", pl: r"{RX_STATE}\{RX_USER_SID}: nie udało się zapisać SID użytkownika"));
        }
        for k in RX_FOLDERS {
            let key = i18n::reg::for_user(k, sid);
            let c = format!(r"{key}\command");
            reg_add_str(&c, "", &format!("\"{}\" \"%1\"", fm.display()))?;
            reg_add_str(&c, "DelegateExecute", "")?;
        }
        // the bar's Start panel and the search list Start Menu shortcuts only: without one rust-explorer has no entry (and no icon) there
        soft(t!("ярлык «Rust Explorer» в меню Пуск не создан", "Start menu shortcut 'Rust Explorer' was not created", ar: "لم يُنشأ اختصار قائمة ابدأ 'Rust Explorer'", ja: "スタート メニューのショートカット「Rust Explorer」を作成できませんでした", pt: "O atalho 'Rust Explorer' do menu Iniciar não foi criado", zh: "开始菜单快捷方式「Rust Explorer」未创建", es: "no se creó el acceso directo «Rust Explorer» del menú Inicio", de: "Die Startmenü-Verknüpfung „Rust Explorer“ wurde nicht erstellt", fr: "le raccourci « Rust Explorer » du menu Démarrer n’a pas été créé", tr: "Başlat menüsünde 'Rust Explorer' oluşturamadım", tw: "未建立「開始」功能表捷徑「Rust Explorer」", uk: "ярлик «Rust Explorer» у меню «Пуск» не створено", pl: "nie utworzono skrótu „Rust Explorer” w menu Start"), shortcut(&start_lnk("Rust Explorer"), &fm, ""));
        if replace_shell {
            install_shell_overlay(sid, &sh, first_shell_setup, has_snapshot)?;
        }
        Ok(())
    });
    // An update that failed after the overlay was stopped (the antivirus took the new rs-shell.exe, a registry write was
    // denied): start the installed one again instead of leaving the session without its desktop until the next sign-in.
    if r.is_err() && stopped && replace_shell && !first_shell_setup && rx_dir().join("rs-shell.exe").is_file() && crate::task::run("rs-overlay").is_err() {
        let _ = Command::new(winrust_common::launch::system_program("explorer.exe")).arg(rx_lnk()).spawn();
    }
    r
}

pub(crate) fn rx_uninstall() -> Result<(), String> {
    let has_snapshot = AUTO_RESTART_SHELL.load(trim_read)?.is_some();
    if !has_snapshot && trim_read(RX_SETUP_PENDING)? == Some(1) && winrust_common::reg::get_text(RX_STATE, RX_USER_SID).is_none() {
        // The installer writes folder associations only after RX_USER_SID is saved.
        super::owned::remove(&rx_dir(), &tool_files("rust-explorer")?)?;
        return remove_dword(RX_SETUP_PENDING);
    }
    if !has_snapshot && !rx_dir().join("rust-explorer.exe").is_file() && !rx_leftovers() {
        return Ok(());
    }
    let shell_replaced = rx_shell_replaced();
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
    let shell_restore = if shell_replaced {
        if let Some(ref sid) = target_sid {
            clear_user_switches(sid);
        }
        let _ = crate::task::stop("rs-overlay");
        let _ = crate::task::delete("rs-overlay");
        clear_all_our_winlogon_shells()
    } else {
        Ok(())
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
    if shell_replaced {
        let _ = run("taskkill", &["/f", "/im", "rs-shell.exe"]);
    }
    let _ = run("taskkill", &["/f", "/im", "rust-explorer.exe"]);
    if shell_replaced {
        winrust_common::settings::ensure_explorer_shell();
    }
    // Hand back the shell even on failure. Keep the executables and snapshots for retry if any restore step failed.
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
    // The directory can predate setup. Keep the snapshot for retry if an owned file is busy.
    super::owned::remove(&rx_dir(), &tool_files("rust-explorer")?)?;
    let remove_snapshot = reg_del_tree(RX_STATE);
    if has_snapshot || saved_sid.is_some() {
        remove_snapshot?;
    }
    Ok(())
}
