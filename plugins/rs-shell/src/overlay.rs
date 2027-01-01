use crate::autostart::{
    AUTOSTART_DONE, autostart, claim_autostart, expected_autostart, fallback_commands, same_session, store,
    missing_autostart, record_running, session_value, start_night_light,
};
use crate::desktop_restore::{ensure_explorer_shell, recovery_label, restore_native_taskbars_if_topbar_backup, show_native_taskbars};
use crate::overlay_boot::{Handoff, TopbarStart, claim_supervisor, desktop_window, start_topbar_fast};
use crate::restarts::{PAUSE, Restarts, still_starting};
use crate::schedule;
use crate::shell::{bar_running, bar_up, dir, find_exe, find_explorer_exe, hotkey_loop, log, watch_stray_windows};
use winrust_common::topbar_task::{DisabledPolicy, disabled_policy};
use crate::{NO_WINDOW, quiet};
use std::{
    os::windows::process::CommandExt,
    path::PathBuf,
    thread,
    time::{Duration, Instant},
};
use winrust_common::reg;

/// `rs-shell --overlay`: runs next to explorer.exe, which stays the real shell (Win+D / Win+E / wallpaper / Run keys are
/// its job). Starts topbar and the rust-explorer desktop on top of it and keeps the bar alive. Started from the user's
/// Run key, so it can live in a folder the user owns (Windows stopped starting our own shell at logon).
/// The rust-explorer plugin's "replace Explorer" switch (HKCU\Software\rs-shell\ReplaceExplorer = 1).
pub(crate) fn replace_on() -> bool {
    winrust_common::reg::get_dword(r"HKCU\Software\rs-shell", "ReplaceExplorer") == Some(1)
}

/// Wallpaper/desktop organisers need Explorer's actual shell, not a second Progman
/// painted over it. NativeDesktop overrides replacement AND suppresses our desktop.
/// Keeping Explorer alive alone would still leave two competing desktop surfaces.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct DesktopPolicy {
    pub(crate) replace: bool,
    pub(crate) custom_desktop: bool,
}

impl DesktopPolicy {
    pub(crate) fn new(replace: bool, native: bool) -> Self {
        Self { replace: replace && !native, custom_desktop: !native }
    }
}

/// Ends the Explorer that runs as the shell (started without arguments). Folder windows (started with a path) and the COM
/// host (`/factory ... -Embedding`) are other explorer.exe processes and keep running.
fn kill_shell_explorer() {
    let n = winrust_common::proc::kill_shell_explorers();
    log(&format!("explorer shell stopped: {n}"));
}

/// Store apps (Settings, Calculator) need the immersive shell services Explorer hosted (#242). ShellAppRuntime provides them
/// without an Explorer shell and must run with the desktop user's normal token: an elevated copy breaks UWP COM activation.
pub(crate) fn start_app_runtime() {
    if winrust_common::settings::explorer_shell() { return; } // any other shell window (the topbar's, our desktop's) hosts no Store apps
    let Some(root) = std::env::var_os("SystemRoot") else { return };
    let runtime = PathBuf::from(root).join(r"System32\ShellAppRuntime.exe");
    if !runtime.exists() || winrust_common::proc::pids("ShellAppRuntime.exe").into_iter().any(same_session) { return; }
    winrust_common::settings::suppress_runtime_run();
    log(&format!("ShellAppRuntime spawn (user token) -> {}", winrust_common::launch::executable_args(&runtime, &[])));
}

/// Gives the user Explorer back (with a normal, not elevated, token: the shell must never run elevated).
pub(crate) fn start_shell_explorer() {
    let r = winrust_common::proc::start_shell_explorer();
    log(&format!("explorer shell started -> {:?}", r.map(|_| ())));
}

/// Use the same desktop-session launcher as other WinRust programs: inheriting
/// an elevated overlay's token can break packaged shell experiences.
fn start_native_explorer() {
    let started = winrust_common::launch::program(r"C:\Windows\explorer.exe");
    log(&format!("native explorer start requested: {started}"));
}

