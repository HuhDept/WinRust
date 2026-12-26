//! Pure install decisions for starting `rs-shell --overlay` and enabling `ReplaceExplorer`.

/// Whether `rx_install` should set `HKCU\Software\rs-shell\ReplaceExplorer = 1`.
/// Always enabled on a fresh install, a repair where `rust-explorer.exe` was missing, or when the
/// switch is absent; preserved on an in-place update if the user explicitly set it to `0`.
pub(crate) fn should_enable_replace_explorer(first_setup: bool, exe_present_before: bool, current_switch: Option<u32>) -> bool {
    first_setup || !exe_present_before || current_switch.is_none()
}

/// Starts `rs-shell --overlay` with the desktop user's normal token:
/// 1. Scheduled task (`rs-overlay`) when registered.
/// 2. Direct session-user launch (`launch::executable_args`) — works even when the `.lnk` shortcut
///    could not be created or Explorer is not the shell.
/// 3. Last resort: `explorer.exe <rs-overlay.lnk>` when the shortcut exists.
pub(crate) fn start_overlay_with(
    task_ok: bool,
    sh_exists: bool,
    lnk_exists: bool,
    run_task: impl FnOnce() -> bool,
    launch_exe: impl FnOnce() -> bool,
    launch_lnk: impl FnOnce() -> bool,
) -> bool {
    if task_ok && run_task() {
        return true;
    }
    if sh_exists && launch_exe() {
        return true;
    }
    lnk_exists && launch_lnk()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn replace_explorer_is_enabled_on_fresh_install_or_missing_exe_and_preserved_on_update() {
        // Fresh install always enables ReplaceExplorer, even if a stale 0 existed in HKCU.
        assert!(should_enable_replace_explorer(true, false, Some(0)));
        assert!(should_enable_replace_explorer(true, false, None));
        // Repair/reinstall when rust-explorer.exe was missing (even if AutoRestartShell snapshot existed).
        assert!(should_enable_replace_explorer(false, false, Some(0)));
        // Update when switch is missing enables it.
        assert!(should_enable_replace_explorer(false, true, None));
        // In-place update preserves an explicit user choice of 0 or 1.
        assert!(!should_enable_replace_explorer(false, true, Some(0)));
        assert!(!should_enable_replace_explorer(false, true, Some(1)));
    }

    #[test]
    fn start_overlay_prefers_task_then_direct_exe_then_shortcut() {
        // Scheduled task succeeds -> neither fallback runs.
        assert!(start_overlay_with(true, true, true, || true, || panic!("exe"), || panic!("lnk")));

        // Scheduled task fails -> direct user-token launch runs and shortcut fallback is skipped.
        let mut tried_exe = false;
        assert!(start_overlay_with(
            true, true, true,
            || false,
            || { tried_exe = true; true },
            || panic!("lnk should not run when direct launch succeeds"),
        ));
        assert!(tried_exe);

        // Task was not registered and shortcut failed to create -> direct exe launch still starts overlay.
        assert!(start_overlay_with(false, true, false, || panic!("task"), || true, || panic!("lnk")));

        // Direct launch fails -> falls back to shortcut only when it exists.
        let mut tried_lnk = false;
        assert!(start_overlay_with(false, true, true, || false, || false, || { tried_lnk = true; true }));
        assert!(tried_lnk);
        assert!(!start_overlay_with(false, true, false, || false, || false, || panic!("missing lnk")));
    }
}
