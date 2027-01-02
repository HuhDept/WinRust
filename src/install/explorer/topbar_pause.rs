//! Pauses `topbar` during Explorer fallback so stock taskbar, Start menu, system tray, and desktop icons stay usable
//! immediately and across reboots, while preserving `topbar` preferences for later retries.
use super::*;
use std::time::Duration;
use windows_sys::Win32::Foundation::HWND;
use windows_sys::Win32::UI::WindowsAndMessaging::{
    FindWindowExW, FindWindowW, GetWindowThreadProcessId, HWND_BROADCAST, IsWindowVisible,
    RegisterWindowMessageW, SMTO_ABORTIFHUNG, SW_SHOWNA, SendMessageTimeoutW, ShowWindow,
};

/// Sibling of `RX_STATE` so `rollback_fresh` removing `RX_STATE` does not erase paused `topbar` metadata.
pub(crate) const TOPBAR_PAUSE_KEY: &str = r"HKLM\SOFTWARE\plugin-launcher\topbar-paused";
const PAUSED_VAL: Dword<'static> = (TOPBAR_PAUSE_KEY, "Paused");
const TASK_DISABLED_VAL: Dword<'static> = (TOPBAR_PAUSE_KEY, "TaskDisabled");
const SHELL_MASK_VAL: Dword<'static> = (TOPBAR_PAUSE_KEY, "UnblockedShellMask");
const PAUSE_SID_VAL: &str = "UserSid";
const RUN_TYPE_VAL: &str = "RunType";
const RUN_DATA_VAL: &str = "RunData";

pub(super) enum TopbarPrepOutcome {
    NotPaused,
    Ready(TopbarResumePlan),
    RespectUserDisabled,
}

pub(crate) fn clear_topbar_pause_state() {
    let _ = reg_del_tree(TOPBAR_PAUSE_KEY);
}

