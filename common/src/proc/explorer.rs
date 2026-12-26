//! Windows Explorer shell and folder-host detection and lifecycle helpers.
use super::{cmdline, cmdline_handle, exe_path, kill, kill_wait, pids, same_session, split_exe};
use std::{ptr::null_mut, thread, time::{Duration, Instant}};
use windows_sys::Win32::{
    Foundation::{CloseHandle, HWND, WAIT_OBJECT_0},
    System::Threading::{OpenProcess, PROCESS_SYNCHRONIZE, QueryFullProcessImageNameW, TerminateProcess, WaitForSingleObject},
    UI::WindowsAndMessaging::{FindWindowExW, GetShellWindow, GetWindowThreadProcessId, PostMessageW},
};

/// Undocumented `WM_USER + 436`: asks Explorer's `Shell_TrayWnd` to exit cleanly (the same message as
/// Ctrl+Shift+Right-Click -> Exit Explorer), so Winlogon does not treat exit as a crash and respawn it
/// even if `AutoRestartShell` has not been re-read yet.
const WM_EXIT_EXPLORER: u32 = 0x05B4;
const GRACEFUL_EXIT_MS: u32 = 800;
const FORCE_KILL_WAIT_MS: u32 = 500;

/// Whether the token names the explorer.exe executable (its last path element, with or without `.exe`).
fn is_explorer(exe: &str) -> bool {
    let name = exe.rsplit(['\\', '/']).next().unwrap_or(exe);
    name.eq_ignore_ascii_case("explorer.exe") || name.eq_ignore_ascii_case("explorer")
}

/// Whether `rest` contains only simple shell switches (no path, comma, or colon).
fn is_shell_args(rest: &str) -> bool {
    rest.split_whitespace().all(|tok| {
        tok.strip_prefix('/').is_some_and(|name| !name.is_empty() && !name.contains([',', '\\', '/', ':', '"']))
    })
}

/// An explorer.exe started with no path: the one that runs as the shell. Folder windows (started with a path) and the COM host
/// (`/factory ... -Embedding`) are other explorer.exe processes and must stay while their window is open.
fn is_shell_cmdline(c: &str) -> bool {
    split_exe(c).is_some_and(|(exe, rest)| is_explorer(exe) && is_shell_args(rest))
}

/// An explorer.exe that is not the shell: a folder window (a path, `/e,`, `/select,`) or the COM host a folder open starts
/// (`/factory,{...} -Embedding`). Windows starts one process per such command, and the process outlives its window when
/// the window is closed from outside (#1957).
fn is_folder_host_cmdline(c: &str) -> bool {
    split_exe(c).is_some_and(|(exe, rest)| is_explorer(exe) && !is_shell_args(rest))
}

/// Whether `path` is the real Windows `explorer.exe` under `%SystemRoot%`.
fn is_windows_explorer_path(path: &str) -> bool {
    let root = std::env::var("SystemRoot").unwrap_or_else(|_| r"C:\Windows".into());
    path.eq_ignore_ascii_case(&format!(r"{}\explorer.exe", root.trim_end_matches('\\')))
}

/// Whether `pid` is such a folder host: the real `%SystemRoot%\explorer.exe` whose command line is not the shell's.
pub fn is_folder_host(pid: u32) -> bool {
    exe_path(pid).is_some_and(|p| is_windows_explorer_path(&p)) && cmdline(pid).is_some_and(|c| is_folder_host_cmdline(&c))
}

/// Verifies `pid` is a Windows folder host and terminates it using the same process handle (no PID-reuse race).
pub fn kill_folder_host(pid: u32) -> bool {
    unsafe {
        let h = OpenProcess(0x0411, 0, pid); // TERMINATE | QUERY_INFORMATION | VM_READ
        if h.is_null() {
            return false;
        }
        let (mut b, mut n) = ([0u16; 520], 520u32);
        let ok = QueryFullProcessImageNameW(h, 0, b.as_mut_ptr(), &mut n) != 0
            && is_windows_explorer_path(&String::from_utf16_lossy(&b[..n as usize]))
            && cmdline_handle(h).is_some_and(|c| is_folder_host_cmdline(&c));
        if ok {
            TerminateProcess(h, 1);
        }
        CloseHandle(h);
        ok
    }
}