pub(crate) fn overlay() {
    winrust_common::launch::detach_console();
    if !claim_supervisor() {
        log("overlay already running: duplicate start skipped");
        return;
    }
    let policy = DesktopPolicy::new(replace_on(), reg::get_dword(r"HKCU\Software\rs-shell", "NativeDesktop") == Some(1));
    let replace = policy.replace;
    log(&format!("overlay start (replace explorer: {replace}, native desktop: {})", !policy.custom_desktop));
    if !policy.custom_desktop && winrust_common::proc::shell_explorers().is_empty() {
        start_native_explorer();
    }
    // Explorer kept as the shell: it must be up before the bar and our desktop (each waits for it too), or it never becomes the
    // shell; and the watch below must not count the waiting bar as one that keeps dying
    if !replace {
        let t = Instant::now();
        let ok = winrust_common::settings::wait_for_explorer(Duration::from_secs(45));
        log(&format!("explorer shell {} after {} s", if ok { "up" } else { "not up" }, t.elapsed().as_secs()));
    }
    if replace { watch_stray_windows(false); } // Explorer is ended below: keep its dialogs on screen (#191)
    let wp = thread::spawn(|| winrust_common::wallpaper::bmp(false)); // the BMP the desktop window paints; the system wallpaper stays Explorer's
    start_night_light();
    schedule::apply(); // the Night Light schedule saved in rust-settings (#1831), also at logon
    let mut supervise_bar = true;
    match start_topbar_fast() {
        TopbarStart::StartedOrRunning => {}
        TopbarStart::Skipped(reason) => {
            log(&format!("overlay: topbar skipped ({reason:?})"));
            match disabled_policy(replace) {
                DisabledPolicy::KeepDesktopOnly => {
                    let _ = restore_native_taskbars_if_topbar_backup();
                    supervise_bar = false;
                }
                DisabledPolicy::FallbackToExplorer => {
                    show_native_taskbars();
                    let ok = ensure_explorer_shell();
                    log(&format!("overlay: topbar skipped ({reason:?}), {}", recovery_label(ok)));
                    return;
                }
            }
        }
        TopbarStart::SpawnFailed => {
            log("overlay: topbar spawn failed");
            match disabled_policy(replace) {
                DisabledPolicy::KeepDesktopOnly => {
                    let _ = restore_native_taskbars_if_topbar_backup();
                    log("overlay: keeping Explorer and desktop without bar supervision");
                    supervise_bar = false;
                }
                DisabledPolicy::FallbackToExplorer => {
                    show_native_taskbars();
                    let ok = ensure_explorer_shell();
                    log(&format!("overlay: topbar spawn failed, {}", recovery_label(ok)));
                    return;
                }
            }
        }
    }
    // Win+I / Win+E / Win+D live in reshell: its Run entry may be missing (another account's HKCU), and without it Explorer's own Win+I
    // fails once the shell is gone. A second copy exits at once (one hook per session).
    let hk = find_exe("reshell.exe");
    if hk.exists() { log(&format!("reshell spawn -> {:?}", quiet(&hk).spawn().map(|_| ()))); }
    let _ = wp.join(); // the BMP conversion (only on a fresh install or a new wallpaper) finishes before the desktop paints it
    let desktop = find_explorer_exe().unwrap_or_else(|| dir().join("rust-explorer.exe"));
    let up = || !desktop_window().is_null();
    if policy.custom_desktop && desktop.exists() && !up() {
        let ok = winrust_common::launch::executable_args(&desktop, &["--desktop"]);
        log(&format!("desktop spawn (user token) -> {ok}"));
    }
    if replace {
        // Explorer is being replaced: this thread watches, the main one owns Win+D / Win+E
        thread::spawn(move || overlay_watch(policy, desktop, up, supervise_bar));
        hotkey_loop();
    } else {
        overlay_watch(policy, desktop, up, supervise_bar);
    }
}