fn wide_nul(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

fn tray_visible() -> bool {
    match winrust_common::settings::find_shell_tray_wnd() {
        winrust_common::settings::ShellTray::Valid(h) => unsafe { IsWindowVisible(h) != 0 },
        _ => false,
    }
}

fn find_def_view_listview(parent: HWND) -> bool {
    let def_cls = wide_nul("SHELLDLL_DefView");
    let lv_cls = wide_nul("SysListView32");
    let def = unsafe { FindWindowExW(parent, std::ptr::null_mut(), def_cls.as_ptr(), std::ptr::null()) };
    if def.is_null() {
        return false;
    }
    let lv = unsafe { FindWindowExW(def, std::ptr::null_mut(), lv_cls.as_ptr(), std::ptr::null()) };
    !lv.is_null() && unsafe { IsWindowVisible(lv) != 0 }
}

fn desktop_icons_present() -> bool {
    let prog_cls = wide_nul("Progman");
    let prog = unsafe { FindWindowW(prog_cls.as_ptr(), std::ptr::null()) };
    if !prog.is_null() && find_def_view_listview(prog) {
        return true;
    }
    let worker_cls = wide_nul("WorkerW");
    let mut prev: HWND = std::ptr::null_mut();
    for _ in 0..64 {
        let w = unsafe { FindWindowExW(std::ptr::null_mut(), prev, worker_cls.as_ptr(), std::ptr::null()) };
        if w.is_null() {
            break;
        }
        if find_def_view_listview(w) {
            return true;
        }
        prev = w;
    }
    false
}

fn show_explorer_taskbars_and_announce() {
    for h in winrust_common::settings::find_shell_tray_wnds_excluding(std::ptr::null_mut()) {
        if !h.is_null() {
            unsafe { ShowWindow(h, SW_SHOWNA) };
        }
    }
    let msg = wide_nul("TaskbarCreated");
    let tb = unsafe { RegisterWindowMessageW(msg.as_ptr()) };
    if tb != 0 {
        unsafe {
            SendMessageTimeoutW(HWND_BROADCAST, tb, 0, 0, SMTO_ABORTIFHUNG, 500, std::ptr::null_mut());
        }
    }
}

fn unblock_start_preserving_mask() {
    let newly = i18n::shell_block::blocked_mask();
    if newly == 0 {
        return;
    }
    let existing = trim_read(SHELL_MASK_VAL).ok().flatten().unwrap_or(0) as u8;
    let merged = merged_shell_mask(existing, newly);
    if reg_create_key(TOPBAR_PAUSE_KEY).is_ok()
        && let Err(e) = trim_write(SHELL_MASK_VAL, u32::from(merged))
    {
        log(&format!("rust-explorer: could not save UnblockedShellMask: {e}"));
    }
    for exe in i18n::shell_block::SHELL_EXES {
        let key = i18n::shell_block::ifeo_key(exe);
        if i18n::reg::get_text(&key, "Debugger").is_some_and(|d| i18n::shell_block::is_noop_debugger(&d))
            && let Err(e) = reg_del_val(&key, "Debugger")
        {
            log(&format!("rust-explorer: could not unblock {exe}: {e}"));
        }
    }
}

fn probe_readiness() -> FallbackReadiness {
    FallbackReadiness {
        explorer_ready: winrust_common::settings::explorer_ready(),
        tray_visible: tray_visible(),
        topbar_stopped: winrust_common::proc::pids("topbar.exe").is_empty(),
        desktop_icons: desktop_icons_present(),
        start_unblocked: i18n::shell_block::blocked_mask() == 0,
    }
}

fn wait_readiness(polls: usize) -> FallbackReadiness {
    let mut state = probe_readiness();
    for _ in 0..polls {
        if state.all_ok() {
            break;
        }
        std::thread::sleep(Duration::from_millis(150));
        state = probe_readiness();
    }
    state
}

fn restore_auto_restart_preserving_backup() {
    match AUTO_RESTART_SHELL.load(trim_read) {
        Ok(Some(dword_snapshot::OriginalDword::Present(orig))) => {
            if let Err(e) = trim_write(AUTO_RESTART_SHELL.target, orig) {
                log(&format!("rust-explorer: could not restore AutoRestartShell for fallback: {e}"));
            }
        }
        Ok(Some(dword_snapshot::OriginalDword::Absent)) => {
            if let Err(e) = remove_dword(AUTO_RESTART_SHELL.target) {
                log(&format!("rust-explorer: could not clear AutoRestartShell for fallback: {e}"));
            }
        }
        Ok(None) => {}
        Err(e) => log(&format!("rust-explorer: could not read AutoRestartShell backup for fallback: {e}")),
    }
}

/// Pauses `topbar`, unblocks Start menu hosts (saving preferences), restores stock Explorer and native taskbar,
/// broadcasts `TaskbarCreated` for system tray icons, and logs full desktop readiness diagnostics.
pub(super) fn pause_topbar_and_restore_explorer(sid: &str, restore_auto_restart: bool) {
    let bar = bar_dir().join("topbar.exe");
    let task_state = crate::task::enabled_state("topbar");
    let has_task = match &task_state {
        Ok(Some(_)) => true,
        Ok(None) => false,
        Err(e) => {
            log(&format!("rust-explorer: could not query topbar task during fallback: {e}"));
            false
        }
    };
    let run_key = i18n::reg::for_user(RUN_KEY, sid);
    let run_val = reg_get(&run_key, "topbar").ok().flatten();
    if should_pause_topbar(bar.is_file(), has_task, run_val.is_some()) {
        if let Err(e) = reg_create_key(TOPBAR_PAUSE_KEY) {
            log(&format!("rust-explorer: could not create topbar pause key: {e}"));
        }
        if let Err(e) = trim_write(PAUSED_VAL, 1) {
            log(&format!("rust-explorer: could not mark topbar paused: {e}"));
        }
        let _ = winrust_common::reg::set_text(TOPBAR_PAUSE_KEY, PAUSE_SID_VAL, sid);
        if matches!(task_state, Ok(Some(true))) {
            if let Err(e) = crate::task::set_enabled("topbar", false) {
                log(&format!("rust-explorer: could not disable topbar task: {e}"));
            } else {
                let _ = trim_write(TASK_DISABLED_VAL, 1);
            }
        }
        let already_saved = winrust_common::reg::get_text(TOPBAR_PAUSE_KEY, RUN_DATA_VAL).is_some();
        if should_save_run_backup(already_saved, run_val.is_some())
            && let Some((ty, data)) = &run_val
        {
            let _ = winrust_common::reg::set_text(TOPBAR_PAUSE_KEY, RUN_TYPE_VAL, ty);
            let _ = winrust_common::reg::set_text(TOPBAR_PAUSE_KEY, RUN_DATA_VAL, data);
        }
        if run_val.is_some()
            && let Err(e) = reg_del_val(&run_key, "topbar")
        {
            log(&format!("rust-explorer: could not clear Run\\topbar for fallback: {e}"));
        }
        if let Err(e) = crate::task::stop_if_present("topbar") {
            log(&format!("rust-explorer: could not stop topbar task: {e}"));
        }
        if let Err(e) = kill_and_confirm(&bar) {
            log(&format!("rust-explorer: could not stop topbar.exe: {e}"));
        }
    }
    unblock_start_preserving_mask();
    if restore_auto_restart {
        restore_auto_restart_preserving_backup();
    }
    winrust_common::settings::ensure_explorer_shell();
    if bar.is_file() {
        let outcome = winrust_common::launch::session_user_args_wait_outcome(&bar, &["--restore"], Duration::from_secs(10));
        if let Err(e) = resolve_restore_outcome(outcome, || run(&bar.to_string_lossy(), &["--restore"])) {
            log(&format!("rust-explorer: topbar --restore failed during fallback: {e}"));
        }
    }
    let mut state = wait_readiness(20);
    if !state.tray_visible {
        show_explorer_taskbars_and_announce();
        state = wait_readiness(15);
    }
    if state.all_ok() {
        log("rust-explorer: Explorer fallback ready (explorer, taskbar, Start, tray, desktop icons verified; topbar paused)");
    } else {
        log(&format!(
            "rust-explorer: Explorer fallback incomplete: missing={}",
            state.missing_parts().join(",")
        ));
    }
}

fn topbar_process_healthy(sid: &str, bar: &Path) -> bool {
    let target_session = current_session_id();
    winrust_common::proc::pids("topbar.exe").into_iter().any(|pid| {
        matches_topbar_process(
            winrust_common::proc::exe_path(pid).as_deref(),
            process_session_id(pid),
            process_sid(pid).as_deref(),
            bar,
            target_session,
            sid,
        )
    })
}

fn topbar_window_ready(sid: &str, bar: &Path) -> bool {
    let hwnd = unsafe { FindWindowW(wide_nul("topbar").as_ptr(), std::ptr::null()) };
    if hwnd.is_null() {
        return false;
    }
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(hwnd, &mut pid) };
    pid != 0
        && matches_topbar_process(
            winrust_common::proc::exe_path(pid).as_deref(),
            process_session_id(pid),
            process_sid(pid).as_deref(),
            bar,
            current_session_id(),
            sid,
        )
}