/// PID of the process that currently owns the Windows desktop shell window (`GetShellWindow`).
fn shell_window_pid() -> Option<u32> {
    let h = unsafe { GetShellWindow() };
    if h.is_null() {
        return None;
    }
    let mut pid = 0u32;
    unsafe { GetWindowThreadProcessId(h, &mut pid) };
    (pid != 0).then_some(pid)
}

/// Pure selection of shell `explorer.exe` PIDs in the current session:
/// - Any `explorer.exe` PID owning `GetShellWindow()` is always the active desktop shell, even if its command line
///   cannot be read or carries an unexpected switch.
/// - Any other `explorer.exe` PID is included only when its command line matches a shell launch (never folder windows
///   or `/factory,{...} -Embedding` COM hosts).
fn select_shell_explorers(
    explorer_pids: &[u32],
    shell_owner: Option<u32>,
    mut cmdline_of: impl FnMut(u32) -> Option<String>,
) -> Vec<u32> {
    let mut out = Vec::new();
    for &pid in explorer_pids {
        if shell_owner == Some(pid) || cmdline_of(pid).is_some_and(|c| is_shell_cmdline(&c)) {
            if !out.contains(&pid) {
                out.push(pid);
            }
        }
    }
    out
}

/// Pids of the explorer.exe processes in this session that are a shell.
pub fn shell_explorers() -> Vec<u32> {
    let session_explorers: Vec<u32> = pids("explorer.exe").into_iter().filter(|&p| same_session(p)).collect();
    select_shell_explorers(&session_explorers, shell_window_pid(), cmdline)
}

/// Finds Explorer's own `Shell_TrayWnd` owned by `pid` (never topbar's own `Shell_TrayWnd`).
fn tray_window_of(pid: u32) -> HWND {
    let cls: Vec<u16> = "Shell_TrayWnd\0".encode_utf16().collect();
    let mut h = null_mut();
    loop {
        h = unsafe { FindWindowExW(null_mut(), h, cls.as_ptr(), std::ptr::null()) };
        if h.is_null() {
            return null_mut();
        }
        let mut owner = 0u32;
        unsafe { GetWindowThreadProcessId(h, &mut owner) };
        if owner == pid {
            return h;
        }
    }
}

/// Pure stop sequence for a shell Explorer: request a clean shell exit first when it owns a `Shell_TrayWnd`,
/// then fall back to `TerminateProcess` when it has no tray window or does not exit in time.
fn stop_explorer_with(
    has_tray: bool,
    post_exit: impl FnOnce() -> bool,
    wait_exit: impl FnOnce() -> bool,
    force_kill: impl FnOnce() -> bool,
) -> bool {
    if has_tray && post_exit() && wait_exit() {
        return true;
    }
    force_kill()
}

fn wait_for_exit(pid: u32, sync_handle: *mut std::ffi::c_void, timeout_ms: u32) -> bool {
    if !sync_handle.is_null() {
        return unsafe { WaitForSingleObject(sync_handle, timeout_ms) == WAIT_OBJECT_0 };
    }
    let deadline = Instant::now() + Duration::from_millis(timeout_ms as u64);
    while Instant::now() < deadline {
        if !pids("explorer.exe").contains(&pid) {
            return true;
        }
        thread::sleep(Duration::from_millis(50));
    }
    !pids("explorer.exe").contains(&pid)
}

