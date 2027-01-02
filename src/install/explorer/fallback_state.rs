//! Pure state and readiness rules for pausing `topbar` during Explorer fallback (tested via `explorer-shell-verify`).

use std::path::Path;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct FallbackReadiness {
    pub(crate) explorer_ready: bool,
    pub(crate) tray_visible: bool,
    pub(crate) topbar_stopped: bool,
    pub(crate) desktop_icons: bool,
    pub(crate) start_unblocked: bool,
}

impl FallbackReadiness {
    pub(crate) fn all_ok(self) -> bool {
        self.explorer_ready
            && self.tray_visible
            && self.topbar_stopped
            && self.desktop_icons
            && self.start_unblocked
    }

    pub(crate) fn missing_parts(self) -> Vec<&'static str> {
        let mut out = Vec::new();
        if !self.explorer_ready { out.push("explorer-shell"); }
        if !self.tray_visible { out.push("native-taskbar"); }
        if !self.topbar_stopped { out.push("topbar-still-running"); }
        if !self.desktop_icons { out.push("desktop-icons"); }
        if !self.start_unblocked { out.push("start-menu-blocked"); }
        out
    }
}

pub(crate) fn should_pause_topbar(exe_exists: bool, has_task: bool, has_run: bool) -> bool {
    exe_exists || has_task || has_run
}

/// Never overwrite an earlier `Run\topbar` backup on repeated Explorer fallbacks.
pub(crate) fn should_save_run_backup(already_saved: bool, current_exists: bool) -> bool {
    !already_saved && current_exists
}

pub(crate) fn merged_shell_mask(existing: u8, newly_unblocked: u8) -> u8 {
    existing | newly_unblocked
}

/// Restores a previously unblocked IFEO shell entry only when no other debugger is currently set.
pub(crate) fn should_restore_ifeo_bit(saved_mask: u8, bit_index: usize, debugger_present: bool) -> bool {
    bit_index < 8 && (saved_mask & (1 << bit_index)) != 0 && !debugger_present
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum TopbarResumePlan {
    DisabledTask,
    RunKey,
    EnabledTask,
    DirectLaunch,
    RespectUserDisabled,
}

/// Decides how to resume `topbar` while respecting tasks the user originally had disabled.
/// Returns `Err` when a task exists but its enabled state could not be queried.
pub(crate) fn topbar_resume_plan(
    task_disabled_by_us: bool,
    has_run_backup: bool,
    has_task: bool,
    task_enabled: Option<bool>,
) -> Result<TopbarResumePlan, &'static str> {
    if task_disabled_by_us {
        Ok(TopbarResumePlan::DisabledTask)
    } else if has_run_backup {
        Ok(TopbarResumePlan::RunKey)
    } else if has_task {
        match task_enabled {
            Some(true) => Ok(TopbarResumePlan::EnabledTask),
            Some(false) => Ok(TopbarResumePlan::RespectUserDisabled),
            None => Err("could not query topbar task enabled state"),
        }
    } else {
        Ok(TopbarResumePlan::DirectLaunch)
    }
}

/// With Explorer replacement active (`ReplaceExplorer=1`, `NativeDesktop!=1`), a user-disabled `topbar`
/// task cannot be overridden and `rs-shell --overlay` will exit immediately — fail cleanly before committing shell state.
pub(crate) fn user_disabled_blocks_shell_replace(respect_user_disabled: bool, want_shell: bool) -> bool {
    respect_user_disabled && want_shell
}

/// When `Paused != 1`, checks an installed `topbar.exe`'s task state so a user-disabled task
/// with no recovery pause marker still triggers `user_disabled_blocks_shell_replace()`.
/// Portable / Run-key setups (`Ok(None)`), standalone Explorer (`!bar_exists`), and enabled tasks return `Ok(false)`.
pub(crate) fn unpaused_topbar_is_user_disabled(
    bar_exists: bool,
    task_state: Result<Option<bool>, &str>,
) -> Result<bool, String> {
    if !bar_exists {
        return Ok(false);
    }
    match task_state {
        Ok(Some(false)) => Ok(true),
        Ok(Some(true)) | Ok(None) => Ok(false),
        Err(e) => Err(format!("could not query topbar task: {e}")),
    }
}

