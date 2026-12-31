//! Pure verification and recovery rules for `rust-explorer`'s shell replacement setup (also a test target).
use std::path::Path;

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
    ExplorerRestored,
    ExplorerRestoredAfterUpgradeFailure(String),
}

/// Result of polling for `rs-shell.exe --overlay` startup after dispatching launch.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum StartupOutcome {
    Running,
    DelayedPending,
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

/// Runs upgrade recovery first when applicable, falling back to full Explorer rollback only if restoring the
/// previous working shell fails. Never returns `Ok` if cleanup/rollback reported any error.
pub(crate) fn run_recovery(
    plan: RecoveryPlan,
    restore_upgrade: impl FnOnce() -> Result<(), String>,
    rollback_fresh: impl FnOnce() -> Result<(), String>,
) -> Result<RecoveryOutcome, String> {
    match plan {
        RecoveryPlan::RollbackFresh => rollback_fresh().map(|()| RecoveryOutcome::ExplorerRestored),
        RecoveryPlan::RestoreUpgrade | RecoveryPlan::RestoreUpgradeElseRollback => match restore_upgrade() {
            Ok(()) => Ok(RecoveryOutcome::PreviousShellRestored),
            Err(up_err) => match rollback_fresh() {
                Ok(()) => Ok(RecoveryOutcome::ExplorerRestoredAfterUpgradeFailure(up_err)),
                Err(rb_err) => Err(format!("{up_err}; {rb_err}")),
            },
        },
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
    fn recovery_distinguishes_fresh_install_from_upgrade_and_partial_rollback() {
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

        // Fresh rollback skips upgrade restore.
        let out = run_recovery(
            RecoveryPlan::RollbackFresh,
            || panic!("fresh install must not run upgrade restore"),
            || Ok(()),
        );
        assert_eq!(out, Ok(RecoveryOutcome::ExplorerRestored));

        // Successful upgrade recovery preserves previous shell without running Explorer rollback.
        let out = run_recovery(
            RecoveryPlan::RestoreUpgrade,
            || Ok(()),
            || panic!("successful upgrade restore must not delete prior registrations"),
        );
        assert_eq!(out, Ok(RecoveryOutcome::PreviousShellRestored));

        // Failed upgrade restore falls back to Explorer rollback and retains the failure reason.
        let out = run_recovery(
            RecoveryPlan::RestoreUpgrade,
            || Err("prev exe missing".into()),
            || Ok(()),
        );
        assert_eq!(out, Ok(RecoveryOutcome::ExplorerRestoredAfterUpgradeFailure("prev exe missing".into())));

        // Partial rollback never reports success.
        let out = run_recovery(
            RecoveryPlan::RestoreUpgrade,
            || Err("prev exe missing".into()),
            || Err("task delete denied".into()),
        );
        assert_eq!(out, Err("prev exe missing; task delete denied".into()));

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