/// Keeps topbar and the desktop alive. With `replace` it also ends the shell Explorer once both are up, and gives it back
/// (so the user is never left without a shell) if the bar will not stay up.
fn overlay_watch(policy: DesktopPolicy, desktop: PathBuf, up: impl Fn() -> bool, mut supervise_bar: bool) {
    let replace = policy.replace;
    let mut native_retry = Instant::now();
    let (mut misses, mut dmiss, mut killed) = (0, 0, false);
    let mut missing = None; // since when the bar has no window
    let mut handoff = Handoff::default();
    let mut runtime_check: Option<Instant> = None;
    let began = Instant::now();
    let (mut bar, mut desk, mut desk_rest) = (Restarts::new(began), Restarts::new(began), began); // desk_rest: no desktop is started before
    let (mut list, expected) = if replace {
        let list = autostart();
        let (expected, untracked) = expected_autostart(&list);
        log(&format!("autostart to watch: {} exe(s) {:?}, {} other entr(ies)", expected.len(), expected, untracked));
        (list, expected)
    } else {
        (Vec::new(), Vec::new())
    };
    let mut pending = if replace && !session_value(AUTOSTART_DONE) { store::enabled() } else { vec![] };
    let mut seen_procs = std::collections::HashSet::new();
    let mut watcher = crate::watch::OverlayWatch::new();
    loop {
        // Poll every second until the handoff so the bar and the desktop only need ~3 s of stable checks before
        // Explorer is ended; after that wait on process handles + Night Light registry notifications.
        let wake = if replace && !killed {
            thread::sleep(Duration::from_secs(1));
            crate::watch::OverlayWake::default()
        } else {
            let now = Instant::now();
            let lent_now = winrust_common::settings::explorer_lent();
            let native_retry_ms = (!policy.custom_desktop).then(|| {
                Duration::from_secs(15).saturating_sub(native_retry.elapsed()).as_millis().min(u128::from(u32::MAX)) as u32
            });
            let desk_rest_ms = (desk_rest > now).then(|| {
                desk_rest.saturating_duration_since(now).as_millis().min(u128::from(u32::MAX)) as u32
            });
            watcher.wait(
                supervise_bar,
                policy.custom_desktop && desktop.exists() && !lent_now && now >= desk_rest,
                replace && killed && !lent_now,
                replace && killed && !lent_now,
                lent_now,
                native_retry_ms,
                desk_rest_ms,
                misses,
                dmiss,
            )
        };
        schedule::apply(); // turns Night Light on and off at the user's times while the session runs
        if !policy.custom_desktop && native_retry.elapsed() >= Duration::from_secs(15) {
            native_retry = Instant::now();
            if winrust_common::proc::shell_explorers().is_empty() { start_native_explorer(); }
        }
        if replace && !killed {
            let processes = winrust_common::proc::list();
            record_running(&mut seen_procs, &processes);
            store::observe(&mut pending, &processes);
            // Hand over as soon as the bar and the desktop have been stable for three checks in a row (`replace`
            // implies `custom_desktop` via `DesktopPolicy::new`): waiting for Explorer's serial Run/Startup pass
            // keeps a second Progman alive while live-wallpaper apps attach to it (#1232), and the overlay starts
            // every missing entry itself right after the handover.
            if handoff.ready() {
                let missing = missing_autostart(&expected, &seen_procs);
                log(&format!("handoff to WinRust desktop (after {} s, not running: {:?})", began.elapsed().as_secs(), missing));
                kill_shell_explorer();
                killed = true;
                // Also with no Explorer to end: one that never became the shell ran no Run entry (#2954).
                thread::sleep(Duration::from_millis(600));
                // Pre-create rs-desktop's WorkerW before any autostart app runs so a live wallpaper app finds
                // its host window on the first try.
                let progman = desktop_window();
                if !progman.is_null() {
                    use windows_sys::Win32::UI::WindowsAndMessaging::{SendMessageTimeoutW, SMTO_ABORTIFHUNG};
                    let mut res: usize = 0;
                    unsafe { SendMessageTimeoutW(progman, 0x052C, 0xD, 1, SMTO_ABORTIFHUNG, 1000, &mut res) };
                }
                let markers = claim_autostart();
                log(&format!("autostart markers: {markers:?}"));
                let processes = winrust_common::proc::list();
                record_running(&mut seen_procs, &processes);
                store::observe(&mut pending, &processes);
                let missing_cmds = fallback_commands(std::mem::take(&mut list), &seen_procs, markers);
                // Start the runtime at handoff before replay for capture clients too, unless Settings
                // has borrowed Explorer and no Store task needs it.
                if !pending.is_empty() || !winrust_common::settings::explorer_lent() {
                    start_app_runtime();
                    runtime_check = Some(Instant::now());
                }
                // Keep the heavy launches 800 ms apart on one worker, even on Store-only sign-ins.
                if !missing_cmds.is_empty() || !pending.is_empty() {
                    let tasks = std::mem::take(&mut pending);
                    thread::spawn(move || store::replay(missing_cmds, tasks));
                }
                crate::runonce::start_hkcu_run_once(replace);
            }
        }
        // The runtime can exit later, leaving Snipping Tool's clipboard formats without image data.
        // Only check after handoff (`killed`): calling `start_app_runtime` before handoff writes `RunStuffHasBeenRun`,
        // which would skip Explorer's Run entries if the overlay exits or restores before handoff (#5411).
        // Keep a minimum 5 s cooldown even on early runtime handle exit so a crashing ShellAppRuntime never spin-loops.
        let rt_cooldown = if wake.rt_exited { Duration::from_secs(5) } else { Duration::from_secs(30) };
        if runtime_check.is_none_or(|last| last.elapsed() >= rt_cooldown)
            && should_check_app_runtime(replace, killed, winrust_common::settings::explorer_lent)
        {
            start_app_runtime();
            runtime_check = Some(Instant::now());
        }
        // after we ended Explorer, a shell Explorer is back only because Settings needs it (common/src/settings.rs ends our
        // desktop for that and brings it back when Settings closes): a desktop raised under it leaves Store apps cloaked
        // asked only when the desktop is missing: a process snapshot plus a PEB read per explorer.exe every 3 s was for nothing
        // the marker first: Settings sets it before it ends our desktop, so the gap until Explorer shows up is covered too
        let lent = || winrust_common::settings::explorer_lent() || (replace && killed && !winrust_common::proc::shell_explorers().is_empty());
        let want_desk = policy.custom_desktop && desktop.exists();
        match crate::watch::plan::step_desktop(want_desk, up(), want_desk && !up() && lent(), wake.desk_exited, Instant::now() < desk_rest, &mut dmiss, || desk.allow(Instant::now())) {
            crate::watch::plan::DesktopAction::Ok | crate::watch::plan::DesktopAction::Wait => {}
            crate::watch::plan::DesktopAction::Pause => {
                log("overlay: the desktop keeps dying, left alone for 5 minutes");
                desk_rest = Instant::now() + PAUSE;
            }
            crate::watch::plan::DesktopAction::Respawn => {
                let ok = winrust_common::launch::executable_args(&desktop, &["--desktop"]);
                log(&format!("desktop respawn (user token) -> {ok}"));
            }
        }
        // After we ended the shell Explorer, a stray one may come back (Settings, an app, or a restart). End it again,
        // unless it is only lent by Settings. Kill promptly (no long cooldown) so a stray never stays visible for more
        // than one 3 s poll tick; the tick itself bounds how often we act.
        if replace && killed && !winrust_common::settings::explorer_lent() {
            let explorers = winrust_common::proc::shell_explorers();
            if !explorers.is_empty() {
                log(&format!("stray shell explorer detected: {}", explorers.len()));
                kill_shell_explorer();
            }
        }
        if supervise_bar {
            let up_now = bar_up();
            if up_now {
                missing = None;
            } else if !wake.bar_exited {
                let since = *missing.get_or_insert_with(Instant::now);
                if still_starting(since, Instant::now(), bar_running) {
                    misses = misses.saturating_add(1).min(2);
                    continue;
                }
            }
            match crate::watch::plan::step_bar(up_now, wake.bar_exited, &mut misses, 2, || bar.allow(Instant::now())) {
                crate::watch::plan::BarAction::Ok | crate::watch::plan::BarAction::Wait => {}
                crate::watch::plan::BarAction::Respawn => {
                    missing = None;
                    log("topbar respawn requested"); // a failed start counts as one of the tries
                    match start_topbar_fast() {
                        TopbarStart::StartedOrRunning => {}
                        TopbarStart::Skipped(reason) => {
                            match disabled_policy(replace) {
                                DisabledPolicy::KeepDesktopOnly => {
                                    let _ = restore_native_taskbars_if_topbar_backup();
                                    log(&format!("overlay: topbar disabled/paused ({reason:?}), stopping bar supervision"));
                                    supervise_bar = false;
                                }
                                DisabledPolicy::FallbackToExplorer => {
                                    restore_and_exit(
                                        replace,
                                        show_native_taskbars,
                                        ensure_explorer_shell,
                                        |ok| log(&format!("overlay: topbar skipped ({reason:?}), {}", recovery_label(ok))),
                                        std::process::exit,
                                    );
                                }
                            }
                        }
                        TopbarStart::SpawnFailed => {
                            match disabled_policy(replace) {
                                DisabledPolicy::KeepDesktopOnly => {
                                    let _ = restore_native_taskbars_if_topbar_backup();
                                    log("overlay: topbar spawn failed, stopping bar supervision");
                                    supervise_bar = false;
                                }
                                DisabledPolicy::FallbackToExplorer => {
                                    restore_and_exit(
                                        replace,
                                        show_native_taskbars,
                                        ensure_explorer_shell,
                                        |ok| log(&format!("overlay: topbar spawn failed, {}", recovery_label(ok))),
                                        std::process::exit,
                                    );
                                }
                            }
                        }
                    }
                }
                crate::watch::plan::BarAction::RestoreAndExit => {
                    // the bar will not stay up: give the system's taskbar (and, if we ended it, Explorer) back and stop
                    restore_and_exit(
                        replace,
                        || { let _ = quiet(find_exe("topbar.exe")).arg("--restore").creation_flags(NO_WINDOW).status(); },
                        ensure_explorer_shell,
                        |ok| log(&format!("overlay: topbar keeps dying, {}", recovery_label(ok))),
                        std::process::exit,
                    );
                }
            }
        }
    }
}

