//! Pure verification rules for `rust-explorer`'s shell replacement setup (also a test target).
use std::path::Path;

/// How the installer configured `rs-shell.exe` to start at logon.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum LaunchMode {
    DirectShell,
    OverlayTask,
    OverlayRun,
}

/// Which required shell component is missing or misconfigured after install.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum MissingShell {
    Executable,
    DirectShellBinding,
    OverlayTask,
    OverlayRun,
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

/// Pure install-outcome check: returns whether rollback must restore the prior shell setup.
#[cfg(test)]
fn needs_rollback(verify_ok: bool, touched_shell: bool) -> bool {
    !verify_ok && touched_shell
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn rollback_runs_only_after_shell_changes_began() {
        assert!(needs_rollback(false, true));
        assert!(!needs_rollback(false, false));
        assert!(!needs_rollback(true, true));
    }
}
