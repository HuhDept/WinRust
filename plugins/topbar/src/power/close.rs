use super::*;
const EXPLORER_WAIT_TICKS: usize = 100;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) struct SavedProc {
    pub(super) exe: PathBuf,
    pub(super) arg: &'static str,
}

#[derive(Debug, PartialEq, Eq)]
pub(super) enum CloseOutcome {
    Closed,
    RolledBack,
}

pub(super) trait CloseEnv {
    fn explorer_ready(&mut self) -> bool;
    fn stop_overlay(&mut self) -> Vec<SavedProc>;
    fn release_host(&mut self);
    fn stop_desktop(&mut self) -> Vec<SavedProc>;
    fn start_explorer(&mut self) -> bool;
    fn sleep_tick(&mut self);
    fn cleanup_failed_explorer(&mut self);
    fn respawn(&mut self, procs: &[SavedProc]);
    fn restore_host(&mut self);
    fn close_window(&mut self);
}

pub(super) fn close_bar_with(env: &mut impl CloseEnv, wait_ticks: usize) -> CloseOutcome {
    if env.explorer_ready() {
        let _ = env.stop_overlay();
        env.close_window();
        return CloseOutcome::Closed;
    }
    let overlay = env.stop_overlay();
    env.release_host();
    let desktop = env.stop_desktop();
    let mut ready = false;
    if env.start_explorer() {
        let mut hits = 0usize;
        for i in 0..wait_ticks {
            if env.explorer_ready() {
                hits += 1;
                if hits >= 2 || i + 1 == wait_ticks {
                    ready = true;
                    break;
                }
            } else {
                hits = 0;
            }
            if i + 1 < wait_ticks {
                env.sleep_tick();
            }
        }
    }
    if ready {
        env.close_window();
        CloseOutcome::Closed
    } else {
        env.cleanup_failed_explorer();
        env.respawn(&desktop);
        env.respawn(&overlay);
        env.restore_host();
        CloseOutcome::RolledBack
    }
}

fn wait_exit(pids: &[u32], max: std::time::Duration) {
    use windows_sys::Win32::System::Threading::{PROCESS_SYNCHRONIZE, WaitForSingleObject};
    let start = std::time::Instant::now();
    for &pid in pids {
        let left = max.saturating_sub(start.elapsed());
        if left.is_zero() {
            break;
        }
        unsafe {
            let h = OpenProcess(PROCESS_SYNCHRONIZE, 0, pid);
            if !h.is_null() {
                WaitForSingleObject(h, left.as_millis() as u32);
                CloseHandle(h);
            }
        }
    }
}

fn cmdline_rest<'a>(cmdline: &'a str, exe_path: Option<&str>) -> Option<&'a str> {
    let trimmed = cmdline.trim();
    if trimmed.is_empty() {
        return None;
    }
    if trimmed.starts_with('"') {
        return winrust_common::proc::split_exe(trimmed).filter(|(exe, _)| !exe.is_empty()).map(|(_, rest)| rest);
    }
    if let Some(path) = exe_path {
        let len = path.len();
        if trimmed.get(..len).is_some_and(|p| p.eq_ignore_ascii_case(path)) {
            let after = &trimmed[len..];
            if after.is_empty() || after.starts_with(char::is_whitespace) {
                return Some(after.trim());
            }
        }
    }
    winrust_common::proc::split_exe(trimmed).filter(|(exe, _)| !exe.is_empty()).map(|(_, rest)| rest)
}

/// Returns the supervisor argument for a running `rs-shell.exe` command line (`Some("--overlay")` or `Some("")` for
/// direct Winlogon shell mode), ignoring short-lived CLI commands (`--dry-run`, `--enable`, `--disable`).
pub(super) fn rs_shell_supervisor_arg(cmdline: &str, exe_path: Option<&str>) -> Option<&'static str> {
    let rest = cmdline_rest(cmdline, exe_path)?.trim();
    if rest.is_empty() {
        return Some("");
    }
    match winrust_common::proc::split_exe(rest) {
        Some(("--overlay", "")) => Some("--overlay"),
        _ => None,
    }
}