/// Gate periodic `ShellAppRuntime` checks until after Explorer handoff (`killed`) so `suppress_runtime_run`
/// never marks `RunStuffHasBeenRun` while Explorer may still need to run startup entries (#5411).
fn should_check_app_runtime(replace: bool, killed: bool, explorer_lent: impl FnOnce() -> bool) -> bool {
    replace && killed && !explorer_lent()
}

/// Restores the taskbar (and Explorer when replaced) and exits the process so `hotkey_loop()` does not stay alive (#2725).
fn restore_and_exit<R>(
    replace: bool,
    restore_bar: impl FnOnce(),
    restore_shell: impl FnOnce() -> bool,
    on_done: impl FnOnce(bool),
    exit: impl FnOnce(i32) -> R,
) -> R {
    restore_bar();
    let ok = if replace { restore_shell() } else { true };
    on_done(ok);
    exit(0)
}

/// Windows will not start a shell from a folder the user can write to (a boot from %LOCALAPPDATA% fell back to explorer),
/// so the copy in Program Files is only a loader: it runs the real rs-shell from %LOCALAPPDATA%\plugin-launcher\bin, which
/// can be updated without admin. true = the user-folder shell took over (the loader must not run the shell logic as well).
/// A missing copy or one that dies within 3 s (it started nothing yet) leaves false: the loader then does the job itself.
pub(crate) fn bootstrap() -> bool {
    let Ok(base) = std::env::var("LOCALAPPDATA") else { return false };
    let real = PathBuf::from(base).join(r"plugin-launcher\bin\rs-shell.exe");
    let me = std::env::current_exe().and_then(|p| p.canonicalize()).ok();
    let age = |p: &PathBuf| p.metadata().and_then(|m| m.modified()).ok();
    // an older user copy is a leftover (nothing writes there any more): the installed shell runs itself
    if !real.exists() || real.canonicalize().ok() == me || age(&real) < std::env::current_exe().ok().as_ref().and_then(age) {
        return false;
    }
    let t = Instant::now();
    match quiet(&real).spawn() {
        Ok(mut child) => {
            log(&format!("loader: started {}", real.display()));
            let _ = child.wait();
            t.elapsed() > Duration::from_secs(3)
        }
        Err(e) => {
            log(&format!("loader: cannot start {}: {e}", real.display()));
            false
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{restore_and_exit, should_check_app_runtime};
    use std::cell::RefCell;

    #[test]
    fn recovery_label_distinguishes_confirmed_from_unconfirmed() {
        assert_eq!(super::recovery_label(true), "explorer shell restored");
        assert_eq!(super::recovery_label(false), "explorer shell recovery unconfirmed");
    }

    #[test]
    fn restore_and_exit_stops_process_after_restoring_shell_when_replacing() {
        let steps = RefCell::new(Vec::new());
        let code = restore_and_exit(
            true,
            || steps.borrow_mut().push("topbar"),
            || { steps.borrow_mut().push("explorer"); true },
            |ok| { assert!(ok); steps.borrow_mut().push("log"); },
            |c| { steps.borrow_mut().push("exit"); c },
        );
        assert_eq!(code, 0);
        assert_eq!(*steps.borrow(), vec!["topbar", "explorer", "log", "exit"]);
    }

    #[test]
    fn restore_and_exit_reports_unconfirmed_when_explorer_check_fails() {
        let seen = RefCell::new(None);
        let code = restore_and_exit(true, || {}, || false, |ok| *seen.borrow_mut() = Some(ok), |c| c);
        assert_eq!(code, 0);
        assert_eq!(*seen.borrow(), Some(false));
    }

    #[test]
    fn restore_and_exit_skips_explorer_when_not_replacing() {
        let steps = RefCell::new(Vec::new());
        let code = restore_and_exit(
            false,
            || steps.borrow_mut().push("topbar"),
            || { steps.borrow_mut().push("explorer"); true },
            |ok| { assert!(ok); steps.borrow_mut().push("log"); },
            |c| { steps.borrow_mut().push("exit"); c },
        );
        assert_eq!(code, 0);
        assert_eq!(*steps.borrow(), vec!["topbar", "log", "exit"]);
    }

    #[test]
    fn runtime_check_waits_for_explorer_handoff() {
        assert!(!should_check_app_runtime(true, false, || panic!("explorer_lent should not be queried before handoff")));
        assert!(!should_check_app_runtime(false, true, || panic!("explorer_lent should not be queried when not replacing")));
        assert!(!should_check_app_runtime(true, true, || true));
        assert!(should_check_app_runtime(true, true, || false));
    }
}

