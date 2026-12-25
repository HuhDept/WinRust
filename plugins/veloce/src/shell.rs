//! Taking the Windows taskbar's place while veloce runs: the taskbar is hidden (and set to auto-hide, so Windows gives
//! its strip of the screen back), and veloce's own strips (the bar at the top, the dock at the bottom) are reserved
//! as the work area, so maximized windows stop at them.
//!
//! Everything is put back when veloce ends: on Esc, on Ctrl+C or a closed console, at logoff, after a panic, and by
//! `veloce --restore` after a crash or a kill. The taskbar mode the user had (always on top or auto-hide) is written to
//! `%APPDATA%\WinRust\veloce-taskbar-state.txt` before it is changed, so a restore after a crash puts back the user's
//! mode, not the Windows default.
//!
//! The rectangle arithmetic is pure and tested; the shell calls are in `sys`.

/// A rectangle in screen pixels: left, top, right, bottom.
pub type Edges = (i32, i32, i32, i32);

/// The work area of a monitor with `top` pixels taken at its top and `bottom` at its bottom (each kept to at most a
/// quarter of the monitor, so a bad size can never leave windows no room).
pub fn work_area(monitor: Edges, top: i32, bottom: i32) -> Edges {
    let (l, t, r, b) = monitor;
    let quarter = (b - t) / 4;
    let top = top.clamp(0, quarter);
    let bottom = bottom.clamp(0, quarter);
    (l, t + top, r, b - bottom)
}

/// How far from its screen edge an appbar may sit after the shell's answer to ABM_QUERYPOS (room left for other
/// appbars). A far-off answer (a stale entry; seen with topbar, #106) goes back to the edge.
pub fn sane_edge(offset: i32, size: i32) -> i32 {
    if (0..=size / 4).contains(&offset) { offset } else { 0 }
}

/// The work area of a monitor whose taskbar sits at `edge` (0 left, 1 top, 2 right, 3 bottom: the ABE_* numbers) and
/// takes `strip` pixels there. An unknown edge or a strip over a quarter of the monitor counts as no taskbar.
pub fn beside_taskbar(monitor: Edges, edge: u32, strip: i32) -> Edges {
    let (l, t, r, b) = monitor;
    let size = if matches!(edge, 0 | 2) { r - l } else { b - t };
    if !(0..=size / 4).contains(&strip) {
        return monitor;
    }
    match edge {
        0 => (l + strip, t, r, b),
        1 => (l, t + strip, r, b),
        2 => (l, t, r - strip, b),
        3 => (l, t, r, b - strip),
        _ => monitor,
    }
}

/// The taskbar mode to write down and read back: the ABS_* bits as a number.
pub fn parse_state(text: &str) -> Option<usize> {
    text.trim().parse().ok()
}

#[cfg(windows)]
pub mod sys {
    use super::{Edges, beside_taskbar, parse_state, sane_edge, work_area};
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
    use windows::Win32::Foundation::{HWND, LPARAM, RECT, WPARAM};
    use windows::Win32::System::Console::SetConsoleCtrlHandler;
    use windows::Win32::UI::Shell::{
        ABE_BOTTOM, ABE_TOP, ABM_GETSTATE, ABM_GETTASKBARPOS, ABM_NEW, ABM_QUERYPOS, ABM_REMOVE, ABM_SETPOS, ABM_SETSTATE,
        ABS_ALWAYSONTOP, ABS_AUTOHIDE, APPBARDATA, SHAppBarMessage,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        FindWindowExW, GetWindowRect, HWND_BROADCAST, IsWindowVisible, PostMessageW, SPI_GETWORKAREA, SPI_SETWORKAREA,
        SW_HIDE, SW_SHOWNA, SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS, ShowWindow, SystemParametersInfoW, WM_APP,
        WM_SETTINGCHANGE,
    };
    use windows::core::{BOOL, w};

    /// The appbar notifications the shell sends to the host window.
    pub const CALLBACK: u32 = WM_APP + 2;

