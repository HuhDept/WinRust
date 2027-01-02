//! Full Explorer shell replacement for rust-explorer (used only when topbar is installed).
use super::*;

/// Whether rust-explorer currently has the full shell overlay installed.
pub(crate) fn rx_shell_replaced() -> bool {
    rx_dir().join("rs-shell.exe").is_file()
        || !matches!(AUTO_RESTART_SHELL.load(trim_read), Ok(None))
        || rx_journal_file().is_file()
}

/// Whether installing rust-explorer with the given topbar presence will replace Explorer as the Windows shell.
pub(crate) fn rx_will_replace_shell(topbar_present: bool) -> bool {
    topbar_present
}

/// Stops `rs-shell.exe` (waiting for exit so its watchdog cannot respawn `topbar.exe`) and
/// terminates `rust-explorer.exe --desktop` in the current interactive session without starting
/// Explorer yet, so `bar_uninstall()` can stop `topbar.exe` before Explorer creates a new tray.
pub(crate) fn rx_stop_shell_overlay() -> Result<(), String> {
    if !rx_shell_replaced() {
        return Ok(());
    }
    let service_restore = restore_service_trim();
    let auto_restart_restore = AUTO_RESTART_SHELL.restore(trim_read, trim_write, remove_dword);
    if matches!(auto_restart_restore, Ok(false)) && rx_dir().join("rs-shell.exe").is_file() {
        WARN.lock().unwrap().push(MISSING_AUTO_RESTART_BACKUP.get().into());
    }
    let saved_sid = winrust_common::reg::get_text(RX_STATE, RX_USER_SID);
    let session_sid = init().ok().map(|s| s.sid.as_str());
    let target_sid = folder_backup::resolve_target_sid(saved_sid.as_deref(), &export_sids(), session_sid);
    if let Some(ref sid) = target_sid {
        let _ = ensure_user_hive_loaded(sid);
        clear_user_switches(sid);
    }
    if let Some(sid) = session_sid.filter(|s| target_sid.as_deref() != Some(*s)) {
        clear_user_switches(sid);
    }
    // Stop the logon task first, then restore HKCU\...\Winlogon\Shell before launching Explorer.
    let _ = crate::task::stop("rs-overlay");
    let _ = crate::task::delete("rs-overlay");
    let j = rx_journal();
    let journal_restore = match &j {
        Ok(j) => j.give_back(),
        Err(e) => Err(e.clone()),
    };
    let clear_restore = clear_all_our_winlogon_shells();
    let shell_restore = match (journal_restore, clear_restore) {
        (Ok(()), Ok(())) => Ok(()),
        (Err(e), Ok(())) | (Ok(()), Err(e)) => Err(e),
        (Err(e1), Err(e2)) => Err(format!("{e1}; {e2}")),
    };
    let _ = run("taskkill", &["/f", "/im", "rs-shell.exe"]);
    let mut rs_alive = !winrust_common::proc::pids("rs-shell.exe").is_empty();
    for _ in 0..20 {
        if !rs_alive {
            break;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
        rs_alive = !winrust_common::proc::pids("rs-shell.exe").is_empty();
    }
    let rs_stop = if rs_alive {
        Err("rs-shell.exe did not exit before stopping topbar".into())
    } else {
        Ok(())
    };
    // Stop rs-desktop (Progman) in the current interactive session before Explorer starts (#5485, #5563).
    let desktop_stop = if rs_stop.is_ok() {
        let mut sess = 0u32;
        let cur_sess = unsafe {
            windows_sys::Win32::System::RemoteDesktop::ProcessIdToSessionId(std::process::id(), &mut sess) != 0
        }.then_some(sess).filter(|&s| s != 0);
        if cur_sess.is_none() {
            Err("could not determine interactive session id to stop rs-desktop".into())
        } else {
            winrust_common::proc::kill_desktop_checked(&rx_dir().join("rust-explorer.exe"), cur_sess, target_sid.as_deref()).map(|_| ())
        }
    } else {
        Ok(())
    };
    let stop_ok = rs_stop.is_ok() && desktop_stop.is_ok();
    let mut errs = Vec::new();
    for r in [auto_restart_restore.map(|_| ()), shell_restore, rs_stop, desktop_stop, service_restore] {
        if let Err(e) = r {
            errs.push(e);
        }
    }
    if should_remove_overlay_files(stop_ok) {
        let _ = fs::remove_file(rx_dir().join("rs-shell.exe"));
        let _ = fs::remove_file(rx_lnk());
    }
    let shell_gone = !rx_dir().join("rs-shell.exe").is_file();
    if errs.is_empty() && shell_gone {
        match retire_upgrade_backup() {
            Ok(RetryCleanup::Cleared) => {
                let _ = remove_dword(RX_SETUP_PENDING);
            }
            Ok(RetryCleanup::RetiredPendingSweep(e)) => {
                soft("upgrade backup", Err(e));
                let _ = remove_dword(RX_SETUP_PENDING);
            }
            Err(e) => errs.push(e),
        }
    }
    if let Ok(j) = &j {
        j.finish_if(errs.is_empty() && shell_gone);
    }
    if !errs.is_empty() {
        return Err(errs.join("; "));
    }
    Ok(())
}

/// Tears down the shell overlay while keeping rust-explorer.exe and its folder bindings intact,
/// then ensures Windows Explorer owns the shell.
#[allow(dead_code)]
pub(crate) fn rx_disable_shell_overlay() -> Result<(), String> {
    rx_stop_shell_overlay()?;
    winrust_common::settings::ensure_explorer_shell();
    Ok(())
}

/// Whether Windows Explorer's primary `Shell_TrayWnd` is visible and, when auto-hide is OFF, actually on-screen.
pub(crate) fn native_tray_visible() -> bool {
    use windows_sys::Win32::Foundation::{HWND, RECT};
    use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MONITOR_DEFAULTTONEAREST, MONITORINFO, MonitorFromWindow};
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetWindowRect, IsWindowVisible};

    const ABM_GETSTATE: u32 = 4;
    const ABS_AUTOHIDE: usize = 1;
    #[repr(C)]
    struct AppBarData {
        cb_size: u32,
        hwnd: HWND,
        callback_msg: u32,
        edge: u32,
        rc: RECT,
        lparam: isize,
    }
    #[link(name = "shell32")]
    unsafe extern "system" {
        fn SHAppBarMessage(msg: u32, data: *mut AppBarData) -> usize;
    }

    let winrust_common::settings::ShellTray::Valid(h) = winrust_common::settings::find_shell_tray_wnd() else {
        return false;
    };
    let visible = unsafe { IsWindowVisible(h) != 0 };
    if !visible {
        return false;
    }
    let mut r = RECT { left: 0, top: 0, right: 0, bottom: 0 };
    if unsafe { GetWindowRect(h, &mut r) } == 0 {
        return false;
    }
    let mon = unsafe { MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST) };
    let mut mi = MONITORINFO {
        cbSize: size_of::<MONITORINFO>() as u32,
        rcMonitor: RECT { left: 0, top: 0, right: 0, bottom: 0 },
        rcWork: RECT { left: 0, top: 0, right: 0, bottom: 0 },
        dwFlags: 0,
    };
    if mon.is_null() || unsafe { GetMonitorInfoW(mon, &mut mi) } == 0 {
        return false;
    }
    let mut ab = AppBarData {
        cb_size: size_of::<AppBarData>() as u32,
        hwnd: h,
        callback_msg: 0,
        edge: 0,
        rc: RECT { left: 0, top: 0, right: 0, bottom: 0 },
        lparam: 0,
    };
    let auto_hide = unsafe { SHAppBarMessage(ABM_GETSTATE, &mut ab) } & ABS_AUTOHIDE != 0;
    is_tray_on_screen(
        visible,
        auto_hide,
        [r.left, r.top, r.right, r.bottom],
        [mi.rcMonitor.left, mi.rcMonitor.top, mi.rcMonitor.right, mi.rcMonitor.bottom],
    )
}

