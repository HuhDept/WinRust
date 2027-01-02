//! Pure recovery-verification rules for `uninstall topbar` while keeping `rust-explorer`.

/// Ensures `uninstall topbar` never reports clean success when overlay teardown failed,
/// `topbar` failed to exit, Explorer failed to reclaim the shell, or the taskbar stayed hidden.
pub(crate) fn verify_native_shell_recovery(
    overlay_res: Result<(), String>,
    restore_res: Result<(), String>,
    explorer_ready: bool,
    tray_visible: bool,
) -> Result<(), String> {
    let mut errs = Vec::new();
    if let Err(e) = overlay_res {
        errs.push(e);
    }
    if let Err(e) = restore_res {
        errs.push(e);
    }
    if !explorer_ready {
        errs.push("Windows Explorer did not reclaim the shell; close or restart rs-desktop/explorer.exe and retry uninstall topbar".into());
    } else if !tray_visible {
        errs.push("native Windows taskbar did not become visible; wait for Explorer to finish starting and retry uninstall topbar".into());
    }
    if errs.is_empty() { Ok(()) } else { Err(errs.join("; ")) }
}

/// Removes `rs-shell.exe` and its shortcut only when overlay and `rs-desktop` shutdown succeeded
/// so retries still detect `rx_shell_replaced() == true`.
#[allow(dead_code)]
pub(crate) fn should_remove_overlay_files(stop_ok: bool) -> bool {
    stop_ok
}

/// Checks whether the restored native taskbar is genuinely visible on-screen (not merely `WS_VISIBLE`
/// while parked off-screen or collapsed to a 2 px strip when auto-hide is OFF).
pub(crate) fn is_tray_on_screen(
    visible: bool,
    auto_hide: bool,
    tray_rect: [i32; 4],
    monitor_rect: [i32; 4],
) -> bool {
    if !visible {
        return false;
    }
    let [tl, tt, tr, tb] = tray_rect;
    if tr <= tl || tb <= tt {
        return false;
    }
    if auto_hide {
        return true;
    }
    let [ml, mt, mr, mb] = monitor_rect;
    let iw = tr.min(mr) - tl.max(ml);
    let ih = tb.min(mb) - tt.max(mt);
    iw >= 100 && ih >= 20
}

/// Resolves a waited `topbar.exe --restore` launch outcome without spawning a duplicate copy on timeout.
pub(crate) fn resolve_restore_outcome(
    outcome: winrust_common::launch::SessionWaitOutcome,
    fallback: impl FnOnce() -> Result<(), String>,
) -> Result<(), String> {
    match outcome {
        winrust_common::launch::SessionWaitOutcome::Exited => Ok(()),
        winrust_common::launch::SessionWaitOutcome::TimedOut => {
            Err("topbar.exe --restore timed out; close any running topbar.exe and retry uninstall topbar".into())
        }
        winrust_common::launch::SessionWaitOutcome::NotLaunched => fallback(),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::Cell;

    #[test]
    fn restore_outcome_never_duplicates_on_timeout() {
        use winrust_common::launch::SessionWaitOutcome;
        let called = Cell::new(false);
        assert_eq!(resolve_restore_outcome(SessionWaitOutcome::Exited, || { called.set(true); Ok(()) }), Ok(()));
        assert!(!called.get());

        let err = resolve_restore_outcome(SessionWaitOutcome::TimedOut, || { called.set(true); Ok(()) }).unwrap_err();
        assert!(err.contains("timed out"));
        assert!(!called.get(), "timeout must never spawn a duplicate restore process");

        assert_eq!(resolve_restore_outcome(SessionWaitOutcome::NotLaunched, || { called.set(true); Ok(()) }), Ok(()));
        assert!(called.get());

        let fallback_err = resolve_restore_outcome(SessionWaitOutcome::NotLaunched, || Err("spawn failed".into())).unwrap_err();
        assert_eq!(fallback_err, "spawn failed");
    }

    #[test]
    fn fallback_restore_only_retries_on_not_launched() {
        use winrust_common::launch::SessionWaitOutcome;
        let attempts = Cell::new(0u32);
        assert_eq!(
            resolve_restore_outcome(SessionWaitOutcome::Exited, || { attempts.set(attempts.get() + 1); Ok(()) }),
            Ok(())
        );
        assert_eq!(attempts.get(), 0);

        let timeout_err = resolve_restore_outcome(SessionWaitOutcome::TimedOut, || {
            attempts.set(attempts.get() + 1);
            Ok(())
        }).unwrap_err();
        assert!(timeout_err.contains("timed out"));
        assert_eq!(attempts.get(), 0, "fallback must not spawn a duplicate restore on TimedOut");

        assert_eq!(
            resolve_restore_outcome(SessionWaitOutcome::NotLaunched, || { attempts.set(attempts.get() + 1); Ok(()) }),
            Ok(())
        );
        assert_eq!(attempts.get(), 1, "fallback must run once on NotLaunched");
    }

    #[test]
    fn verify_native_shell_recovery_and_tray_bounds() {
        assert_eq!(verify_native_shell_recovery(Ok(()), Ok(()), true, true), Ok(()));
        assert!(should_remove_overlay_files(true));
        assert!(!should_remove_overlay_files(false));

        let stop_fail = verify_native_shell_recovery(
            Err("rust-explorer --desktop (pid 42): did not exit (wait=0x102)".into()),
            Ok(()),
            false,
            false,
        ).unwrap_err();
        assert!(stop_fail.contains("did not exit"));
        assert!(stop_fail.contains("did not reclaim the shell"));

        let hidden_tray = verify_native_shell_recovery(Ok(()), Err("restore failed".into()), true, false).unwrap_err();
        assert!(hidden_tray.contains("restore failed"));
        assert!(hidden_tray.contains("did not become visible"));

        assert!(is_tray_on_screen(true, false, [0, 775, 1520, 823], [0, 0, 1520, 823]));
        assert!(!is_tray_on_screen(true, false, [0, 821, 1520, 869], [0, 0, 1520, 823]));
        assert!(is_tray_on_screen(true, true, [0, 821, 1520, 869], [0, 0, 1520, 823]));
        assert!(!is_tray_on_screen(false, true, [0, 775, 1520, 823], [0, 0, 1520, 823]));
    }
}