    /// The host window registered as an appbar (0: none), for the restore that runs on the console's thread.
    static APPBAR: AtomicIsize = AtomicIsize::new(0);
    /// The dock window registered as a bottom appbar (0: none).
    static DOCK_APPBAR: AtomicIsize = AtomicIsize::new(0);
    /// The taskbar is hidden by us and not yet given back.
    static HIDDEN: AtomicBool = AtomicBool::new(false);
    /// The monitor the work area was changed on, to give back in full.
    static MONITOR: [AtomicIsize; 4] = [const { AtomicIsize::new(0) }; 4];
    /// The work area veloce set (all 0: none), kept by `keep_work_area`.
    static WANTED: [AtomicIsize; 4] = [const { AtomicIsize::new(0) }; 4];

    fn state_file() -> PathBuf {
        PathBuf::from(std::env::var_os("APPDATA").unwrap_or_default()).join("WinRust").join("veloce-taskbar-state.txt")
    }

    /// Explorer's main taskbar window: the first "Shell_TrayWnd" that is not veloce's own tray window.
    pub fn explorer_tray() -> Option<HWND> {
        let mut after = None;
        // SAFETY: plain lookups by class name.
        unsafe {
            while let Ok(h) = FindWindowExW(None, after, w!("Shell_TrayWnd"), None) {
                if h.is_invalid() {
                    return None;
                }
                if !crate::traywin::is_own(h) {
                    return Some(h);
                }
                after = Some(h);
            }
        }
        None
    }

