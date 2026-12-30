//! Optional full Explorer shell overlay for rust-explorer (used only when topbar is installed).
use super::*;

/// Whether rust-explorer currently has the full shell overlay installed (rs-shell.exe or AutoRestartShell snapshot).
pub(crate) fn rx_shell_replaced() -> bool {
    rx_dir().join("rs-shell.exe").is_file()
        || !matches!(AUTO_RESTART_SHELL.load(trim_read), Ok(None))
}

/// Whether installing rust-explorer with the given topbar presence will replace Explorer as the Windows shell.
pub(crate) fn rx_will_replace_shell(topbar_present: bool) -> bool {
    topbar_present
}

pub(super) fn install_shell_overlay(sid: &str, sh: &Path, first_shell_setup: bool, has_snapshot: bool) -> Result<(), String> {
    if first_shell_setup && !has_snapshot {
        AUTO_RESTART_SHELL.capture(trim_read, trim_write)?;
    }
    // A logon task starts the overlay right at sign-in; Explorer runs the Run key only after its own startup delay (~20 s of
    // plain Windows on screen). Limited run level: the shell side must never run elevated. Fallback: the Run key.
    let run_key = i18n::reg::for_user(RUN_KEY, sid);
    let switch_key = i18n::reg::for_user(RX_SWITCH, sid);
    let task_ok = crate::task::Task { name: "rs-overlay", exe: sh, args: "--overlay", user: Some(sid), highest: false, when: crate::task::When::Logon }.register().is_ok();
    if task_ok {
        let _ = reg_del_val(&run_key, "rs-overlay");
    } else {
        WARN.lock().unwrap().push(t!("задача rs-overlay не создана: запуск через Run, с задержкой Windows", "rs-overlay task was not created: it starts via Run, with a Windows startup delay", ar: "لم تُنشأ مهمة rs-overlay: فهي تبدأ عبر Run، مع تأخير بدء تشغيل Windows", ja: "rs-overlay タスクを作成できませんでした: Windows の起動遅延付きで Run 経由で起動します", pt: "a tarefa rs-overlay não foi criada: ela inicia pelo Run, com o atraso de inicialização do Windows", zh: "rs-overlay 计划任务未创建：它将通过 Run 启动，会有 Windows 启动延迟", es: "no se creó la tarea rs-overlay: se inicia mediante Run, con el retraso de inicio de Windows", de: "Aufgabe rs-overlay wurde nicht erstellt: Sie startet über Run, mit Windows-Startverzögerung", fr: "la tâche rs-overlay n’a pas été créée\u{00a0}: elle démarre via Run, avec un délai au démarrage de Windows", tr: "rs-overlay görevi oluşturulmadı: Bu görev, “Çalıştır” üzerinden başlatılıyor ve Windows’un açılışında bir gecikme yaşanıyor", tw: "未建立 rs-overlay 排程工作：它將透過 Run 機碼啟動，並會有 Windows 啟動延遲", uk: "завдання rs-overlay не створено: запуск через Run, із затримкою Windows", pl: "nie utworzono zadania rs-overlay: uruchamia się przez Run, z opóźnieniem startowym Windows").into());
        reg_add_str(&run_key, "rs-overlay", &format!("\"{}\" --overlay", sh.display()))?;
    }
    // on by default, but an update keeps the user's choice: turning it off in the gear menu must survive a reinstall
    if first_shell_setup || winrust_common::reg::get_dword(&switch_key, "ReplaceExplorer").is_none() {
        reg_add_dword(&switch_key, "ReplaceExplorer", 1)?;
    }
    if first_shell_setup || has_snapshot {
        trim_write(AUTO_RESTART_SHELL.target, 0)?;
    } else {
        WARN.lock().unwrap().push(MISSING_AUTO_RESTART_BACKUP.get().into());
    }
    give_back_services();
    if first_shell_setup {
        apply_service_trim();
        remove_dword(RX_SETUP_PENDING)?;
    }
    // Start it now, with the user's normal token. The logon task does exactly that (the user's limited token, --overlay);
    // `explorer.exe <shortcut>` is only the fallback: with Explorer not the shell it shows "File system error
    // (-2147219195)" instead of opening the shortcut.
    let lnk = rx_lnk();
    let _ = fs::create_dir_all(lnk.parent().unwrap());
    soft(t!("overlay не запущен сейчас: он стартует при следующем входе", "overlay is not running now: it starts at the next logon", ar: "التراكب لا يعمل الآن: سيبدأ عند تسجيل الدخول التالي", ja: "オーバーレイは現在動作していません: 次回のログオン時に起動します", pt: "o overlay não está em execução agora: ele inicia no próximo logon", zh: "rs-overlay 当前未运行：它会在下次登录时启动", es: "el overlay no está en marcha ahora: se iniciará en el próximo inicio de sesión", de: "overlay läuft derzeit nicht: Es startet bei der nächsten Anmeldung", fr: "la surcouche n’est pas active pour le moment\u{00a0}: elle démarrera à la prochaine ouverture de session", tr: "Arayüz şuan çalışmıyor:bir sonraki açışında belki gözükür", tw: "overlay 目前未執行：它將在下次登入時啟動", uk: "overlay зараз не запущено: він стартує під час наступного входу", pl: "nakładka teraz nie działa: uruchomi się przy następnym logowaniu"), shortcut(&lnk, sh, "--overlay"));
    if !(task_ok && crate::task::run("rs-overlay").is_ok()) {
        let _ = Command::new(winrust_common::launch::system_program("explorer.exe")).arg(&lnk).spawn();
    }
    Ok(())
}

