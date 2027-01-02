use crate::autostart::{autostart, claim_autostart, launch};
use crate::overlay::start_shell_explorer;
use crate::restarts::{Restarts, still_starting};
use crate::runtime::{DESKTOP_SWITCH_EVENT, RuntimeStart, RuntimeSupervisor, ensure_desktop_switch_event, runtime_available, start_app_runtime, wait_for_explorer_shell_clear};
use crate::{NO_WINDOW, quiet};
use std::{os::windows::process::CommandExt, path::{Path, PathBuf}, ptr, sync::atomic::{AtomicBool, Ordering::Relaxed}, thread, time::{Duration, Instant}};

static PARK_HOOKS_ACTIVE: AtomicBool = AtomicBool::new(false);
use windows_sys::{
    core::BOOL,
    Win32::{
        Foundation::{HWND, LPARAM, RECT},
        UI::{Input::KeyboardAndMouse::{MOD_NOREPEAT, RegisterHotKey}, WindowsAndMessaging::*},
    },
};

pub(crate) fn wide(s: &str) -> Vec<u16> { s.encode_utf16().chain([0]).collect() }

pub(crate) fn dir() -> PathBuf { std::env::current_exe().ok().and_then(|e| e.parent().map(|p| p.to_path_buf())).unwrap_or_default() }

fn program_files() -> PathBuf {
    PathBuf::from(std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".into()))
}

/// An exe next to us, else the one the topbar plugin installed (the rust-explorer plugin keeps only its own files in its folder).
pub(crate) fn find_exe(name: &str) -> PathBuf {
    let own = dir().join(name);
    if own.exists() { return own; }
    program_files().join("topbar").join(name)
}

/// Finds `rust-explorer.exe` next to `rs-shell.exe`, else in its Program Files folder, else in topbar's folder.
pub(crate) fn find_explorer(own_dir: &Path, program_files: &Path) -> Option<PathBuf> {
    [
        own_dir.join("rust-explorer.exe"),
        program_files.join("rust-explorer").join("rust-explorer.exe"),
        program_files.join("topbar").join("rust-explorer.exe"),
    ]
    .into_iter()
    .find(|p| p.is_file())
}

pub(crate) fn find_explorer_exe() -> Option<PathBuf> {
    find_explorer(&dir(), &program_files())
}

pub(crate) fn bar_hwnd() -> HWND { unsafe { FindWindowW(wide("topbar").as_ptr(), std::ptr::null()) } }

pub(crate) fn bar_up() -> bool { !bar_hwnd().is_null() }

/// The bar's program runs in this session, with its window or before it: it holds this mutex from its start to its end.
pub(crate) fn bar_running() -> bool { mutex_held(r"Local\topbar-single") }

fn mutex_held(name: &str) -> bool {
    use windows_sys::Win32::{Foundation::{CloseHandle, ERROR_ACCESS_DENIED, GetLastError}, System::Threading::{OpenMutexW, SYNCHRONIZATION_SYNCHRONIZE}};
    unsafe {
        let h = OpenMutexW(SYNCHRONIZATION_SYNCHRONIZE, 0, wide(name).as_ptr());
        if h.is_null() { return GetLastError() == ERROR_ACCESS_DENIED; } // an elevated bar may refuse us, but it is there
        CloseHandle(h);
        true
    }
}

/// Explorer is not the shell, so the dialogs it normally places (Windows' "How do you want to open this file?" chooser,
/// Properties, ...) can be created at (0,0) or off the monitor and get clipped (#191). Pull a shown top-level window back
/// inside its monitor when it sticks out. Small windows only, so a maximized or full-screen one is never touched.
unsafe fn keep_inside(h: HWND) {
    use windows_sys::Win32::Graphics::Gdi::{GetMonitorInfoW, MonitorFromWindow, MONITORINFO, MONITOR_DEFAULTTONEAREST, MONITOR_DEFAULTTONULL};
    unsafe {
        if h.is_null() || IsWindowVisible(h) == 0 || IsIconic(h) != 0 || IsZoomed(h) != 0 { return; }
        if GetAncestor(h, GA_ROOT) != h { return; } // top-level only: a child's rectangle is relative to its parent
        let mut r: RECT = std::mem::zeroed();
        if GetWindowRect(h, &mut r) == 0 || r.right <= r.left || r.bottom <= r.top { return; }
        // not on any monitor at all = parked there on purpose; a tool or no-activate window (bars, popups sliding in) is no dialog
        if MonitorFromWindow(h, MONITOR_DEFAULTTONULL).is_null() { return; }
        if GetWindowLongW(h, GWL_EXSTYLE) as u32 & (WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE) != 0 { return; }
        let mut mi: MONITORINFO = std::mem::zeroed();
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST), &mut mi) == 0 { return; }
        let a = mi.rcWork;
        if r.right - r.left > a.right - a.left || r.bottom - r.top > a.bottom - a.top { return; } // bigger than the screen: not a stray dialog
        let x = r.left.min(a.right - (r.right - r.left)).max(a.left);
        let y = r.top.min(a.bottom - (r.bottom - r.top)).max(a.top);
        if (x, y) != (r.left, r.top) {
            SetWindowPos(h, ptr::null_mut(), x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        }
    }
}