    /// At sign-in the task can start veloce before Explorer has its taskbar: waits until it shows (at most 30 s), so there
    /// is one to read the mode of and to hide, and Explorer finds no other tray window while it makes its own.
    pub fn wait_for_taskbar() {
        let start = std::time::Instant::now();
        // SAFETY: plain query.
        while !explorer_tray().is_some_and(|t| unsafe { IsWindowVisible(t) }.as_bool()) {
            if start.elapsed().as_secs() >= 30 {
                eprintln!("veloce: no Windows taskbar after 30 s: starting without it");
                return;
            }
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        eprintln!("veloce: Windows taskbar found after {} ms", start.elapsed().as_millis());
    }

    /// Explorer's taskbars: the main one first, then the other monitors' ones.
    fn trays() -> Vec<HWND> {
        let mut v: Vec<HWND> = explorer_tray().into_iter().collect();
        // SAFETY: plain lookups by class name.
        unsafe {
            let mut after = None;
            while let Ok(h) = FindWindowExW(None, after, w!("Shell_SecondaryTrayWnd"), None) {
                if h.is_invalid() {
                    break;
                }
                v.push(h);
                after = Some(h);
            }
        }
        v
    }

    fn appbar_data(hwnd: HWND) -> APPBARDATA {
        APPBARDATA { cbSize: size_of::<APPBARDATA>() as u32, hWnd: hwnd, ..Default::default() }
    }

    fn set_state(tray: HWND, state: usize) {
        let mut ab = appbar_data(tray);
        ab.lParam = LPARAM(state as isize);
        // SAFETY: `ab` outlives the call and carries its size.
        unsafe { SHAppBarMessage(ABM_SETSTATE, &mut ab) };
    }

    /// The user's taskbar mode, written down before it is changed. A file left by a crashed run wins: the taskbar's
    /// current mode is then our own auto-hide.
    fn remember() {
        let file = state_file();
        if std::fs::read_to_string(&file).ok().as_deref().and_then(parse_state).is_some() {
            return;
        }
        let Some(&tray) = trays().first() else { return };
        let mut ab = appbar_data(tray);
        // SAFETY: as above.
        let state = unsafe { SHAppBarMessage(ABM_GETSTATE, &mut ab) };
        if let Some(dir) = file.parent() {
            let _ = std::fs::create_dir_all(dir);
        }
        let _ = std::fs::write(file, state.to_string());
    }

    /// Hides the taskbar (and the other monitors' ones) and sets it to auto-hide, so its strip is free.
    pub fn hide_taskbar() {
        remember();
        let trays = trays();
        if let Some(&main) = trays.first() {
            set_state(main, ABS_AUTOHIDE as usize);
        }
        for t in trays {
            // SAFETY: explorer's window; hiding it changes nothing else.
            let _ = unsafe { ShowWindow(t, SW_HIDE) };
        }
        HIDDEN.store(true, Ordering::SeqCst);
    }

    /// Explorer shows its taskbar again now and then (the Win key, a restart of explorer): hide it again.
    pub fn hide_taskbar_if_shown() {
        if !HIDDEN.load(Ordering::SeqCst) {
            return;
        }
        // SAFETY: plain query.
        if trays().into_iter().any(|t| unsafe { IsWindowVisible(t) }.as_bool()) {
            hide_taskbar();
        }
    }

    /// Registers `host` as an appbar (again after explorer restarts: its list then starts empty).
    pub fn appbar_new(host: HWND) {
        let mut ab = appbar_data(host);
        ab.uCallbackMessage = CALLBACK;
        // SAFETY: as above.
        unsafe { SHAppBarMessage(ABM_NEW, &mut ab) };
        APPBAR.store(host.0 as isize, Ordering::SeqCst);
    }

    /// Reserves `top` pixels at the top of `monitor` for the bar and `bottom` at its bottom for the dock. The top strip
    /// goes through the shell's appbar list (so other appbars make room); the work area is also set directly,
    /// because with its own taskbar hidden explorer does not always honour an appbar (seen with topbar, #89).
    pub fn reserve(host: HWND, monitor: Edges, top: i32, bottom: i32) {
        let (l, t, r, b) = monitor;
        let mut ab = appbar_data(host);
        ab.uEdge = ABE_TOP;
        ab.rc = RECT { left: l, top: t, right: r, bottom: t + top };
        // SAFETY: as above.
        unsafe { SHAppBarMessage(ABM_QUERYPOS, &mut ab) };
        let offset = sane_edge(ab.rc.top - t, b - t);
        ab.rc.top = t + offset;
        ab.rc.bottom = ab.rc.top + top;
        // SAFETY: as above.
        unsafe { SHAppBarMessage(ABM_SETPOS, &mut ab) };
        for (slot, v) in MONITOR.iter().zip([l, t, r, b]) {
            slot.store(v as isize, Ordering::SeqCst);
        }
        let area = work_area(monitor, offset + top, bottom);
        for (slot, v) in WANTED.iter().zip([area.0, area.1, area.2, area.3]) {
            slot.store(v as isize, Ordering::SeqCst);
        }
        set_work_area(area);
    }

    /// Sets the work area again when something reset it (Explorer works it out again now and then, and maximized
    /// windows then cover the bar and go under the dock). True when it had to.
    pub fn keep_work_area() -> bool {
        let w: Vec<i32> = WANTED.iter().map(|v| v.load(Ordering::SeqCst) as i32).collect();
        if w[2] <= w[0] || w[3] <= w[1] {
            return false;
        }
        let mut now = RECT::default();
        // SAFETY: `now` outlives the call; the primary monitor's work area, the monitor the bar is on.
        if unsafe { SystemParametersInfoW(SPI_GETWORKAREA, 0, Some(&mut now as *mut RECT as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0)) }
            .is_err()
        {
            return false;
        }
        if (now.left, now.top, now.right, now.bottom) == (w[0], w[1], w[2], w[3]) {
            return false;
        }
        set_work_area((w[0], w[1], w[2], w[3]));
        true
    }

    /// Reserves `bottom` pixels at the bottom of `monitor` for the dock, as an appbar of its own. Setting the work area
    /// alone was not enough: Explorer works it out again from its appbar list (its auto-hide taskbar, another appbar
    /// coming or going), and maximized windows then went under the dock.
    pub fn reserve_bottom(dock: HWND, monitor: Edges, bottom: i32) {
        if bottom <= 0 {
            remove_bottom();
            return;
        }
        let (l, _, r, b) = monitor;
        let mut ab = appbar_data(dock);
        // SAFETY: `ab` outlives each call and carries its size.
        unsafe {
            if DOCK_APPBAR.swap(dock.0 as isize, Ordering::SeqCst) != dock.0 as isize {
                ab.uCallbackMessage = CALLBACK;
                SHAppBarMessage(ABM_NEW, &mut ab);
            }
            ab.uEdge = ABE_BOTTOM;
            ab.rc = RECT { left: l, top: b - bottom, right: r, bottom: b };
            SHAppBarMessage(ABM_QUERYPOS, &mut ab);
            let edge = ab.rc.bottom.min(b).max(b - (b - monitor.1) / 4);
            ab.rc.bottom = edge;
            ab.rc.top = edge - bottom;
            SHAppBarMessage(ABM_SETPOS, &mut ab);
        }
    }

    /// Takes the dock's appbar off the shell's list (before the dock window goes).
    pub fn remove_bottom() {
        let dock = DOCK_APPBAR.swap(0, Ordering::SeqCst);
        if dock != 0 {
            let mut ab = appbar_data(HWND(dock as *mut _));
            // SAFETY: as above.
            unsafe { SHAppBarMessage(ABM_REMOVE, &mut ab) };
        }
    }

    fn set_work_area((left, top, right, bottom): Edges) {
        let mut rect = RECT { left, top, right, bottom };
        // SAFETY: `rect` outlives the call. Set quietly and post the notice: SPIF_SENDCHANGE waits for every
        // top-level window (took seconds in topbar, #94).
        unsafe {
            if SystemParametersInfoW(SPI_SETWORKAREA, 0, Some(&mut rect as *mut RECT as *mut _), SYSTEM_PARAMETERS_INFO_UPDATE_FLAGS(0))
                .is_ok()
            {
                let _ = PostMessageW(Some(HWND_BROADCAST), WM_SETTINGCHANGE, WPARAM(SPI_SETWORKAREA.0 as usize), LPARAM(0));
            }
        }
    }

    /// Gives everything back: the appbar, the work area, the taskbar and its mode. Safe to call more than once and from
    /// any thread.
    pub fn restore() {
        for slot in &WANTED {
            slot.store(0, Ordering::SeqCst);
        }
        remove_bottom();
        let host = APPBAR.swap(0, Ordering::SeqCst);
        if host != 0 {
            let mut ab = appbar_data(HWND(host as *mut _));
            // SAFETY: as above.
            unsafe { SHAppBarMessage(ABM_REMOVE, &mut ab) };
            let m: Vec<i32> = MONITOR.iter().map(|v| v.load(Ordering::SeqCst) as i32).collect();
            if m[2] > m[0] && m[3] > m[1] {
                set_work_area((m[0], m[1], m[2], m[3]));
            }
        }
        let file = state_file();
        let saved = std::fs::read_to_string(&file).ok().as_deref().and_then(parse_state);
        if !HIDDEN.swap(false, Ordering::SeqCst) && saved.is_none() {
            return;
        }
        let trays = trays();
        if let Some(&main) = trays.first() {
            set_state(main, saved.unwrap_or(ABS_ALWAYSONTOP as usize));
        }
        for t in trays {
            // SAFETY: explorer's window.
            let _ = unsafe { ShowWindow(t, SW_SHOWNA) };
        }
        let _ = std::fs::remove_file(file);
    }

    /// `veloce --restore`: after a crash or a kill, gives the taskbar and the full work area back. Also run when veloce
    /// ended well (the uninstall does, to be sure): the taskbar's mode is then already the user's and stays.
    pub fn restore_after_crash(monitor: Edges) {
        for (slot, v) in MONITOR.iter().zip([monitor.0, monitor.1, monitor.2, monitor.3]) {
            slot.store(v as isize, Ordering::SeqCst);
        }
        // SAFETY: plain query.
        let shown = explorer_tray().is_some_and(|t| unsafe { IsWindowVisible(t) }.as_bool());
        HIDDEN.store(!shown, Ordering::SeqCst);
        restore();
        set_work_area(free_area(monitor));
    }

    /// The work area Explorer's own taskbar leaves on its monitor: all of it when the taskbar hides itself. Explorer
    /// works this out only when something of its own changes, so it cannot be left to it here.
    fn free_area(monitor: Edges) -> Edges {
        let Some(tray) = explorer_tray() else { return monitor };
        let mut ab = appbar_data(tray);
        let mut rc = RECT::default();
        // SAFETY: `ab` and `rc` outlive the calls.
        unsafe {
            if SHAppBarMessage(ABM_GETSTATE, &mut ab) & ABS_AUTOHIDE as usize != 0
                || SHAppBarMessage(ABM_GETTASKBARPOS, &mut ab) == 0
                || GetWindowRect(tray, &mut rc).is_err()
            {
                return monitor;
            }
        }
        let strip = if matches!(ab.uEdge, 0 | 2) { rc.right - rc.left } else { rc.bottom - rc.top };
        beside_taskbar(monitor, ab.uEdge, strip)
    }

    unsafe extern "system" fn on_console_close(_kind: u32) -> BOOL {
        // Ctrl+C, Ctrl+Break, a closed console window, logoff, shutdown: give the taskbar back, then let Windows end
        // the process as usual. Windows' desktop too, if veloce started WinRust's.
        crate::desk::stop();
        restore();
        BOOL(0)
    }

    /// Restores on every way out that skips the normal end: the console closing and a panic.
    pub fn restore_on_abnormal_exit() {
        // SAFETY: a handler with the documented signature, for the life of the process.
        let _ = unsafe { SetConsoleCtrlHandler(Some(on_console_close), true) };
        let previous = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |info| {
            crate::desk::stop();
            restore();
            previous(info);
        }));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_strips_come_off_the_top_and_bottom() {
        assert_eq!(work_area((0, 0, 1920, 1080), 48, 80), (0, 48, 1920, 1000));
        assert_eq!(work_area((1920, 0, 3840, 1080), 48, 0), (1920, 48, 3840, 1080));
    }

