//! Pure verification and recovery rules for `rust-explorer`'s shell replacement setup (also a test target).
use std::path::Path;

#[path = "upgrade_state.rs"]
pub(crate) mod upgrade_state;
#[path = "fallback_state.rs"]
pub(crate) mod fallback_state;

/// How the installer configured `rs-shell.exe` to start at logon.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LaunchMode {
    DirectShell,
    OverlayTask,
    OverlayRun,
}

/// Which required shell component is missing, invalid, or failed to start after install.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MissingShell {
    Executable,
    DirectShellBinding,
    OverlayTask,
    OverlayRun,
    OverlayStart,
}

/// Whether this run installs fresh or upgrades an existing `rust-explorer` setup.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum InstallKind {
    Fresh,
    Upgrade,
}

/// Recovery strategy selected after a failed install or upgrade.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum RecoveryPlan {
    RollbackFresh,
    RestoreUpgrade,
    RestoreUpgradeElseRollback,
}

/// Result of attempting to recover from a failed install or upgrade.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum RecoveryOutcome {
    PreviousShellRestored,
    PreviousShellDelayed,
    ExplorerRestored,
    ExplorerRestoredAfterUpgradeFailure(String),
}

/// Result of polling for `rs-shell.exe --overlay` startup after dispatching launch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StartupOutcome {
    Running,
    DelayedPending,
}

/// Observed metadata for a running `rs-shell.exe` candidate process.
pub(crate) struct OverlayProcess<'a> {
    pub(crate) exe_path: Option<&'a str>,
    pub(crate) cmdline: Option<&'a str>,
    pub(crate) session_id: Option<u32>,
    pub(crate) user_sid: Option<&'a str>,
}

/// Checks that `rs-shell.exe` exists and the selected logon binding points to it.
pub(crate) fn verify_shell_install(exe_exists: bool, mode: LaunchMode, binding_ok: bool) -> Result<(), MissingShell> {
    if !exe_exists {
        return Err(MissingShell::Executable);
    }
    if !binding_ok {
        return Err(match mode {
            LaunchMode::DirectShell => MissingShell::DirectShellBinding,
            LaunchMode::OverlayTask => MissingShell::OverlayTask,
            LaunchMode::OverlayRun => MissingShell::OverlayRun,
        });
    }
    Ok(())
}

/// Confirms a running `rs-shell.exe --overlay` process belongs to the intended interactive session and user SID.
/// Any inaccessible process metadata (`None`) or session 0 is treated as unconfirmed (`false`).
pub(crate) fn matches_overlay_process(
    proc_info: OverlayProcess<'_>,
    expected_exe: &Path,
    expected_session: Option<u32>,
    expected_sid: &str,
    split_exe: impl FnOnce(&str) -> Option<(&str, &str)>,
) -> bool {
    let Some(want_session) = expected_session.filter(|&s| s != 0) else { return false };
    if expected_sid.trim().is_empty() {
        return false;
    }
    let Some(exe) = proc_info.exe_path else { return false };
    let Some(cmd) = proc_info.cmdline else { return false };
    let Some(session) = proc_info.session_id else { return false };
    let Some(sid) = proc_info.user_sid else { return false };
    if session != want_session || !sid.eq_ignore_ascii_case(expected_sid) {
        return false;
    }
    if !exe.eq_ignore_ascii_case(&expected_exe.to_string_lossy()) {
        return false;
    }
    split_exe(cmd).is_some_and(|(_, rest)| {
        rest.split_whitespace().any(|a| {
            // session_user_args() quotes every argument (e.g. `"--overlay"`).
            let tok = a.strip_prefix('"').and_then(|s| s.strip_suffix('"')).unwrap_or(a);
            tok.eq_ignore_ascii_case("--overlay")
        })
    })
}

/// Matches the fallback `HKCU\...\Run\rs-overlay` value written by the installer.
pub(crate) fn matches_overlay_run_value(value: &str, exe: &Path) -> bool {
    let expected = format!("\"{}\" --overlay", exe.display());
    value.trim().eq_ignore_ascii_case(&expected)
}

/// Picks fresh rollback vs upgrade recovery based on install kind and whether a prior shell was captured.
pub(crate) fn recovery_plan(kind: InstallKind, has_prior_shell: bool) -> RecoveryPlan {
    match (kind, has_prior_shell) {
        (InstallKind::Fresh, _) => RecoveryPlan::RollbackFresh,
        (InstallKind::Upgrade, true) => RecoveryPlan::RestoreUpgrade,
        (InstallKind::Upgrade, false) => RecoveryPlan::RestoreUpgradeElseRollback,
    }
}

