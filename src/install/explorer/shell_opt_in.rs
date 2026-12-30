//! Pure rules for the opt-in "Skip Windows Explorer on logon" (`HKCU\...\Winlogon\Shell`) setting (also a test target).
use std::path::Path;

pub(crate) const HKCU_WINLOGON: &str = r"HKCU\Software\Microsoft\Windows NT\CurrentVersion\Winlogon";
pub(crate) const SKIP_EXPLORER_KEY: &str = r"HKLM\SOFTWARE\plugin-launcher";
pub(crate) const SKIP_EXPLORER_VAL: &str = "SkipExplorerShell";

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
        assert!(!should_apply_shell_opt_in(false, false));
        assert!(!should_apply_shell_opt_in(false, true));
        assert!(!should_apply_shell_opt_in(true, true));
        assert!(should_apply_shell_opt_in(true, false));
    }
}