/// Keeps stray dialogs on screen for sessions without Explorer. A WinEvent hook, not a poll: nothing runs until a window
/// shows, and only that window is looked at. When `park_minimized` is true (shell mode), also parks minimized windows on
/// `EVENT_SYSTEM_MINIMIZESTART` and on `EVENT_OBJECT_SHOW` (windows created already minimized). Installed on its own
/// thread, which pumps the messages the hooks need and releases them via `UnhookWinEvent` on exit.
pub(crate) fn watch_stray_windows(park_minimized: bool) {
    use crate::watch::WinEventHook;
    unsafe extern "system" fn on_show(_hook: *mut std::ffi::c_void, _event: u32, h: HWND, id_object: i32, id_child: i32, _thread: u32, _time: u32) {
        if id_object == OBJID_WINDOW && id_child == CHILDID_SELF as i32 { unsafe { keep_inside(h) }; }
    }
    unsafe extern "system" fn on_show_shell(_hook: *mut std::ffi::c_void, _event: u32, h: HWND, id_object: i32, id_child: i32, _thread: u32, _time: u32) {
        if id_object == OBJID_WINDOW && id_child == CHILDID_SELF as i32 {
            unsafe {
                keep_inside(h);
                park_window(h);
            }
        }
    }
    unsafe extern "system" fn on_minimize(_hook: *mut std::ffi::c_void, _event: u32, h: HWND, id_object: i32, id_child: i32, _thread: u32, _time: u32) {
        if id_object == OBJID_WINDOW && id_child == CHILDID_SELF as i32 { unsafe { park_window(h) }; }
    }
    thread::spawn(move || unsafe {
        struct ActiveGuard(bool);
        impl Drop for ActiveGuard {
            fn drop(&mut self) {
                if self.0 { PARK_HOOKS_ACTIVE.store(false, Relaxed); }
            }
        }
        let show = WinEventHook::install(EVENT_OBJECT_SHOW, EVENT_OBJECT_SHOW, Some(if park_minimized { on_show_shell } else { on_show }));
        let min = park_minimized.then(|| WinEventHook::install(EVENT_SYSTEM_MINIMIZESTART, EVENT_SYSTEM_MINIMIZESTART, Some(on_minimize)));
        let active = park_minimized && show.is_some() && min.as_ref().is_some_and(Option::is_some);
        if park_minimized && !active {
            log(&format!("shell: WinEventHook install incomplete (show={} min={}); using periodic park fallback", show.is_some(), min.as_ref().is_some_and(Option::is_some)));
        }
        if active { PARK_HOOKS_ACTIVE.store(true, Relaxed); }
        let _guard = ActiveGuard(active);
        if show.is_none() && !min.as_ref().is_some_and(Option::is_some) { return; }
        let mut m: MSG = std::mem::zeroed();
        while winrust_common::msg::next(&mut m) { TranslateMessage(&m); DispatchMessageW(&m); }
    });
}

/// Parks one minimized window off-screen where Windows itself parks hidden minimized windows.
unsafe fn park_window(h: HWND) {
    unsafe {
        if !h.is_null() && IsWindowVisible(h) != 0 && IsIconic(h) != 0 {
            let mut r: RECT = std::mem::zeroed();
            GetWindowRect(h, &mut r);
            if r.left > -30000 { SetWindowPos(h, ptr::null_mut(), -32000, -32000, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE); }
        }
    }
}

