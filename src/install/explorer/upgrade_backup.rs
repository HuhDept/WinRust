//! Snapshot and recovery for `rust-explorer` upgrades so failed updates preserve the previous working shell.
use super::*;

pub(super) struct PriorShell {
    kind: InstallKind,
    sid: String,
    exe_backups: Vec<(PathBuf, PathBuf)>,
    shell_val: Option<(String, String)>,
    task_xml: Option<String>,
    run_val: Option<(String, String)>,
    replace_explorer: Option<(String, String)>,
    auto_restart: Option<u32>,
    mode: Option<LaunchMode>,
}

fn restore_if_changed<T: PartialEq>(
    current: Result<T, String>,
    expected: &T,
    errs: &mut Vec<String>,
    restore: impl FnOnce() -> Result<(), String>,
) {
    match current {
        Ok(cur) if cur == *expected => {}
        Ok(_) => if let Err(e) = restore() { errs.push(e); },
        Err(e) => errs.push(e),
    }
}

impl PriorShell {
    /// Captures the currently installed executables and launch registrations before stopping or replacing files.
    pub(super) fn capture(sid: &str, kind: InstallKind) -> Result<Self, String> {
        if kind == InstallKind::Fresh {
            return Ok(Self {
                kind,
                sid: sid.to_string(),
                exe_backups: Vec::new(),
                shell_val: None,
                task_xml: None,
                run_val: None,
                replace_explorer: None,
                auto_restart: None,
                mode: None,
            });
        }
        let wl_key = i18n::reg::for_user(HKCU_WINLOGON, sid);
        let run_key = i18n::reg::for_user(RUN_KEY, sid);
        let switch_key = i18n::reg::for_user(RX_SWITCH, sid);
        let shell_val = reg_get(&wl_key, "Shell")?;
        let task_xml = crate::task::task_xml("rs-overlay")?;
        let run_val = reg_get(&run_key, "rs-overlay")?;
        let replace_explorer = reg_get(&switch_key, "ReplaceExplorer")?;
        let auto_restart = trim_read(AUTO_RESTART_SHELL.target)?;
        let sh = rx_dir().join("rs-shell.exe");
        let sh_str = sh.to_string_lossy();
        let mode = if !sh.is_file() {
            None
        } else if shell_val.as_ref().is_some_and(|(_, v)| folder_backup::is_our_shell_value(v, &sh_str)) {
            Some(LaunchMode::DirectShell)
        } else if verify_overlay_task(sid, &sh) {
            Some(LaunchMode::OverlayTask)
        } else if run_val.as_ref().is_some_and(|(_, v)| matches_overlay_run_value(v, &sh)) {
            Some(LaunchMode::OverlayRun)
        } else {
            None
        };
        let mut exe_backups = Vec::new();
        for n in ["rust-explorer.exe", "rs-shell.exe"] {
            let live = rx_dir().join(n);
            if live.is_file() {
                let bak = rx_dir().join(format!("{n}.prev-{}", std::process::id()));
                if let Err(e) = fs::copy(&live, &bak) {
                    for (_, p) in &exe_backups {
                        let _ = fs::remove_file(p);
                    }
                    return Err(format!("{}: {e}", bak.display()));
                }
                exe_backups.push((live, bak));
            }
        }
        Ok(Self {
            kind,
            sid: sid.to_string(),
            exe_backups,
            shell_val,
            task_xml,
            run_val,
            replace_explorer,
            auto_restart,
            mode,
        })
    }

    pub(super) fn has_prior_shell(&self) -> bool {
        self.kind == InstallKind::Upgrade
            && self.mode.is_some()
            && self.exe_backups.iter().any(|(live, _)| live.file_name().is_some_and(|n| n == "rs-shell.exe"))
    }

    /// Restores the captured prior executables and registrations without deleting existing working shell state.
    pub(super) fn restore(&self, auto_restart_written: bool) -> Result<StartupOutcome, String> {
        let mut errs = Vec::new();
        for n in ["rs-shell.exe", "rust-explorer.exe"] {
            if let Err(e) = kill_and_confirm(&rx_dir().join(n)) {
                errs.push(e);
            }
        }
        for (live, bak) in &self.exe_backups {
            if let Err(e) = put(bak, live) {
                errs.push(e);
            }
        }
        let wl_key = i18n::reg::for_user(HKCU_WINLOGON, &self.sid);
        restore_if_changed(reg_get(&wl_key, "Shell"), &self.shell_val, &mut errs, || match &self.shell_val {
            Some((ty, data)) => reg_add_typed(&wl_key, "Shell", ty, data),
            None => clear_user_our_winlogon_shell(&self.sid),
        });
        restore_if_changed(crate::task::task_xml("rs-overlay"), &self.task_xml, &mut errs, || match &self.task_xml {
            Some(xml) => crate::task::register_xml("rs-overlay", xml, Some(&self.sid)),
            None => crate::task::stop_if_present("rs-overlay")
                .and_then(|()| crate::task::delete_if_present("rs-overlay")),
        });
        let run_key = i18n::reg::for_user(RUN_KEY, &self.sid);
        restore_if_changed(reg_get(&run_key, "rs-overlay"), &self.run_val, &mut errs, || match &self.run_val {
            Some((ty, data)) => reg_add_typed(&run_key, "rs-overlay", ty, data),
            None => reg_del_val(&run_key, "rs-overlay"),
        });
        let switch_key = i18n::reg::for_user(RX_SWITCH, &self.sid);
        restore_if_changed(reg_get(&switch_key, "ReplaceExplorer"), &self.replace_explorer, &mut errs, || match &self.replace_explorer {
            Some((ty, data)) => reg_add_typed(&switch_key, "ReplaceExplorer", ty, data),
            None => reg_del_val(&switch_key, "ReplaceExplorer"),
        });
        if auto_restart_written {
            restore_if_changed(trim_read(AUTO_RESTART_SHELL.target), &self.auto_restart, &mut errs, || match self.auto_restart {
                Some(val) => trim_write(AUTO_RESTART_SHELL.target, val),
                None => remove_dword(AUTO_RESTART_SHELL.target),
            });
        }
        join_errors(errs)?;
        let mode = self.mode.ok_or_else(|| "no prior working WinRust shell registration to restore".to_string())?;
        let sh = rx_dir().join("rs-shell.exe");
        verify_active_shell(&self.sid, &sh, mode)?;
        let dispatched = dispatch_overlay(&sh, mode == LaunchMode::OverlayTask);
        confirm_overlay_started(&self.sid, &sh, mode, dispatched, 10)
    }

    pub(super) fn cleanup_backups(&self) -> Result<(), String> {
        let mut errs = Vec::new();
        for (_, bak) in &self.exe_backups {
            if let Err(e) = remove_file_if_present(bak) {
                errs.push(e);
            }
        }
        join_errors(errs)
    }
}