fn topbar_ready(sid: &str, bar: &Path) -> bool {
    topbar_process_healthy(sid, bar) && topbar_window_ready(sid, bar)
}

fn keep_native_desktop_usable_after_resume_failure(sid: &str, bar: &Path, plan: TopbarResumePlan) {
    if plan == TopbarResumePlan::DisabledTask {
        if let Err(e) = crate::task::set_enabled("topbar", false) {
            log(&format!("rust-explorer: could not re-disable topbar task after failed resume: {e}"));
        }
    } else if plan == TopbarResumePlan::RunKey {
        let run_key = i18n::reg::for_user(RUN_KEY, sid);
        if let Err(e) = reg_del_val(&run_key, "topbar") {
            log(&format!("rust-explorer: could not re-clear Run\\topbar after failed resume: {e}"));
        }
    }
    let _ = crate::task::stop_if_present("topbar");
    let _ = kill_and_confirm(bar);
    if bar.is_file()
        && matches!(
            winrust_common::launch::session_user_args_wait_outcome(bar, &["--restore"], Duration::from_secs(10)),
            winrust_common::launch::SessionWaitOutcome::TimedOut
        )
    {
        log("rust-explorer: topbar --restore timed out after failed resume");
    }
    if !tray_visible() {
        show_explorer_taskbars_and_announce();
    }
}