/// A minimized window left on screen (or minimized before the hide setting was applied) shows as a caption stub on
/// the desktop: park it where Windows itself parks hidden minimized windows.
unsafe extern "system" fn park(h: HWND, _: LPARAM) -> BOOL {
    unsafe { park_window(h) };
    1
}

/// HKCU\Control Panel\Desktop\WallPaper through the registry API: `reg query` prints in the OEM code page, which garbled
/// non-ASCII paths (a Cyrillic user name), and REG_EXPAND_SZ came back unexpanded.
/// Shell mode only: without explorer's transcoder the system desktop paints only BMP (or clears it with "" in solid-color
/// mode). Next to Explorer (`--overlay`) the system wallpaper is never touched: Explorer shows the original itself.
pub(crate) fn set_wallpaper() {
    let arg = winrust_common::wallpaper::bmp(false).map_or_else(String::new, |p| p.to_string_lossy().into_owned());
    unsafe { SystemParametersInfoW(0x14, 0, wide(&arg).as_ptr() as _, 0) }; // SPI_SETDESKWALLPAPER
}

/// Appends a line to %LOCALAPPDATA%\rs-shell\log.txt: a shell has no console, so this is the only way to see what it did.
pub(crate) fn log(msg: &str) {
    use std::io::Write;
    let Ok(base) = std::env::var("LOCALAPPDATA") else { return };
    let dir = PathBuf::from(base).join("rs-shell");
    let _ = std::fs::create_dir_all(&dir);
    let t = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map_or(0, |d| d.as_secs());
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(dir.join("log.txt")) { let _ = writeln!(f, "[{t}] {msg}"); }
}

/// Winlogon shell-ready events signalled in real shell mode (never prefixed with `Local\`).
pub(crate) const WINLOGON_SHELL_EVENTS: [&str; 2] = ["msgina: ShellReadyEvent", "ShellDesktopSwitchEvent"];

pub(crate) fn is_safe_mode(clean_boot: i32) -> bool {
    clean_boot != 0
}

fn safe_mode() -> bool {
    is_safe_mode(unsafe { GetSystemMetrics(SM_CLEANBOOT) })
}

fn signal_events_with(names: &[&str], mut signal: impl FnMut(&str) -> bool) -> usize {
    names.iter().filter(|name| signal(name)).count()
}

/// Signals Winlogon that the shell has finished starting so the logon screen / startup sequence does not wait.
/// Called only in real shell mode (`run_shell`), never in `--overlay`.
fn signal_winlogon_shell_ready() {
    use windows_sys::Win32::{
        Foundation::CloseHandle,
        System::Threading::{EVENT_MODIFY_STATE, OpenEventW, SetEvent},
    };
    let n = signal_events_with(&WINLOGON_SHELL_EVENTS, |name| {
        if name == DESKTOP_SWITCH_EVENT {
            return ensure_desktop_switch_event();
        }
        unsafe {
            let h = OpenEventW(EVENT_MODIFY_STATE, 0, wide(name).as_ptr());
            if h.is_null() {
                return false;
            }
            let ok = SetEvent(h) != 0;
            CloseHandle(h);
            ok
        }
    });
    log(&format!("winlogon shell events signalled: {n}/{}", WINLOGON_SHELL_EVENTS.len()));
}