/// Maps a single Task Scheduler query result (`Ok(None)` = missing, `Err` = query failure)
/// into a resume plan without ever treating a query failure as a missing task.
pub(crate) fn topbar_task_query_plan(
    task_disabled_by_us: bool,
    has_run_backup: bool,
    task_state: Result<Option<bool>, &str>,
) -> Result<TopbarResumePlan, String> {
    match task_state {
        Err(e) => Err(format!("could not query topbar task: {e}")),
        Ok(Some(enabled)) => topbar_resume_plan(task_disabled_by_us, has_run_backup, true, Some(enabled))
            .map_err(str::to_string),
        // Genuinely missing task: never fail permanently on a stale `TaskDisabled` flag.
        Ok(None) => topbar_resume_plan(false, has_run_backup, false, None)
            .map_err(str::to_string),
    }
}

/// Confirms a running `topbar.exe` belongs to the target interactive session and user SID.
/// Rejects session 0 and any inaccessible process metadata (`None`).
pub(crate) fn matches_topbar_process(
    exe_path: Option<&str>,
    session_id: Option<u32>,
    user_sid: Option<&str>,
    expected_exe: &Path,
    expected_session: Option<u32>,
    expected_sid: &str,
) -> bool {
    let Some(want_session) = expected_session.filter(|&s| s != 0) else { return false };
    if expected_sid.trim().is_empty() {
        return false;
    }
    let (Some(exe), Some(sess), Some(sid)) = (exe_path, session_id, user_sid) else {
        return false;
    };
    sess == want_session
        && sid.eq_ignore_ascii_case(expected_sid)
        && exe.eq_ignore_ascii_case(&expected_exe.to_string_lossy())
}