/// Read-only pre-write check: returns `Ok(true)` when an installed `topbar.exe` has an explicitly
/// user-disabled scheduled task (whether or not `Paused=1` is set), `Ok(false)` for portable/Run-key/
/// fallback-paused/enabled setups, and `Err` on Task Scheduler query failures.
pub(super) fn is_topbar_user_disabled(_sid: &str) -> Result<bool, String> {
    let bar = bar_dir().join("topbar.exe");
    if !bar.is_file() {
        return Ok(false);
    }
    if trim_read(PAUSED_VAL)? != Some(1) {
        let task_state = crate::task::enabled_state("topbar");
        return unpaused_topbar_is_user_disabled(
            true,
            task_state.as_ref().map(|v| *v).map_err(String::as_str),
        );
    }
    let task_disabled = trim_read(TASK_DISABLED_VAL)? == Some(1);
    let has_run_backup = winrust_common::reg::get_text(TOPBAR_PAUSE_KEY, RUN_TYPE_VAL).is_some()
        && winrust_common::reg::get_text(TOPBAR_PAUSE_KEY, RUN_DATA_VAL).is_some();
    let task_state = crate::task::enabled_state("topbar");
    let plan = topbar_task_query_plan(
        task_disabled,
        has_run_backup,
        task_state.as_ref().map(|v| *v).map_err(String::as_str),
    )?;
    Ok(plan == TopbarResumePlan::RespectUserDisabled)
}