/// Reveals Explorer's verified `Shell_TrayWnd` and broadcasts `TaskbarCreated` when `topbar --restore`
/// ran before Explorer finished initializing its taskbar window.
pub(crate) fn show_native_tray_and_announce() {
    use windows_sys::Win32::UI::WindowsAndMessaging::{
        HWND_BROADCAST, RegisterWindowMessageW, SMTO_ABORTIFHUNG, SW_SHOWNA, SendMessageTimeoutW, ShowWindow,
    };
    for h in winrust_common::settings::find_shell_tray_wnds_excluding(std::ptr::null_mut()) {
        if !h.is_null() {
            unsafe { ShowWindow(h, SW_SHOWNA) };
        }
    }
    let msg: Vec<u16> = "TaskbarCreated".encode_utf16().chain([0]).collect();
    let tb = unsafe { RegisterWindowMessageW(msg.as_ptr()) };
    if tb != 0 {
        unsafe { SendMessageTimeoutW(HWND_BROADCAST, tb, 0, 0, SMTO_ABORTIFHUNG, 500, std::ptr::null_mut()) };
    }
}

/// Warning shown for rust-explorer when topbar is not installed or selected (folder-replacement-only mode).
pub(crate) fn rx_folder_only_warn() -> &'static str {
    tr!("installer.folder_only_warning")
}