pub(super) fn saved_proc_args(arg: &'static str) -> Vec<&'static str> {
    if arg.is_empty() { Vec::new() } else { vec![arg] }
}

fn stop_rs_shell_supervisors() -> Vec<SavedProc> {
    use winrust_common::proc;
    let mut pids = Vec::new();
    let mut saved: Vec<SavedProc> = Vec::new();
    for p in proc::pids("rs-shell.exe") {
        let path = proc::exe_path(p);
        let Some(arg) = proc::cmdline(p).and_then(|c| rs_shell_supervisor_arg(&c, path.as_deref())) else {
            continue;
        };
        pids.push(p);
        if let Some(exe) = path.map(PathBuf::from)
            && !saved.iter().any(|s| s.arg == arg && s.exe.to_string_lossy().eq_ignore_ascii_case(&exe.to_string_lossy()))
        {
            saved.push(SavedProc { exe, arg });
        }
        proc::kill(p);
    }
    wait_exit(&pids, std::time::Duration::from_secs(3));
    saved
}

fn stop_with_arg(exe: &str, arg: &'static str) -> Vec<SavedProc> {
    use winrust_common::proc;
    let pids: Vec<u32> = proc::pids(exe).into_iter().filter(|&p| proc::cmdline(p).is_some_and(|c| c.contains(arg))).collect();
    let mut saved: Vec<SavedProc> = Vec::new();
    for &p in &pids {
        if let Some(path) = proc::exe_path(p).map(PathBuf::from)
            && !saved.iter().any(|s| s.exe.to_string_lossy().eq_ignore_ascii_case(&path.to_string_lossy())) {
                saved.push(SavedProc { exe: path, arg });
            }
        proc::kill(p);
    }
    wait_exit(&pids, std::time::Duration::from_secs(3));
    saved
}

struct RealCloseEnv {
    bar: HWND,
}

impl CloseEnv for RealCloseEnv {
    fn explorer_ready(&mut self) -> bool {
        winrust_common::settings::explorer_ready()
    }
    fn stop_overlay(&mut self) -> Vec<SavedProc> {
        stop_rs_shell_supervisors()
    }
    fn release_host(&mut self) {
        unsafe { SendMessageW(self.bar, CLOSE_HOST, 0, 0); }
    }
    fn stop_desktop(&mut self) -> Vec<SavedProc> {
        stop_with_arg("rust-explorer.exe", "--desktop")
    }
    fn start_explorer(&mut self) -> bool {
        use winrust_common::{proc, settings};
        let mut stale = proc::pids("ShellAppRuntime.exe");
        stale.extend(proc::shell_explorers());
        stale.iter().copied().for_each(proc::kill);
        wait_exit(&stale, std::time::Duration::from_secs(3));
        settings::mark_autostart_done();
        proc::start_shell_explorer().is_ok()
    }
    fn sleep_tick(&mut self) {
        thread::sleep(std::time::Duration::from_millis(100));
    }
    fn cleanup_failed_explorer(&mut self) {
        use winrust_common::proc;
        let stale = proc::shell_explorers();
        stale.iter().copied().for_each(proc::kill);
        wait_exit(&stale, std::time::Duration::from_secs(2));
    }
    fn respawn(&mut self, procs: &[SavedProc]) {
        for p in procs {
            let args = saved_proc_args(p.arg);
            let _ = winrust_common::launch::executable_args(&p.exe, &args);
        }
    }
    fn restore_host(&mut self) {
        CLOSING.store(false, std::sync::atomic::Ordering::Release);
        unsafe { SendMessageW(self.bar, CLOSE_HOST, 1, 0); }
    }
    fn close_window(&mut self) {
        unsafe { PostMessageW(self.bar, WM_CLOSE, 0, 0); }
    }
}

/// "Close the bar" (#302): releases our tray host and desktop so Explorer can take over the shell,
/// verifies Explorer is actually ready, and rolls back to WinRust if starting Explorer fails or times out.
pub(crate) fn close_bar() {
    if CLOSING.swap(true, std::sync::atomic::Ordering::AcqRel) {
        return;
    }
    let bar = BAR.load(Relaxed);
    // Only an explicit Yes may hand the shell back. No is the default even
    // when the user confirms a menu selection with a repeated Enter key.
    let prompt = tr!("topbar.close_the_winrust_bar_and_restore_the_wi");
    let answer = unsafe {
        MessageBoxW(bar as HWND, wide(prompt).as_ptr(), wide("WinRust").as_ptr(),
            MB_YESNO | MB_ICONWARNING | MB_DEFBUTTON2 | MB_SETFOREGROUND)
    };
    if answer != IDYES || crate::fly::PREVIEW.load(Relaxed) {
        CLOSING.store(false, std::sync::atomic::Ordering::Release);
        return;
    }
    let started = crate::shared::spawn(move || {
        let mut env = RealCloseEnv { bar: bar as HWND };
        let _ = close_bar_with(&mut env, EXPLORER_WAIT_TICKS);
    });
    if !started {
        CLOSING.store(false, std::sync::atomic::Ordering::Release);
    }
}