fn stop_shell_explorer(pid: u32) -> bool {
    let tray = tray_window_of(pid);
    let sync = if !tray.is_null() { unsafe { OpenProcess(PROCESS_SYNCHRONIZE, 0, pid) } } else { null_mut() };
    let stopped = stop_explorer_with(
        !tray.is_null(),
        || unsafe { PostMessageW(tray, WM_EXIT_EXPLORER, 0, 0) != 0 },
        || wait_for_exit(pid, sync, GRACEFUL_EXIT_MS),
        || kill_wait(pid, FORCE_KILL_WAIT_MS),
    );
    if !sync.is_null() {
        unsafe { CloseHandle(sync) };
    }
    stopped
}

/// How many shell Explorers were ended.
pub fn kill_shell_explorers() -> usize {
    shell_explorers().into_iter().filter(|&p| stop_shell_explorer(p)).count()
}

/// Starts Explorer as the shell with the user's normal token. From an elevated caller (the installer's uninstall, the bar)
/// that is the session's own token (`launch`): under the old `runas /trustlevel` one Explorer was a shell that never showed
/// a Store app, so after uninstalling WinRust Start and Settings did not open until a restart.
pub fn start_shell_explorer() -> std::io::Result<()> {
    // rs-shell's stand-in shell (#242) would keep the shell window and stop Explorer from taking the desktop (#498)
    pids("ShellAppRuntime.exe").into_iter().for_each(kill);
    crate::launch::executable_args(std::path::Path::new(r"C:\Windows\explorer.exe"), &[])
        .then_some(())
        .ok_or_else(|| std::io::Error::other("explorer.exe was not started"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_bare_explorer_is_the_shell() {
        assert!(is_shell_cmdline(r"C:\Windows\explorer.exe"));
        assert!(is_shell_cmdline(r"C:\WINDOWS\Explorer.EXE"));
        assert!(is_shell_cmdline(r#""C:\Windows\explorer.exe""#));
        assert!(is_shell_cmdline(r#""C:\Windows\EXPLORER.EXE" /NoUACCheck "#));
        assert!(is_shell_cmdline(r"C:\Windows\Explorer.EXE /NOUACCHECK"));
        assert!(is_shell_cmdline(r"explorer /NoUACCheck"));
        assert!(is_shell_cmdline(r"C:\Windows\explorer.exe /LOADSAVEDWINDOWS"));
        assert!(is_shell_cmdline(r"C:\Windows\explorer.exe /NoUACCheck /LOADSAVEDWINDOWS"));
        assert!(is_shell_cmdline(r"C:\Windows\explorer.exe /SomeNewSwitch"));
        assert!(!is_shell_cmdline(r"C:\Windows\explorer.exe C:\Users"));
        assert!(!is_shell_cmdline(r"C:\Windows\explorer.exe /factory,{5BD95610-9434-43C2-886C-57852CC8A120} -Embedding"));
        assert!(!is_shell_cmdline(r"C:\Windows\explorer.exe /idlist,:1234:5678"));
        assert!(!is_shell_cmdline(r"C:\Windows\explorer.exe /e,C:\Users"));
        assert!(!is_shell_cmdline(r"C:\Windows\explorer.exe /root,C:\Users"));
        assert!(!is_shell_cmdline(r"C:\Windows\explorer.exe /select,C:\Users\a.txt"));
        assert!(!is_shell_cmdline(r#"C:\Windows\explorer.exe /select,"C:\Users\a b.txt""#));
        assert!(!is_shell_cmdline(r"C:\Windows\explorer.exe ms-settings:"));
        assert!(!is_shell_cmdline(r"C:\Windows\explorer.exe -Embedding"));
    }

    #[test]
    fn folder_hosts_are_explorer_processes_that_are_not_the_shell() {
        assert!(is_folder_host_cmdline(r"C:\Windows\explorer.exe /factory,{75dff2b7-6936-4c06-a8bb-676a7b00b24b} -Embedding"));
        assert!(is_folder_host_cmdline(r#""C:\Windows\explorer.exe" /factory,{5BD95610-9434-43C2-886C-57852CC8A120} -Embedding"#));
        assert!(is_folder_host_cmdline(r"C:\Windows\explorer.exe C:\Users"));
        assert!(is_folder_host_cmdline(r"C:\Windows\explorer.exe /e,C:\Users"));
        assert!(is_folder_host_cmdline(r"C:\Windows\explorer.exe /select,C:\Users\a.txt"));
        assert!(!is_folder_host_cmdline(r"C:\Windows\explorer.exe"));
        assert!(!is_folder_host_cmdline(r"C:\Windows\explorer.exe /NoUACCheck"));
        assert!(!is_folder_host_cmdline(r"C:\Program Files\Not Explorer\myexplorer.exe C:\Users"));
        assert!(!is_folder_host_cmdline(r"C:\Windows\notepad.exe C:\Users"));
    }

    #[test]
    fn shell_window_owner_is_selected_even_without_cmdline_or_with_unrecognized_flags() {
        let explorer_pids = [100, 200, 300, 400];
        let picked = select_shell_explorers(&explorer_pids, Some(100), |pid| match pid {
            100 => None, // PEB/cmdline blocked by AV or elevation mismatch
            200 => Some(r"C:\Windows\explorer.exe C:\Users".into()),
            300 => Some(r"C:\Windows\explorer.exe /factory,{75dff2b7-6936-4c06-a8bb-676a7b00b24b} -Embedding".into()),
            400 => Some(r"C:\Windows\Explorer.EXE /NOUACCHECK".into()),
            _ => None,
        });
        assert_eq!(picked, vec![100, 400]);

        // Unexpected flag on the GetShellWindow() owner is still caught, while folder/COM hosts stay untouched.
        let picked2 = select_shell_explorers(&[100, 200], Some(100), |pid| match pid {
            100 => Some(r"C:\Windows\explorer.exe -FutureShellFlag".into()),
            200 => Some(r"C:\Windows\explorer.exe /select,C:\foo.txt".into()),
            _ => None,
        });
        assert_eq!(picked2, vec![100]);
    }

    #[test]
    fn non_explorer_shell_window_owner_is_never_selected() {
        // ShellAppRuntime.exe or rust-explorer.exe owning GetShellWindow() is not in explorer_pids.
        let picked = select_shell_explorers(&[200, 300], Some(999), |pid| match pid {
            200 => Some(r"C:\Windows\explorer.exe C:\Users".into()),
            300 => Some(r"C:\Windows\explorer.exe /factory,{5BD95610-9434-43C2-886C-57852CC8A120} -Embedding".into()),
            _ => None,
        });
        assert!(picked.is_empty());
    }

    #[test]
    fn stop_explorer_prefers_graceful_exit_and_falls_back_to_force_kill() {
        // Clean tray exit succeeds -> never calls force_kill.
        let mut forced = false;
        assert!(stop_explorer_with(true, || true, || true, || { forced = true; true }));
        assert!(!forced);

        // Tray exit times out -> falls back to force_kill.
        let mut forced = false;
        assert!(stop_explorer_with(true, || true, || false, || { forced = true; true }));
        assert!(forced);

        // PostMessage fails -> skips wait and falls back to force_kill.
        let mut waited = false;
        let mut forced = false;
        assert!(stop_explorer_with(true, || false, || { waited = true; true }, || { forced = true; true }));
        assert!(!waited && forced);

        // No tray window -> skips post/wait and falls back to force_kill; reports false if kill denied.
        let mut posted = false;
        assert!(!stop_explorer_with(false, || { posted = true; true }, || true, || false));
        assert!(!posted);
    }

    #[test]
    fn detects_live_shell_explorer_read_only() {
        // Read-only check on the current desktop: never terminates anything.
        if let Some(owner) = shell_window_pid() {
            if pids("explorer.exe").contains(&owner) && same_session(owner) {
                assert!(shell_explorers().contains(&owner), "live shell explorer PID {owner} must be detected");
            }
        }
    }
}