/// Whether recovery must run after an install/upgrade error.
pub(crate) fn should_recover(
    kind: InstallKind,
    touched_shell: bool,
    stopped: bool,
    exe_exists: bool,
    has_snapshot: bool,
) -> bool {
    match kind {
        InstallKind::Fresh => touched_shell || (!exe_exists && has_snapshot),
        InstallKind::Upgrade => touched_shell || stopped || !exe_exists,
    }
}

/// Runs upgrade recovery first when applicable, preserving the distinction between confirmed startup,
/// delayed/unconfirmed startup, and failure. Falls back to full Explorer rollback when upgrade restore fails.
pub(crate) fn run_recovery(
    plan: RecoveryPlan,
    restore_upgrade: impl FnOnce() -> Result<StartupOutcome, String>,
    rollback_fresh: impl FnOnce() -> Result<(), String>,
) -> Result<RecoveryOutcome, String> {
    match plan {
        RecoveryPlan::RollbackFresh => rollback_fresh().map(|()| RecoveryOutcome::ExplorerRestored),
        RecoveryPlan::RestoreUpgrade | RecoveryPlan::RestoreUpgradeElseRollback => match restore_upgrade() {
            Ok(StartupOutcome::Running) => Ok(RecoveryOutcome::PreviousShellRestored),
            Ok(StartupOutcome::DelayedPending) => Ok(RecoveryOutcome::PreviousShellDelayed),
            Err(up_err) => match rollback_fresh() {
                Ok(()) => Ok(RecoveryOutcome::ExplorerRestoredAfterUpgradeFailure(up_err)),
                Err(rb_err) => Err(format!("{up_err}; {rb_err}")),
            },
        },
    }
}

/// Outer `install_plugin()` must skip calling `uninst()` when updating or when `rx_install()` already handled
/// recovery or preserved `DelayedPending` retry state (Run 1 regression).
pub(crate) fn should_skip_outer_rollback(was_installed: bool, rx_self_handled: bool) -> bool {
    was_installed || rx_self_handled
}

/// For `DirectShell`, `rs-shell.exe --overlay` exits immediately if `Winlogon\Shell` already names `rs-shell.exe`.
/// Launch and confirm `--overlay` before committing `Winlogon\Shell` (Run 1 regression).
pub(crate) fn should_commit_direct_shell(mode: LaunchMode, startup: StartupOutcome) -> bool {
    mode == LaunchMode::DirectShell && startup == StartupOutcome::Running
}

/// Retry backups stay on disk whenever recovery is incomplete or restored startup is still unconfirmed.
pub(crate) fn should_cleanup_backups(outcome: &Result<RecoveryOutcome, String>) -> bool {
    matches!(
        outcome,
        Ok(RecoveryOutcome::PreviousShellRestored)
            | Ok(RecoveryOutcome::ExplorerRestored)
            | Ok(RecoveryOutcome::ExplorerRestoredAfterUpgradeFailure(_))
    )
}

/// Ensures stock Windows Explorer fallback runs whenever recovery is incomplete or startup is unconfirmed.
pub(crate) fn needs_explorer_fallback(outcome: &Result<RecoveryOutcome, String>) -> bool {
    matches!(outcome, Ok(RecoveryOutcome::PreviousShellDelayed) | Err(_))
}

/// Applies post-recovery Explorer fallback and retry-backup retention consistently.
pub(crate) fn finalize_recovery(
    outcome: &Result<RecoveryOutcome, String>,
    mut cleanup_backups: impl FnMut(),
    mut ensure_explorer: impl FnMut(),
) {
    if needs_explorer_fallback(outcome) {
        ensure_explorer();
    }
    if should_cleanup_backups(outcome) {
        cleanup_backups();
    }
}

/// Collects every non-`Ok` step result into a single error so partial rollback never reports success.
pub(crate) fn join_errors(errs: Vec<String>) -> Result<(), String> {
    if errs.is_empty() { Ok(()) } else { Err(errs.join("; ")) }
}

