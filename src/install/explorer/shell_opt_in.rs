//! Pure rules for the opt-in "Skip Windows Explorer on logon" (`HKCU\...\Winlogon\Shell`) setting (also a test target).
use std::path::Path;

pub(crate) const HKCU_WINLOGON: &str = r"HKCU\Software\Microsoft\Windows NT\CurrentVersion\Winlogon";
pub(crate) const SKIP_EXPLORER_KEY: &str = r"HKLM\SOFTWARE\plugin-launcher";
pub(crate) const SKIP_EXPLORER_VAL: &str = "SkipExplorerShell";
pub(crate) const SHELL_FALLBACK_KEY: &str = r"HKCU\Software\rs-shell";
pub(crate) const SHELL_FALLBACK_VAL: &str = "ShellFallback";

/// Builds the expanded absolute `REG_SZ` path to `rs-shell.exe`.
/// Rejects relative paths and unexpanded environment variables (like `%ProgramFiles%`), because Winlogon reads
/// `HKCU\...\Winlogon\Shell` as a literal `REG_SZ` path.
pub(crate) fn expanded_shell_path(rx_dir: &Path) -> Result<String, String> {
    let raw = rx_dir.to_string_lossy();
    if raw.trim().is_empty() || !rx_dir.is_absolute() || raw.contains('%') {
        return Err(format!("invalid shell directory (must be an expanded absolute path): {}", rx_dir.display()));
    }
    let path = rx_dir.join("rs-shell.exe");
    let text = path.to_string_lossy().into_owned();
    if text.contains('%') {
        return Err(format!("unexpanded variable in shell path: {text}"));
    }
    Ok(text)
}

/// True only when the user explicitly opted in AND no Group Policy pins the shell.
pub(crate) fn should_apply_shell_opt_in(opt_in: bool, gpo_managed: bool) -> bool {
    opt_in && !gpo_managed
}

/// True when uninstall has nothing left to undo (no snapshot, no executable, and no pending journal).
pub(crate) fn should_skip_uninstall(has_snapshot: bool, has_exe: bool, has_journal: bool) -> bool {
    !has_snapshot && !has_exe && !has_journal
}

/// Pure uninstall ordering check: `give_back` must succeed BEFORE `remove_state` or `remove_files` run,
/// so a failed Shell restore preserves state and binaries for retry.
#[cfg(test)]
fn run_uninstall_order(
    has_snapshot: &mut bool,
    has_exe: &mut bool,
    has_journal: &mut bool,
    mut give_back: impl FnMut() -> Result<(), String>,
) -> Result<(), String> {
    if should_skip_uninstall(*has_snapshot, *has_exe, *has_journal) {
        return Ok(());
    }
    give_back()?;
    *has_exe = false;
    *has_snapshot = false;
    *has_journal = false;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expanded_shell_path_accepts_absolute_expanded_dir() {
        let p = expanded_shell_path(Path::new(r"C:\Program Files\rust-explorer")).unwrap();
        assert_eq!(p, r"C:\Program Files\rust-explorer\rs-shell.exe");
        assert!(!p.contains('%'));
    }

    #[test]
    fn expanded_shell_path_rejects_relative_empty_and_unexpanded_env() {
        assert!(expanded_shell_path(Path::new("")).is_err());
        assert!(expanded_shell_path(Path::new("rust-explorer")).is_err());
        assert!(expanded_shell_path(Path::new(r"%ProgramFiles%\rust-explorer")).is_err());
        assert!(expanded_shell_path(Path::new(r"C:\%ProgramFiles%\rust-explorer")).is_err());
    }

    #[test]
    fn opt_in_is_off_by_default_and_blocked_by_gpo() {
        assert_eq!(HKCU_WINLOGON, r"HKCU\Software\Microsoft\Windows NT\CurrentVersion\Winlogon");
        assert_eq!(SKIP_EXPLORER_KEY, r"HKLM\SOFTWARE\plugin-launcher");
        assert_eq!(SKIP_EXPLORER_VAL, "SkipExplorerShell");
        assert_eq!(SHELL_FALLBACK_KEY, r"HKCU\Software\rs-shell");
        assert_eq!(SHELL_FALLBACK_VAL, "ShellFallback");
        assert!(!should_apply_shell_opt_in(false, false));
        assert!(!should_apply_shell_opt_in(false, true));
        assert!(!should_apply_shell_opt_in(true, true));
        assert!(should_apply_shell_opt_in(true, false));
    }

    #[test]
    fn uninstall_retry_preserves_state_until_shell_restore_succeeds() {
        let (mut snap, mut exe, mut journal) = (true, true, true);
        let mut attempts = 0usize;
        let first = run_uninstall_order(&mut snap, &mut exe, &mut journal, || {
            attempts += 1;
            Err("hive locked".into())
        });
        assert!(first.is_err());
        assert_eq!(attempts, 1);
        assert!(snap && exe && journal, "failed restore must keep snapshot, exe and journal for retry");

        let second = run_uninstall_order(&mut snap, &mut exe, &mut journal, || {
            attempts += 1;
            Ok(())
        });
        assert!(second.is_ok());
        assert_eq!(attempts, 2, "retry must call give_back again");
        assert!(!snap && !exe && !journal);
    }
}