pub(crate) fn run_shell() {
    winrust_common::launch::detach_console();
    log("start");
    if safe_mode() {
        log("safe mode: starting explorer.exe as shell and exiting");
        start_shell_explorer();
        std::process::exit(0);
    }
    // Check topbar policy and executable presence before spawning ShellAppRuntime, rs-desktop, autostart, or RunOnce (#5233).
    if !bar_up() && !bar_running()
        && let Some((reason, persist)) = crate::overlay_boot::precheck_direct_shell_block()
    {
        fallback_to_explorer_and_exit(false, persist, &format!("shell: topbar skipped before desktop ({reason})"));
    }
    let rt_started_at = Instant::now();
    let initial_rt = start_app_runtime();
    watch_stray_windows(true); // Explorer is gone here: keep its dialogs on screen (#191) and park minimized stubs by event
    // without explorer a minimized window is drawn as a little caption stub on the desktop (apps started with
    // --minimized left grey rectangles over the icons): hide them, the bar lists the windows anyway
    let mut mm = MINIMIZEDMETRICS { cbSize: size_of::<MINIMIZEDMETRICS>() as u32, iWidth: 0, iHorzGap: 0, iVertGap: 0, iArrange: ARW_HIDE };
    unsafe { SystemParametersInfoW(SPI_SETMINIMIZEDMETRICS, mm.cbSize, &mut mm as *mut _ as _, 0) };
    // the desktop is blank without explorer: repaint the user's wallpaper (again below, once the session has settled)
    thread::spawn(set_wallpaper); // the first conversion takes a second or two; do not hold up autostart
    // the desktop first: with no explorer the screen stays black until it is up
    let desktop = find_explorer_exe().unwrap_or_else(|| dir().join("rust-explorer.exe"));
    // the rust-explorer desktop: class "Progman" (so Wallpaper Engine finds it), title "rs-desktop" (explorer's is "Program Manager")
    let desktop_up = || unsafe { !FindWindowW(wide("Progman").as_ptr(), wide("rs-desktop").as_ptr()).is_null() };
    log(&format!("desktop exe {} exists={} up={}", desktop.display(), desktop.exists(), desktop_up()));
    if desktop.exists() && !desktop_up() { let ok = winrust_common::launch::executable_args(&desktop, &["--desktop"]); log(&format!("desktop spawn (user token) -> {ok}")); }
    if !claim_autostart().handled {
        let list = autostart();
        log(&format!("autostart: {} entries", list.len()));
        for entry in list { launch(entry); }
    }
    crate::runonce::start_hkcu_run_once(true);
    thread::sleep(Duration::from_secs(4)); // topbar may already have been started by its own Run entry
    set_wallpaper();
    // Prefer the installed task, just like overlay mode. User-mode installs fall back to a direct launch.
    if !bar_running() {
        match crate::overlay_boot::start_topbar_fast() {
            crate::overlay_boot::TopbarStart::StartedOrRunning => {}
            crate::overlay_boot::TopbarStart::Skipped(reason) => {
                fallback_to_explorer_and_exit(false, should_persist_fallback(reason), &format!("shell: topbar skipped ({reason:?})"));
            }
            crate::overlay_boot::TopbarStart::SpawnFailed => {
                fallback_to_explorer_and_exit(false, true, "shell: topbar spawn failed");
            }
        }
    }
    let hotkeys = find_exe("reshell.exe"); // lives in topbar's folder, not ours
    if hotkeys.exists() { log(&format!("reshell spawn -> {:?}", quiet(&hotkeys).spawn().map(|_| ()))); }
    // Wait briefly for topbar to come up before dismissing the Winlogon logon screen.
    for _ in 0..30 {
        if bar_up() { break; }
        thread::sleep(Duration::from_millis(100));
    }
    signal_winlogon_shell_ready();
    // the supervisor runs on its own thread; this one owns the hotkeys (RegisterHotKey needs the thread's message loop)
    thread::spawn(move || supervise(initial_rt, rt_started_at));
    hotkey_loop();
}

/// Nothing the system accepted for a hotkey slot yet (a packed shortcut is at most 0x000F_FFFF: `Shortcut::pack` keeps
/// 4 bits of modifiers and 16 of virtual key).
pub(crate) const NEVER_APPLIED: u32 = u32::MAX;

/// Whether a hotkey slot whose last *accepted* shortcut is `applied` must try `want` again (`false` = the system already
/// holds that shortcut). `applied` is what `RegisterHotKey` accepted, never merely what was requested: when the overlay
/// starts next to an Explorer that is still the shell, Explorer holds Win+D and Win+E, so `RegisterHotKey` fails with
/// ERROR_HOTKEY_ALREADY_REGISTERED (1409, seen on Windows 11 26300). The overlay ends Explorer shortly after, so the 30 s
/// timer has to try again instead of treating the failed call as done (#1829).
pub(crate) fn wants_hotkey(applied: u32, want: u32) -> bool {
    applied != want
}

/// The state to keep after one try: the shortcut the system accepted (`ok`), else the one applied before, so the next
/// tick retries. A disabled shortcut needs no `RegisterHotKey` call and counts as accepted.
pub(crate) fn hotkey_applied(applied: u32, want: u32, ok: bool) -> u32 {
    if ok { want } else { applied }
}

