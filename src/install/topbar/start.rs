//! The running bar and its startup entry must belong to the same desktop.
use super::*;
use windows::Win32::System::TaskScheduler::TASK_CREATE;

pub(super) fn target_session(sid: &str) -> Result<u32, String> {
    let caller = i18n::proc::session_id(std::process::id()).ok_or("topbar")?;
    let session = if caller == 0 {
        unsafe { windows_sys::Win32::System::RemoteDesktop::WTSGetActiveConsoleSessionId() }
    } else { caller };
    if i18n::task::session_sid(session).as_deref() != Some(sid) {
        return Err(format!("topbar: {session}"));
    }
    // One manual update can only restart one desktop's bar and ReShell.
    let mut targets = i18n::install::component_exe_paths("topbar");
    targets.extend(vbs_exe());
    let targets: Vec<_> = targets.iter().map(|t| t.to_string_lossy().to_lowercase()).collect();
    for (pid, path, _) in i18n::install::running_exe_snapshot() {
        if targets.iter().any(|t| i18n::install::matches_exe_or_old(&path, t))
            && i18n::proc::session_id(pid) != Some(session) {
            return Err(format!("{path} ({pid})"));
        }
    }
    Ok(session)
}

// An offline scheduler permits Run on a fresh install or an existing Run installation only.
pub(super) fn register_bar(dst: &Path, sid: &str, allow_run: bool, require_task: bool) -> Result<BarStartup, String> {
    let folder = match crate::task::root() {
        Ok(folder) => folder,
        Err(_) if allow_run => return Ok(BarStartup::Run),
        Err(e) => return Err(e),
    };
    // Reuse a verified task verbatim, including its enabled state and run level.
    if require_task {
        // Session zero cannot directly restart a Run-only bar, including during rollback.
        i18n::task::topbar::require_restartable(&folder, sid)?;
        return Ok(BarStartup::Existing);
    }
    if bar_task_level(&folder)?.is_some() { return Ok(BarStartup::Existing); }
    let task = crate::task::Task { name: "topbar", exe: dst, args: "", user: Some(sid), highest: true, when: crate::task::When::Logon };
    match task.register_with(TASK_CREATE) {
        Ok(()) => Ok(BarStartup::Created),
        Err(_) if allow_run && bar_task_level(&folder)?.is_none() => Ok(BarStartup::Run),
        Err(e) => Err(e),
    }
}

pub(super) fn stop_bar(exe: &Path, session: Option<u32>) -> Result<(), String> {
    // A swap can leave the running process under an .old name while its image name stays topbar.exe.
    let target = exe.to_string_lossy().to_lowercase();
    for (pid, path, _) in i18n::install::running_exe_snapshot() {
        if i18n::install::matches_exe_or_old(&path, &target) && session.is_none_or(|id| i18n::proc::session_id(pid) == Some(id)) {
            i18n::task::topbar::stop_and_wait(pid, exe, session)?;
        }
    }
    Ok(())
}

pub(super) fn replace_bar(src: &Path, dst: &Path, sid: &str, session: u32, startup: BarStartup, installed: bool) -> Result<(), String> {
    let start = |restored| {
        stop_bar(dst, Some(session))?;
        run(dst.to_str().unwrap(), &["--restore"])?;
        if restored && startup != BarStartup::Existing {
            return direct(dst, session);
        }
        if startup == BarStartup::Run {
            WARN.lock().unwrap().push(t!("задача topbar не создана: запуск через Run, без прав администратора", "topbar task was not created: it starts via Run, without administrator rights", ar: "لم تُنشأ مهمة topbar: فهي تبدأ عبر Run، دون صلاحيات المسؤول", ja: "topbar タスクを作成できませんでした: 管理者権限なしで Run 経由で起動します", pt: "a tarefa topbar não foi criada: ela inicia pelo Run, sem direitos de administrador", zh: "topbar 计划任务未创建：它将通过 Run 启动，没有管理员权限", es: "no se creó la tarea topbar: se inicia mediante Run, sin permisos de administrador", de: "Aufgabe topbar wurde nicht erstellt: Sie startet über Run, ohne Administratorrechte", fr: "la tâche topbar n’a pas été créée : elle démarre via Run, sans droits d’administrateur", tr: "topbar görevi oluşturulamadı: yönetici izni olmadan Çalıştır üzerinden başlayacak", tw: "未建立 topbar 排程工作：它將透過 Run 機碼啟動，且不具系統管理員權限", uk: "завдання topbar не створено: запуск через Run, без прав адміністратора").into());
            reg_add_str(RUN_KEY, "topbar", &format!("\"{}\"", dst.display()))?;
            return direct(dst, session);
        }
        match i18n::task::run_installed_bar(sid, session) {
            Ok(automatic) => {
                if automatic && !restored && super::super::starts_at_logon("topbar", dst, "") {
                    soft("topbar", reg_del_val(RUN_KEY, "topbar"));
                }
                Ok(())
            }
            Err(err) => {
                if i18n::proc::session_id(std::process::id()) != Some(session) { return Err(err); }
                direct(dst, session)?;
                soft("topbar", Err(err));
                Ok(())
            }
        }
    };
    if installed {
        crate::update::swap_and_start(src, dst, |restored| {
            let result = start(restored);
            if !restored && result.is_err() { stop_bar(dst, Some(session))?; }
            result
        })
    } else {
        put(src, dst)?;
        start(false)
    }
}

fn direct(dst: &Path, session: u32) -> Result<(), String> {
    if winrust_common::launch::program(&dst.to_string_lossy()) && i18n::task::topbar::wait_for_bar(session) {
        Ok(())
    } else {
        Err(dst.display().to_string())
    }
}