    #[test]
    fn a_strip_is_never_more_than_a_quarter_of_the_monitor() {
        assert_eq!(work_area((0, 0, 1920, 1000), 900, -5), (0, 250, 1920, 1000));
    }

    #[test]
    fn the_taskbar_keeps_its_strip_after_a_restore() {
        let m = (0, 0, 1920, 1200);
        assert_eq!(beside_taskbar(m, 3, 48), (0, 0, 1920, 1152));
        assert_eq!(beside_taskbar(m, 1, 48), (0, 48, 1920, 1200));
        assert_eq!(beside_taskbar(m, 0, 60), (60, 0, 1920, 1200));
        assert_eq!(beside_taskbar(m, 2, 60), (0, 0, 1860, 1200));
        assert_eq!(beside_taskbar(m, 3, 900), m, "not a taskbar's size");
        assert_eq!(beside_taskbar(m, 9, 48), m);
    }

    #[test]
    fn a_far_off_appbar_edge_goes_back_to_the_screen_edge() {
        assert_eq!(sane_edge(0, 1080), 0);
        assert_eq!(sane_edge(40, 1080), 40);
        assert_eq!(sane_edge(600, 1080), 0);
        assert_eq!(sane_edge(-3, 1080), 0);
    }

    #[test]
    fn the_saved_mode_reads_back() {
        assert_eq!(parse_state("2\r\n"), Some(2));
        assert_eq!(parse_state(""), None);
        assert_eq!(parse_state("auto"), None);
    }
}