/// Verifies actual overlay startup independently of file existence and registration.
/// Fails immediately if the shell vanishes during startup, no launch method dispatched, or the process exits early.
/// Returns `DelayedPending` if launch dispatched and the shell stayed intact past the bounded poll window.
pub(crate) fn wait_for_overlay_start(
    launch_dispatched: bool,
    max_polls: usize,
    settle_polls: usize,
    mut is_running: impl FnMut() -> bool,
    mut shell_intact: impl FnMut() -> Result<(), MissingShell>,
    mut sleep: impl FnMut(),
) -> Result<StartupOutcome, MissingShell> {
    shell_intact()?;
    if !launch_dispatched {
        return Err(MissingShell::OverlayStart);
    }
    let need_settle = settle_polls.max(1);
    let mut seen_running = false;
    let mut alive_streak = 0usize;
    for poll in 0..max_polls {
        if is_running() {
            seen_running = true;
            alive_streak += 1;
            if alive_streak >= need_settle {
                shell_intact()?;
                return Ok(StartupOutcome::Running);
            }
        } else if seen_running {
            shell_intact()?;
            return Err(MissingShell::OverlayStart);
        } else {
            shell_intact()?;
        }
        if poll + 1 < max_polls {
            sleep();
        }
    }
    shell_intact()?;
    Ok(StartupOutcome::DelayedPending)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn split_test_exe(c: &str) -> Option<(&str, &str)> {
        let c = c.trim();
        if let Some(s) = c.strip_prefix('"') {
            s.find('"').map(|i| (&s[..i], s[i + 1..].trim()))
        } else {
            Some(c.split_once(char::is_whitespace).map_or((c, ""), |(a, b)| (a, b.trim())))
        }
    }

    #[test]
    fn missing_rs_shell_fails_before_any_launch_binding_check() {
        for mode in [LaunchMode::DirectShell, LaunchMode::OverlayTask, LaunchMode::OverlayRun] {
            assert_eq!(verify_shell_install(false, mode, true), Err(MissingShell::Executable));
            assert_eq!(verify_shell_install(false, mode, false), Err(MissingShell::Executable));
        }
    }

    #[test]
    fn missing_or_removed_launch_binding_reports_its_specific_issue() {
        assert_eq!(verify_shell_install(true, LaunchMode::DirectShell, false), Err(MissingShell::DirectShellBinding));
        assert_eq!(verify_shell_install(true, LaunchMode::OverlayTask, false), Err(MissingShell::OverlayTask));
        assert_eq!(verify_shell_install(true, LaunchMode::OverlayRun, false), Err(MissingShell::OverlayRun));
        for mode in [LaunchMode::DirectShell, LaunchMode::OverlayTask, LaunchMode::OverlayRun] {
            assert_eq!(verify_shell_install(true, mode, true), Ok(()));
        }
    }

    #[test]
    fn overlay_run_value_matches_only_the_expected_executable_and_flag() {
        let exe = Path::new(r"C:\Program Files\rust-explorer\rs-shell.exe");
        assert!(matches_overlay_run_value(r#""C:\Program Files\rust-explorer\rs-shell.exe" --overlay"#, exe));
        assert!(matches_overlay_run_value(r#"  "c:\program files\rust-explorer\rs-shell.exe" --overlay  "#, exe));
        assert!(!matches_overlay_run_value(r#""C:\Program Files\rust-explorer\rs-shell.exe""#, exe));
        assert!(!matches_overlay_run_value(r#""C:\Other\rs-shell.exe" --overlay"#, exe));
        assert!(!matches_overlay_run_value("", exe));
    }

    #[test]
    fn overlay_process_must_match_session_user_exe_args_and_have_accessible_metadata() {
        let exe = Path::new(r"C:\Program Files\rust-explorer\rs-shell.exe");
        let exe_s = r"c:\program files\rust-explorer\RS-SHELL.EXE";
        let cmd = r#""C:\Program Files\rust-explorer\rs-shell.exe" --overlay"#;
        let sid = "S-1-5-21-1001";
        let ok = || OverlayProcess { exe_path: Some(exe_s), cmdline: Some(cmd), session_id: Some(1), user_sid: Some(sid) };

        assert!(matches_overlay_process(ok(), exe, Some(1), sid, split_test_exe));
        assert!(matches_overlay_process(ok(), exe, Some(1), "s-1-5-21-1001", split_test_exe));
        // session_user_args() quotes every argument in the live Windows command line.
        assert!(matches_overlay_process(
            OverlayProcess { cmdline: Some(r#""C:\Program Files\rust-explorer\rs-shell.exe" "--overlay""#), ..ok() },
            exe, Some(1), sid, split_test_exe
        ));
        assert!(!matches_overlay_process(
            OverlayProcess { cmdline: Some(r#""C:\Program Files\rust-explorer\rs-shell.exe" "--overlay"#), ..ok() },
            exe, Some(1), sid, split_test_exe
        ));

        // Different session or session 0 must never confirm startup.
        assert!(!matches_overlay_process(OverlayProcess { session_id: Some(2), ..ok() }, exe, Some(1), sid, split_test_exe));
        assert!(!matches_overlay_process(OverlayProcess { session_id: Some(0), ..ok() }, exe, Some(0), sid, split_test_exe));
        assert!(!matches_overlay_process(ok(), exe, None, sid, split_test_exe));

        // Different user SID or empty expected SID must never confirm startup.
        assert!(!matches_overlay_process(OverlayProcess { user_sid: Some("S-1-5-21-9999"), ..ok() }, exe, Some(1), sid, split_test_exe));
        assert!(!matches_overlay_process(ok(), exe, Some(1), "", split_test_exe));

        // Any inaccessible process metadata is treated as unconfirmed (false).
        assert!(!matches_overlay_process(OverlayProcess { exe_path: None, ..ok() }, exe, Some(1), sid, split_test_exe));
        assert!(!matches_overlay_process(OverlayProcess { cmdline: None, ..ok() }, exe, Some(1), sid, split_test_exe));
        assert!(!matches_overlay_process(OverlayProcess { session_id: None, ..ok() }, exe, Some(1), sid, split_test_exe));
        assert!(!matches_overlay_process(OverlayProcess { user_sid: None, ..ok() }, exe, Some(1), sid, split_test_exe));

        // Wrong exe or missing/wrong --overlay flag must fail.
        assert!(!matches_overlay_process(OverlayProcess { exe_path: Some(r"C:\Other\rs-shell.exe"), ..ok() }, exe, Some(1), sid, split_test_exe));
        assert!(!matches_overlay_process(OverlayProcess { cmdline: Some(r#""C:\Program Files\rust-explorer\rs-shell.exe""#), ..ok() }, exe, Some(1), sid, split_test_exe));
        assert!(!matches_overlay_process(OverlayProcess { cmdline: Some(r#""C:\Program Files\rust-explorer\rs-shell.exe" --overlay-extra"#), ..ok() }, exe, Some(1), sid, split_test_exe));
        assert!(!matches_overlay_process(OverlayProcess { cmdline: Some(r#""C:\Program Files\rust-explorer\rs-shell.exe" "--overlay-extra""#), ..ok() }, exe, Some(1), sid, split_test_exe));
    }

    #[test]
    fn direct_shell_commits_only_after_confirmed_start_and_outer_rollback_preserves_pending_state() {
        assert!(should_commit_direct_shell(LaunchMode::DirectShell, StartupOutcome::Running));
        assert!(!should_commit_direct_shell(LaunchMode::DirectShell, StartupOutcome::DelayedPending));
        assert!(!should_commit_direct_shell(LaunchMode::OverlayTask, StartupOutcome::Running));
        assert!(!should_commit_direct_shell(LaunchMode::OverlayRun, StartupOutcome::Running));

        // Fresh install hitting DelayedPending or self-handled recovery sets rx_self_handled=true so outer install_plugin() skips uninst().
        assert!(!should_skip_outer_rollback(false, false));
        assert!(should_skip_outer_rollback(false, true));
        assert!(should_skip_outer_rollback(true, false));
        assert!(should_skip_outer_rollback(true, true));
    }

    #[test]
    fn recovery_distinguishes_confirmed_delayed_failed_and_retains_retry_state_with_explorer_fallback() {
        assert_eq!(recovery_plan(InstallKind::Fresh, false), RecoveryPlan::RollbackFresh);
        assert_eq!(recovery_plan(InstallKind::Fresh, true), RecoveryPlan::RollbackFresh);
        assert_eq!(recovery_plan(InstallKind::Upgrade, true), RecoveryPlan::RestoreUpgrade);
        assert_eq!(recovery_plan(InstallKind::Upgrade, false), RecoveryPlan::RestoreUpgradeElseRollback);

        assert!(!should_recover(InstallKind::Fresh, false, true, false, false));
        assert!(should_recover(InstallKind::Fresh, true, true, true, false));
        assert!(should_recover(InstallKind::Fresh, false, false, false, true));
        assert!(!should_recover(InstallKind::Upgrade, false, false, true, true));
        assert!(should_recover(InstallKind::Upgrade, false, true, true, true));
        assert!(should_recover(InstallKind::Upgrade, false, false, false, true));

        // Fresh rollback skips upgrade restore and cleans backups once Explorer is restored.
        let out = run_recovery(
            RecoveryPlan::RollbackFresh,
            || panic!("fresh install must not run upgrade restore"),
            || Ok(()),
        );
        assert_eq!(out, Ok(RecoveryOutcome::ExplorerRestored));
        let (mut cleaned, mut fallback) = (false, false);
        finalize_recovery(&out, || cleaned = true, || fallback = true);
        assert!(cleaned && !fallback);

        // Confirmed upgrade startup reports PreviousShellRestored and cleans backups.
        let out = run_recovery(
            RecoveryPlan::RestoreUpgrade,
            || Ok(StartupOutcome::Running),
            || panic!("confirmed upgrade restore must not delete prior registrations"),
        );
        assert_eq!(out, Ok(RecoveryOutcome::PreviousShellRestored));
        let (mut cleaned, mut fallback) = (false, false);
        finalize_recovery(&out, || cleaned = true, || fallback = true);
        assert!(cleaned && !fallback);

        // Delayed upgrade startup never reports PreviousShellRestored, retains retry state, and runs Explorer fallback.
        let out = run_recovery(
            RecoveryPlan::RestoreUpgrade,
            || Ok(StartupOutcome::DelayedPending),
            || panic!("delayed upgrade restore must preserve prior registrations"),
        );
        assert_eq!(out, Ok(RecoveryOutcome::PreviousShellDelayed));
        let (mut cleaned, mut fallback) = (false, false);
        finalize_recovery(&out, || cleaned = true, || fallback = true);
        assert!(!cleaned && fallback);

        // Failed upgrade restore falls back to Explorer rollback and retains the failure reason.
        let out = run_recovery(
            RecoveryPlan::RestoreUpgrade,
            || Err("prev exe missing".into()),
            || Ok(()),
        );
        assert_eq!(out, Ok(RecoveryOutcome::ExplorerRestoredAfterUpgradeFailure("prev exe missing".into())));
        let (mut cleaned, mut fallback) = (false, false);
        finalize_recovery(&out, || cleaned = true, || fallback = true);
        assert!(cleaned && !fallback);

        // Incomplete recovery never reports success, retains retry state, and runs Explorer fallback.
        let out = run_recovery(
            RecoveryPlan::RestoreUpgrade,
            || Err("prev exe missing".into()),
            || Err("task delete denied".into()),
        );
        assert_eq!(out, Err("prev exe missing; task delete denied".into()));
        let (mut cleaned, mut fallback) = (false, false);
        finalize_recovery(&out, || cleaned = true, || fallback = true);
        assert!(!cleaned && fallback);

        assert_eq!(join_errors(vec![]), Ok(()));
        assert_eq!(join_errors(vec!["stop denied".into(), "reg denied".into()]), Err("stop denied; reg denied".into()));
    }

    #[test]
    fn wait_for_overlay_start_handles_healthy_delayed_crashed_and_quarantined_starts() {
        // Healthy start settles quickly without exhausting the poll window.
        let polls = RefCell::new(0usize);
        let sleeps = RefCell::new(0usize);
        let res = wait_for_overlay_start(
            true,
            10,
            2,
            || {
                *polls.borrow_mut() += 1;
                *polls.borrow() >= 2
            },
            || Ok(()),
            || *sleeps.borrow_mut() += 1,
        );
        assert_eq!(res, Ok(StartupOutcome::Running));
        assert_eq!(*sleeps.borrow(), 2);

        // No launch method succeeded -> immediate failure.
        assert_eq!(wait_for_overlay_start(false, 10, 2, || true, || Ok(()), || panic!("no sleep")), Err(MissingShell::OverlayStart));

        // Process appeared then exited early -> immediate failure.
        let seq = RefCell::new(vec![true, false].into_iter());
        assert_eq!(
            wait_for_overlay_start(true, 10, 2, || seq.borrow_mut().next().unwrap_or(false), || Ok(()), || {}),
            Err(MissingShell::OverlayStart)
        );

        // Executable or task disappeared mid-start -> specific MissingShell error immediately.
        let check_seq = RefCell::new(vec![Ok(()), Err(MissingShell::OverlayTask)].into_iter());
        assert_eq!(
            wait_for_overlay_start(true, 10, 2, || false, || check_seq.borrow_mut().next().unwrap_or(Ok(())), || {}),
            Err(MissingShell::OverlayTask)
        );

        // Delayed startup past bounded poll window with intact shell -> DelayedPending (no false rollback).
        let sleeps = RefCell::new(0usize);
        assert_eq!(
            wait_for_overlay_start(true, 4, 2, || false, || Ok(()), || *sleeps.borrow_mut() += 1),
            Ok(StartupOutcome::DelayedPending)
        );
        assert_eq!(*sleeps.borrow(), 3);
    }
}