/// Show desktop (default Win+D) and the file manager (Win+E) for sessions where Explorer is not the shell; the keys are the
/// configurable ones (rust-shortcuts) and follow a change at once. Never returns.
pub(crate) fn hotkey_loop() {
    use std::sync::atomic::{AtomicU32, Ordering::Relaxed};
    use winrust_common::shortcuts::{self as sc, Action};
    use windows_sys::Win32::{Foundation::{LPARAM, WPARAM, HWND as H}, System::LibraryLoader::GetModuleHandleW, UI::Input::KeyboardAndMouse::UnregisterHotKey};
    // what the system accepted per slot, not what was asked for: a failed RegisterHotKey stays pending and is retried on the
    // 30 s timer (once per slot per tick, no faster) until Explorer has let go of Win+D / Win+E
    static APPLIED: [AtomicU32; 2] = [const { AtomicU32::new(NEVER_APPLIED) }; 2];
    unsafe extern "system" fn proc(h: H, m: u32, w: WPARAM, l: LPARAM) -> isize {
        if m == winrust_common::shortcuts::msg() || m == WM_TIMER {
            winrust_common::shortcuts::reload();
            unsafe { sync(h) };
            return 0;
        }
        unsafe { DefWindowProcW(h, m, w, l) }
    }
    unsafe fn sync(h: H) {
        for (idx, (id, a)) in [(1, Action::ShellShowDesktop), (2, Action::ShellOpenFiles)].into_iter().enumerate() {
            let s = sc::get(a);
            let want = s.pack();
            let applied = APPLIED[idx].load(Relaxed);
            if !wants_hotkey(applied, want) {
                continue;
            }
            unsafe { UnregisterHotKey(h, id) };
            // a disabled shortcut needs no call; one still held elsewhere (Explorer while it is the shell) fails and is retried
            let ok = s.is_none() || unsafe { RegisterHotKey(h, id, s.mods | MOD_NOREPEAT, s.vk) } != 0;
            APPLIED[idx].store(hotkey_applied(applied, want, ok), Relaxed);
        }
    }
    unsafe {
        // a top-level window of our own: only those get the "shortcuts changed" broadcast
        let hi = GetModuleHandleW(ptr::null());
        let cls: Vec<u16> = "rs_shell_msg\0".encode_utf16().collect();
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), hInstance: hi, lpszClassName: cls.as_ptr(), ..std::mem::zeroed() });
        let win = CreateWindowExW(WS_EX_TOOLWINDOW, cls.as_ptr(), ptr::null(), WS_POPUP, 0, 0, 0, 0, ptr::null_mut(), ptr::null_mut(), hi, ptr::null());
        winrust_common::shortcuts::allow_broadcast(win as _);
        SetTimer(win, 1, 30_000, None);
        sync(win);
        let mut m: MSG = std::mem::zeroed();
        while winrust_common::msg::next(&mut m) {
            match (m.message == WM_HOTKEY).then_some(m.wParam) {
                Some(1) => winrust_common::desktop::toggle_shortcut(), // primary-only when the user opted in
                Some(2) => {
                    let fm = find_explorer_exe().unwrap_or_else(|| "explorer.exe".into());
                    let _ = quiet(fm).spawn();
                }
                _ => { TranslateMessage(&m); DispatchMessageW(&m); }
            }
        }
    }
}

/// Bounds the supervisor wait to 1 s when the minimized-window WinEvent hooks are not active so periodic `EnumWindows(park)` still runs.
pub(crate) fn park_poll_wait_ms(base_ms: u32, hooks_active: bool) -> u32 {
    if hooks_active { base_ms } else { base_ms.min(1_000) }
}

fn should_persist_fallback(reason: winrust_common::topbar_task::SkipReason) -> bool {
    matches!(reason, winrust_common::topbar_task::SkipReason::Disabled)
}

fn fallback_to_explorer_and_exit(restore_bar: bool, persist_fallback: bool, reason: &str) -> ! {
    // Hand the session to explorer and clear any custom Winlogon\Shell. Only set ShellFallback=1 on
    // persistent failures/disabled policy so a transient pause or Task Scheduler glitch does not stick.
    if restore_bar {
        let _ = quiet(find_exe("topbar.exe")).arg("--restore").creation_flags(NO_WINDOW).status();
    }
    let desk_ok = crate::desktop_restore::stop_rs_desktop();
    if persist_fallback {
        let _ = winrust_common::reg::set_dword(r"HKCU\Software\rs-shell", "ShellFallback", 1);
    }
    let r = winrust_common::proc::start_shell_explorer_fallback();
    let confirmed = r.is_ok() && crate::desktop_restore::wait_for_explorer_shell_and_tray(Duration::from_secs(10));
    log(&format!("explorer fallback shell started -> {:?} desktop_stopped={desk_ok} confirmed={confirmed}", r.as_ref().map(|_| ())));
    log(&format!("{reason}, {}", crate::desktop_restore::recovery_label(confirmed)));
    signal_winlogon_shell_ready();
    std::process::exit(0);
}