/// Confirms `topbar.exe` actually started AND remained alive across `settle_polls` consecutive checks.
/// A process that never starts or crashes immediately after appearing returns `false`.
pub(crate) fn wait_for_topbar_healthy(
    launch_dispatched: bool,
    max_polls: usize,
    settle_polls: usize,
    mut is_running: impl FnMut() -> bool,
    mut sleep: impl FnMut(),
) -> bool {
    if !launch_dispatched {
        return false;
    }
    let need = settle_polls.max(1);
    let mut streak = 0usize;
    let mut seen = false;
    for poll in 0..max_polls {
        if is_running() {
            seen = true;
            streak += 1;
            if streak >= need {
                return true;
            }
        } else {
            if seen {
                return false;
            }
            streak = 0;
        }
        if poll + 1 < max_polls {
            sleep();
        }
    }
    false
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn readiness_reports_every_missing_desktop_component() {
        let ok = FallbackReadiness {
            explorer_ready: true,
            tray_visible: true,
            topbar_stopped: true,
            desktop_icons: true,
            start_unblocked: true,
        };
        assert!(ok.all_ok());
        assert!(ok.missing_parts().is_empty());

        let broken = FallbackReadiness {
            explorer_ready: true,
            tray_visible: false,
            topbar_stopped: false,
            desktop_icons: false,
            start_unblocked: false,
        };
        assert!(!broken.all_ok());
        assert_eq!(
            broken.missing_parts(),
            vec!["native-taskbar", "topbar-still-running", "desktop-icons", "start-menu-blocked"]
        );
    }

    #[test]
    fn pause_backup_and_ifeo_restore_rules_preserve_existing_state() {
        assert!(!should_pause_topbar(false, false, false));
        assert!(should_pause_topbar(true, false, false));
        assert!(should_pause_topbar(false, true, false));
        assert!(should_pause_topbar(false, false, true));

        assert!(should_save_run_backup(false, true));
        assert!(!should_save_run_backup(true, true), "must not overwrite saved Run backup");
        assert!(!should_save_run_backup(false, false));

        assert_eq!(merged_shell_mask(0b0001, 0b0100), 0b0101);
        assert!(should_restore_ifeo_bit(0b0101, 0, false));
        assert!(!should_restore_ifeo_bit(0b0101, 0, true), "must not overwrite foreign debugger");
        assert!(!should_restore_ifeo_bit(0b0101, 1, false));
        assert!(should_restore_ifeo_bit(0b0101, 2, false));
        assert!(!should_restore_ifeo_bit(0xFF, 8, false));
    }

    #[test]
    fn resume_plan_respects_user_disabled_task_and_health_confirmation() {
        assert_eq!(topbar_resume_plan(true, false, true, Some(false)), Ok(TopbarResumePlan::DisabledTask));
        assert_eq!(topbar_resume_plan(false, true, false, None), Ok(TopbarResumePlan::RunKey));
        assert_eq!(topbar_resume_plan(false, false, true, Some(true)), Ok(TopbarResumePlan::EnabledTask));
        assert_eq!(topbar_resume_plan(false, false, true, Some(false)), Ok(TopbarResumePlan::RespectUserDisabled));
        assert_eq!(topbar_resume_plan(false, false, true, None), Err("could not query topbar task enabled state"));
        assert_eq!(topbar_resume_plan(false, false, false, None), Ok(TopbarResumePlan::DirectLaunch));

        // Task Scheduler query failures must never be treated as missing tasks.
        assert!(topbar_task_query_plan(false, false, Err("access denied")).is_err());
        assert!(topbar_task_query_plan(true, false, Err("rpc unavailable")).is_err());
        assert!(topbar_task_query_plan(false, true, Err("access denied")).is_err());
        assert_eq!(topbar_task_query_plan(true, false, Ok(Some(false))), Ok(TopbarResumePlan::DisabledTask));
        assert_eq!(topbar_task_query_plan(false, false, Ok(Some(false))), Ok(TopbarResumePlan::RespectUserDisabled));
        assert_eq!(topbar_task_query_plan(false, false, Ok(Some(true))), Ok(TopbarResumePlan::EnabledTask));
        assert_eq!(topbar_task_query_plan(true, false, Ok(None)), Ok(TopbarResumePlan::DirectLaunch));
        assert_eq!(topbar_task_query_plan(false, true, Ok(None)), Ok(TopbarResumePlan::RunKey));
        assert!(user_disabled_blocks_shell_replace(true, true));
        assert!(!user_disabled_blocks_shell_replace(true, false));
        assert!(!user_disabled_blocks_shell_replace(false, true));
        // Unpaused path: user-disabled task with no Paused=1 marker must still be respected;
        // portable (Ok(None)), standalone (!bar_exists), and enabled (Ok(Some(true))) stay unblocked.
        assert_eq!(unpaused_topbar_is_user_disabled(true, Ok(Some(false))), Ok(true));
        assert_eq!(unpaused_topbar_is_user_disabled(true, Ok(Some(true))), Ok(false));
        assert_eq!(unpaused_topbar_is_user_disabled(true, Ok(None)), Ok(false));
        assert_eq!(unpaused_topbar_is_user_disabled(false, Ok(Some(false))), Ok(false));
        assert_eq!(unpaused_topbar_is_user_disabled(false, Err("ignored")), Ok(false));
        assert!(unpaused_topbar_is_user_disabled(true, Err("access denied")).is_err());

        let exe = Path::new(r"C:\Program Files\topbar\topbar.exe");
        assert!(matches_topbar_process(Some(r"c:\program files\topbar\topbar.exe"), Some(1), Some("S-1-5-21-1"), exe, Some(1), "s-1-5-21-1"));
        assert!(!matches_topbar_process(Some(r"C:\Program Files\topbar\topbar.exe"), Some(2), Some("S-1-5-21-1"), exe, Some(1), "S-1-5-21-1"));
        assert!(!matches_topbar_process(Some(r"C:\Program Files\topbar\topbar.exe"), Some(0), Some("S-1-5-21-1"), exe, Some(0), "S-1-5-21-1"));
        assert!(!matches_topbar_process(Some(r"C:\Program Files\topbar\topbar.exe"), Some(1), None, exe, Some(1), "S-1-5-21-1"));

        // Never dispatched -> immediately false.
        assert!(!wait_for_topbar_healthy(false, 5, 2, || true, || {}));
        // Healthy after 1 poll and stays alive for 3 consecutive polls -> true.
        let mut seq = [false, true, true, true].into_iter();
        assert!(wait_for_topbar_healthy(true, 10, 3, || seq.next().unwrap_or(true), || {}));
        // Appears once then crashes -> immediately false (no premature IFEO restore or state clear).
        let mut crash = [false, true, false, true].into_iter();
        assert!(!wait_for_topbar_healthy(true, 10, 3, || crash.next().unwrap_or(true), || {}));
        // Never appears -> false.
        assert!(!wait_for_topbar_healthy(true, 4, 2, || false, || {}));
    }
}