/// Phase 1 of resuming a paused `topbar` BEFORE launching `rs-shell.exe --overlay`:
/// brings `topbar.exe` and its `topbar` window up in the target session/SID so `rs-shell`'s `bar_up()` succeeds,
/// while keeping `TOPBAR_PAUSE_KEY` (`Paused=1`, backups, `UnblockedShellMask`) intact until `rs-shell` is also healthy.
pub(super) fn prepare_topbar_for_overlay(sid: &str) -> Result<TopbarPrepOutcome, String> {
    let bar = bar_dir().join("topbar.exe");
    if trim_read(PAUSED_VAL)? != Some(1) {
        let task_state = if bar.is_file() { crate::task::enabled_state("topbar") } else { Ok(None) };
        return if unpaused_topbar_is_user_disabled(
            bar.is_file(),
            task_state.as_ref().map(|v| *v).map_err(String::as_str),
        )? {
            Ok(TopbarPrepOutcome::RespectUserDisabled)
        } else {
            Ok(TopbarPrepOutcome::NotPaused)
        };
    }
    if !bar.is_file() {
        return Ok(TopbarPrepOutcome::RespectUserDisabled);
    }
    let target_sid = winrust_common::reg::get_text(TOPBAR_PAUSE_KEY, PAUSE_SID_VAL).unwrap_or_else(|| sid.to_string());
    let task_disabled = trim_read(TASK_DISABLED_VAL)? == Some(1);
    let run_type = winrust_common::reg::get_text(TOPBAR_PAUSE_KEY, RUN_TYPE_VAL);
    let run_data = winrust_common::reg::get_text(TOPBAR_PAUSE_KEY, RUN_DATA_VAL);
    let has_run_backup = run_type.is_some() && run_data.is_some();
    let task_state = crate::task::enabled_state("topbar");
    let plan = topbar_task_query_plan(
        task_disabled,
        has_run_backup,
        task_state.as_ref().map(|v| *v).map_err(String::as_str),
    )?;
    if plan == TopbarResumePlan::RespectUserDisabled {
        return Ok(TopbarPrepOutcome::RespectUserDisabled);
    }
    let mut errs = Vec::new();
    let mut dispatched = topbar_ready(&target_sid, &bar);
    match plan {
        TopbarResumePlan::DisabledTask => match crate::task::set_enabled("topbar", true) {
            Ok(()) => if !dispatched {
                match crate::task::run("topbar") {
                    Ok(()) => dispatched = true,
                    Err(e) => errs.push(e),
                }
            },
            Err(e) => errs.push(e),
        },
        TopbarResumePlan::RunKey => {
            if let (Some(ty), Some(data)) = (run_type, run_data) {
                let run_key = i18n::reg::for_user(RUN_KEY, &target_sid);
                match reg_add_typed(&run_key, "topbar", &ty, &data) {
                    Ok(()) => if !dispatched {
                        dispatched = winrust_common::launch::program(&bar.to_string_lossy());
                    },
                    Err(e) => errs.push(e),
                }
            }
        }
        TopbarResumePlan::EnabledTask => if !dispatched {
            match crate::task::run("topbar") {
                Ok(()) => dispatched = true,
                Err(e) => errs.push(e),
            }
        },
        TopbarResumePlan::DirectLaunch => if !dispatched {
            dispatched = winrust_common::launch::program(&bar.to_string_lossy());
        },
        TopbarResumePlan::RespectUserDisabled => unreachable!(),
    }
    if !errs.is_empty() {
        keep_native_desktop_usable_after_resume_failure(&target_sid, &bar, plan);
        return join_errors(errs).map(|()| TopbarPrepOutcome::Ready(plan));
    }
    let healthy = wait_for_topbar_healthy(
        dispatched,
        40,
        3,
        || topbar_ready(&target_sid, &bar),
        || std::thread::sleep(Duration::from_millis(200)),
    );
    if !healthy {
        keep_native_desktop_usable_after_resume_failure(&target_sid, &bar, plan);
        return Err("topbar did not stay running in the target session after recovery; native desktop kept active".into());
    }
    Ok(TopbarPrepOutcome::Ready(plan))
}

/// Phase 2 of resuming a paused `topbar` AFTER both `topbar` and `rs-shell.exe --overlay` are confirmed healthy:
/// re-checks `topbar`, restores saved IFEO preferences (unless another debugger is set), and clears `TOPBAR_PAUSE_KEY`.
pub(super) fn finalize_topbar_resume(sid: &str, prep: TopbarPrepOutcome) -> Result<(), String> {
    let plan = match prep {
        TopbarPrepOutcome::NotPaused => return Ok(()),
        TopbarPrepOutcome::RespectUserDisabled => {
            clear_topbar_pause_state();
            return Ok(());
        }
        TopbarPrepOutcome::Ready(plan) => plan,
    };
    let bar = bar_dir().join("topbar.exe");
    let target_sid = winrust_common::reg::get_text(TOPBAR_PAUSE_KEY, PAUSE_SID_VAL).unwrap_or_else(|| sid.to_string());
    if !bar.is_file() || !topbar_ready(&target_sid, &bar) {
        keep_native_desktop_usable_after_resume_failure(&target_sid, &bar, plan);
        return Err("topbar exited before recovery completed; native desktop kept active".into());
    }
    let mut errs = Vec::new();
    let saved_mask = trim_read(SHELL_MASK_VAL)?.unwrap_or(0) as u8;
    let noop = i18n::shell_block::noop_debugger();
    for (i, exe) in i18n::shell_block::SHELL_EXES.iter().enumerate() {
        let key = i18n::shell_block::ifeo_key(exe);
        let present = i18n::reg::get_text(&key, "Debugger").is_some();
        if should_restore_ifeo_bit(saved_mask, i, present)
            && let Err(e) = reg_add_str(&key, "Debugger", &noop)
        {
            errs.push(e);
        }
    }
    join_errors(errs)?;
    clear_topbar_pause_state();
    Ok(())
}