/// Tears down the shell overlay while keeping rust-explorer.exe and its folder bindings intact.
/// Called when topbar is uninstalled while rust-explorer stays installed, so the native Windows taskbar comes back.
pub(crate) fn rx_disable_shell_overlay() -> Result<(), String> {
    if !rx_shell_replaced() {
        return Ok(());
    }
    let service_restore = restore_service_trim();
    let restore_res = AUTO_RESTART_SHELL.restore(trim_read, trim_write, remove_dword);
    if matches!(restore_res, Ok(false)) && rx_dir().join("rs-shell.exe").is_file() {
        WARN.lock().unwrap().push(MISSING_AUTO_RESTART_BACKUP.get().into());
    }
    let saved_sid = winrust_common::reg::get_text(RX_STATE, RX_USER_SID);
    let session_sid = init().ok().map(|s| s.sid.as_str());
    let target_sid = folder_backup::resolve_target_sid(saved_sid.as_deref(), &export_sids(), session_sid);
    if let Some(ref sid) = target_sid {
        clear_user_switches(sid);
    }
    if let Some(sid) = session_sid.filter(|s| target_sid.as_deref() != Some(*s)) {
        clear_user_switches(sid);
    }
    let _ = crate::task::delete("rs-overlay");
    let _ = run("taskkill", &["/f", "/im", "rs-shell.exe"]);
    let _ = fs::remove_file(rx_dir().join("rs-shell.exe"));
    let _ = fs::remove_file(rx_lnk());
    winrust_common::settings::ensure_explorer_shell();
    restore_res?;
    service_restore
}

/// Warning shown for rust-explorer when topbar is not installed or selected (folder-replacement-only mode).
pub(crate) fn rx_folder_only_warn() -> &'static str {
    t!(
        "Папки и диски будут открываться в rust-explorer вместо Проводника (через реестр). Панель задач и рабочий стол Windows не меняются. Удаление плагина вернёт привязки.",
        "Folders and drives will open in rust-explorer instead of Explorer (via the registry). The Windows taskbar and desktop stay untouched. Uninstalling the plugin restores the bindings.",
        ar: "ستُفتح المجلدات ومحركات الأقراص في rust-explorer بدلًا من Explorer (عبر السجل). سيبقى شريط المهام وسطح المكتب في Windows كما هما. إلغاء التثبيت يعيد الربط.",
        ja: "フォルダーとドライブはエクスプローラーの代わりに rust-explorer で開きます (レジストリ経由)。Windows のタスクバーとデスクトップは変更されません。アンインストールすると元に戻ります。",
        pt: "Pastas e unidades abrirão no rust-explorer em vez do Explorer (pelo registro). A barra de tarefas e a área de trabalho do Windows não mudam. Desinstalar restaura tudo.",
        zh: "文件夹和驱动器将改由 rust-explorer 打开（通过注册表）。Windows 任务栏和桌面保持不变。卸载插件即可恢复原关联。",
        es: "Las carpetas y unidades se abrirán en rust-explorer en lugar del Explorador (mediante el registro). La barra de tareas y el escritorio de Windows no cambian. Desinstalar restaura las asociaciones.",
        de: "Ordner und Laufwerke öffnen sich über die Registrierung in rust-explorer statt im Explorer. Taskleiste und Desktop von Windows bleiben unverändert. Deinstallieren stellt alles wieder her.",
        fr: "Les dossiers et lecteurs s’ouvriront dans rust-explorer au lieu de l’Explorateur (via le registre). La barre des tâches et le bureau Windows restent inchangés. La désinstallation restaure tout.",
        tr: "Klasörler ve sürücüler Explorer yerine rust-explorer ile açılır (kayıt defteri üzerinden). Windows görev çubuğu ve masaüstü değişmez. Kaldırma işlemi her şeyi geri getirir.",
        tw: "資料夾與磁碟機將改由 rust-explorer 開啟（透過登錄）。Windows 工作列與桌面保持不變。解除安裝即可還原關聯。",
        uk: "Теки й диски відкриватимуться в rust-explorer замість Провідника (через реєстр). Панель завдань і робочий стіл Windows не змінюються. Видалення поверне прив'язки.",
        ko: "폴더와 드라이브가 탐색기 대신 rust-explorer에서 열립니다(레지스트리 사용). Windows 작업 표시줄과 바탕 화면은 그대로 유지됩니다. 플러그인을 제거하면 연결이 복원됩니다.",
        pl: "Foldery i dyski będą otwierane w rust-explorer zamiast w Eksploratorze (przez rejestr). Pasek zadań i pulpit Windows pozostaną bez zmian. Odinstalowanie przywróci powiązania."
    )
}