/// Keeps topbar and `ShellAppRuntime.exe` alive via `WaitForMultipleObjects` on their process handles (0% CPU at rest
/// and instant recovery when accessible; bounded 1 s fallback if `topbar.exe` is elevated and refuses `SYNCHRONIZE`
/// under UIPI). If topbar will not stay up, hands the session to explorer.exe and ends the shell.
pub(crate) fn supervise(initial_rt: RuntimeStart, rt_started_at: Instant) {
    use crate::watch::{ProcHandle, StopEvent, plan::{BarAction, ShellWaitInput, WaitOutcome, shell_wait_ms, step_bar}, sync_runtime_handle, sync_window_handle, wait_handles};
    let (mut bar, mut misses, mut missing) = (Restarts::new(Instant::now()), 0u32, None);
    let stop = StopEvent::new();
    let (mut bar_h, mut rt_h): (Option<ProcHandle>, Option<ProcHandle>) = (None, None);
    let mut runtime_sup = RuntimeSupervisor::from_initial(initial_rt, rt_started_at);
    unsafe { EnumWindows(Some(park), 0) };
    loop {
        let lent_now = winrust_common::settings::explorer_lent();
        let released = runtime_sup.observe_lent(lent_now);
        if !lent_now && released && !wait_for_explorer_shell_clear() {
            log("shell: explorer shell window still active after Settings release");
        }
        let now = Instant::now();
        if !lent_now {
            runtime_sup.tick(now);
        }
        let bar_state = sync_window_handle(&mut bar_h, bar_hwnd());
        let rt_state = if runtime_available() && !lent_now {
            Some(sync_runtime_handle(&mut rt_h))
        } else {
            rt_h = None;
            None
        };
        let mut extra = Vec::with_capacity(2);
        let bar_idx = bar_h.as_ref().map(|h| { extra.push(h.raw()); extra.len() });
        let rt_idx = rt_h.as_ref().map(|h| { extra.push(h.raw()); extra.len() });
        let hooks_active = PARK_HOOKS_ACTIVE.load(Relaxed);
        let wait_ms = park_poll_wait_ms(
            shell_wait_ms(ShellWaitInput {
                bar: bar_state,
                runtime: rt_state,
                explorer_lent: lent_now,
                rt_retry_ms: runtime_sup.next_retry_ms(now, lent_now),
                misses,
            }),
            hooks_active,
        );
        let outcome = wait_handles(stop.as_ref(), &extra, wait_ms);
        if !hooks_active || !PARK_HOOKS_ACTIVE.load(Relaxed) {
            unsafe { EnumWindows(Some(park), 0) };
        }
        let handle_exited = matches!(outcome, WaitOutcome::Signaled(idx) if Some(idx) == bar_idx);
        let rt_exited = matches!(outcome, WaitOutcome::Signaled(idx) if Some(idx) == rt_idx);
        if handle_exited { bar_h = None; }
        if rt_exited { rt_h = None; runtime_sup.note_exited(); }
        let lent_after = winrust_common::settings::explorer_lent();
        let released_after = runtime_sup.observe_lent(lent_after);
        if !lent_after {
            if released_after && !wait_for_explorer_shell_clear() {
                log("shell: explorer shell window still active after Settings release");
            }
            runtime_sup.tick(Instant::now());
        }
        let up_now = bar_up();
        if up_now {
            missing = None;
        } else if !handle_exited {
            let since = *missing.get_or_insert_with(Instant::now);
            if still_starting(since, Instant::now(), bar_running) {
                misses = misses.saturating_add(1).min(6);
                continue;
            }
        }
        match step_bar(up_now, handle_exited, &mut misses, 6, || bar.allow(Instant::now())) {
            BarAction::Ok | BarAction::Wait => {}
            BarAction::Respawn => {
                missing = None;
                match crate::overlay_boot::start_topbar_fast() {
                    crate::overlay_boot::TopbarStart::StartedOrRunning => {}
                    crate::overlay_boot::TopbarStart::Skipped(reason) => {
                        fallback_to_explorer_and_exit(false, should_persist_fallback(reason), &format!("shell: topbar skipped ({reason:?})"));
                    }
                    crate::overlay_boot::TopbarStart::SpawnFailed => {
                        fallback_to_explorer_and_exit(false, true, "shell: topbar spawn failed");
                    }
                }
                unsafe { EnumWindows(Some(park), 0) };
            }
            BarAction::RestoreAndExit => {
                fallback_to_explorer_and_exit(true, true, "shell: topbar keeps dying");
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use winrust_common::shortcuts::{Action, NONE};

    #[test]
    fn safe_mode_detects_clean_boot_values() {
        assert!(!is_safe_mode(0));
        assert!(is_safe_mode(1)); // Fail-safe boot
        assert!(is_safe_mode(2)); // Fail-safe with network boot
    }

    #[test]
    fn winlogon_shell_events_have_no_local_prefix_and_signal_all() {
        assert_eq!(WINLOGON_SHELL_EVENTS, ["msgina: ShellReadyEvent", "ShellDesktopSwitchEvent"]);
        for name in WINLOGON_SHELL_EVENTS {
            assert!(!name.starts_with(r"Local\"), "must not have Local\\ prefix: {name}");
            assert!(!name.starts_with(r"Global\"), "must not have Global\\ prefix: {name}");
        }
        let mut seen = Vec::new();
        let n = signal_events_with(&WINLOGON_SHELL_EVENTS, |name| {
            seen.push(name.to_string());
            true
        });
        assert_eq!(n, 2);
        assert_eq!(seen, WINLOGON_SHELL_EVENTS);
    }

    #[test]
    fn a_hotkey_explorer_still_holds_is_retried_until_it_takes() {
        let win_e = Action::ShellOpenFiles.default().pack();
        let mut applied = NEVER_APPLIED;
        // overlay start while Explorer is the shell and holds Win+E: RegisterHotKey fails with error 1409
        assert!(wants_hotkey(applied, win_e));
        applied = hotkey_applied(applied, win_e, false);
        assert_eq!(applied, NEVER_APPLIED, "a failed call must not be remembered as applied");
        // every 30 s tick keeps trying while Explorer runs ...
        for _ in 0..3 {
            assert!(wants_hotkey(applied, win_e), "still pending");
            applied = hotkey_applied(applied, win_e, false);
        }
        // ... and once Explorer has ended, the next tick registers it and the slot then stays quiet
        assert!(wants_hotkey(applied, win_e));
        applied = hotkey_applied(applied, win_e, true);
        assert!(!wants_hotkey(applied, win_e));
        // a shortcut the user changes is tried at once
        let win_d = Action::ShellShowDesktop.default().pack();
        assert!(wants_hotkey(applied, win_d));
        // turning it off unregisters without a RegisterHotKey call (ok) and is not retried
        let off = NONE.pack();
        assert!(wants_hotkey(applied, off));
        applied = hotkey_applied(applied, off, true);
        assert!(!wants_hotkey(applied, off));
        // turning it back on is tried again
        assert!(wants_hotkey(applied, win_e));
        // a shortcut another program now owns keeps its pending state instead of being dropped
        assert_eq!(hotkey_applied(win_e, win_d, false), win_e);
        assert!(wants_hotkey(hotkey_applied(win_e, win_d, false), win_d));
    }

    #[test]
    fn only_disabled_skip_persists_shell_fallback() {
        use winrust_common::topbar_task::SkipReason;
        assert!(should_persist_fallback(SkipReason::Disabled));
        assert!(!should_persist_fallback(SkipReason::Paused));
        assert!(!should_persist_fallback(SkipReason::Inaccessible));
    }

    #[test]
    fn park_poll_wait_only_caps_when_hooks_are_inactive() {
        assert_eq!(park_poll_wait_ms(u32::MAX, true), u32::MAX);
        assert_eq!(park_poll_wait_ms(3_000, true), 3_000);
        assert_eq!(park_poll_wait_ms(u32::MAX, false), 1_000);
        assert_eq!(park_poll_wait_ms(500, false), 500);
    }
}
