//! topbar: starting our other programs and media keys.
//! (split out of main.rs; shares its items through `super::*`).

use super::*;

/// The junk remover (purge, installed on request): lists what it would delete and asks for YES in its own elevated console.
pub(crate) fn purge_installed() -> bool {
    std::env::var_os("ProgramFiles").is_some_and(|pf| PathBuf::from(pf).join(r"purge\purge.exe").is_file())
}

pub(super) unsafe fn open_purge() {
    if let Some(pf) = std::env::var_os("ProgramFiles") {
        let exe = PathBuf::from(pf).join(r"purge\purge.exe");
        ShellExecuteW(null_mut(), wide("runas").as_ptr(), wide(&exe.to_string_lossy()).as_ptr(), wide("--ask").as_ptr(), null(), SW_SHOWNORMAL);
    }
}

pub(super) unsafe fn open_cleaner() {
    let Some(pf) = std::env::var_os("ProgramFiles") else { return };
    let exe = PathBuf::from(pf).join(r"rtaskmgr\rs-du.exe");
    if exe.is_file() {
        ShellExecuteW(null_mut(), wide("runas").as_ptr(), wide(&exe.to_string_lossy()).as_ptr(), wide("C: --clean --ask").as_ptr(), null(), SW_SHOWNORMAL);
    }
}

/// Installed `rtaskmgr-win32.exe` path when present under Program Files.
pub(crate) fn taskmgr_exe() -> Option<PathBuf> {
    let exe = PathBuf::from(winrust_common::launch::program_files_dir()).join(r"rtaskmgr\rtaskmgr-win32.exe");
    exe.is_file().then_some(exe)
}

/// Refreshes the cached `rtaskmgr-win32` presence flag off the keyboard hook thread.
pub(crate) fn refresh_rtaskmgr_installed() {
    RTASKMGR_INSTALLED.store(taskmgr_exe().is_some(), Relaxed);
}

/// Opens `rtaskmgr-win32.exe` directly when installed (even if IFEO was stripped), falling back to stock Task Manager.
pub(crate) unsafe fn open_taskmgr() {
    if let Some(exe) = taskmgr_exe() {
        RTASKMGR_INSTALLED.store(true, Relaxed);
        open(&wide(&exe.to_string_lossy()));
    } else {
        RTASKMGR_INSTALLED.store(false, Relaxed);
        open(&wide(&winrust_common::launch::system_program("taskmgr.exe")));
    }
}

pub(super) unsafe extern "system" fn find_launcher(h: HWND, lp: LPARAM) -> i32 {
    let mut cls = [0u16; 32];
    let n = GetClassNameW(h, cls.as_mut_ptr(), 32).max(0) as usize;
    if String::from_utf16_lossy(&cls[..n]) == "rs_launcher" {
        *(lp as *mut HWND) = h;
        return 0;
    }
    1
}

/// Asks the running rs-launcher to show itself by sending the message its Alt+Space hotkey produces.
/// False if the launcher is absent or its window disappeared before the request could be posted.
pub(super) unsafe fn open_launcher() -> bool {
    let h = FindWindowW(wide("rs_launcher").as_ptr(), null());
    if h.is_null() {
        return false;
    }
    crate::run::allow_fg(h); // else no focus, so no click-outside close (#292)
    PostMessageW(h, WM_HOTKEY, LAUNCHER_SEARCH, (MOD_ALT | MOD_NOREPEAT) as isize | ((VK_SPACE as isize) << 16)) != 0
}

fn terminal_target() -> String {
    let wt = std::env::var_os("LOCALAPPDATA")
        .map(|b| PathBuf::from(b).join(r"Microsoft\WindowsApps\wt.exe"))
        .filter(|p| std::fs::symlink_metadata(p).is_ok_and(|m| !m.is_dir())); // an app alias: is_file() cannot follow it
    match wt {
        Some(p) => p.to_string_lossy().into_owned(),
        None => std::env::var_os("SystemRoot")
            .map(|r| PathBuf::from(r).join(r"System32\WindowsPowerShell\v1.0\powershell.exe").to_string_lossy().into_owned())
            .unwrap_or_else(|| "powershell.exe".into()),
    }
}

/// Opens Windows Terminal when its app execution alias exists, falling back to PowerShell.
pub(crate) unsafe fn open_terminal() {
    open(&wide(&terminal_target()));
}

/// Opens Windows Terminal (or PowerShell) elevated via `runas`.
pub(crate) unsafe fn open_terminal_admin() {
    crate::elevate::runas(&terminal_target(), ""); // wt.exe lies in a folder the user can write
}

/// rs-launcher's card modes: the WM_HOTKEY ids of its own hotkeys.
pub(crate) const LAUNCHER_SEARCH: usize = 1;
pub(crate) const LAUNCHER_RUN: usize = 2;

/// Opens rs-launcher's card (`launcher_hwnd`) in a mode. The card must take the keyboard, or the typing goes to the window
/// below: its process may come to the front.
pub(crate) unsafe fn show_launcher(h: HWND, mode: usize) {
    crate::run::allow_fg(h);
    PostMessageW(h, WM_HOTKEY, mode, 0);
}

pub(crate) struct WinXMenuSpec {
    pub(crate) items: Vec<fly::MItem>,
    pub(crate) targets: Vec<&'static str>,
    pub(crate) keys: Vec<&'static str>,
    pub(crate) power_row: Option<usize>,
    pub(crate) power_items: Vec<fly::MItem>,
    pub(crate) power_targets: Vec<&'static str>,
    pub(crate) power_keys: Vec<&'static str>,
}

pub(crate) fn build_winx_menu(hibernate: bool, update: bool) -> WinXMenuSpec {
    let (mut items, mut targets, mut keys) = (Vec::new(), Vec::new(), Vec::new());
    let mut power_row = None;
    for ((ru, en, ja, pt, zh, to), &k) in WINX_TOOLS.iter().zip(WINX_KEYS.iter()) {
        if *to == "!desktop" {
            let label = winrust_common::tables::pick(
                "Завершение работы или выход из системы",
                "Shut down or sign out",
                "シャットダウンまたはサインアウト",
                "Desligar ou sair",
                "关机或注销",
            );
            power_row = Some(items.len());
            items.push(fly::MItem::new(label).sep().submenu());
            targets.push("!power_sub");
            keys.push("u");
        }
        let mut it = fly::MItem::new(winrust_common::tables::pick(ru, en, ja, pt, zh));
        if *to == "taskmgr.exe" {
            it = it.sep();
        }
        items.push(it);
        targets.push(*to);
        keys.push(k);
    }
    let (mut power_items, mut power_targets, mut power_keys) = (Vec::new(), Vec::new(), Vec::new());
    for ((ru, en, ja, pt, zh, to), &k) in WINX_POWER.iter().zip(&WINX_KEYS[WINX_TOOLS.len()..]) {
        if *to == "!hibernate" && !hibernate {
            continue; // switched off in Windows: the item would do nothing (#458)
        }
        let it = match *to {
            "!restart" if update => fly::MItem::new(tr!("topbar.update_and_restart")),
            "!shutdown" if update => fly::MItem::new(tr!("topbar.update_and_shut_down")),
            _ => fly::MItem::new(winrust_common::tables::pick(ru, en, ja, pt, zh)),
        };
        power_items.push(it);
        power_targets.push(*to);
        power_keys.push(k.strip_prefix('u').unwrap_or(k));
    }
    WinXMenuSpec { items, targets, keys, power_row, power_items, power_targets, power_keys }
}

/// Right-click menu of the Start button (Win+X): Windows 11 3-group layout with a side pop-up for power actions.
pub(super) unsafe fn start_menu(cx: i32) {
    let hibernate = winrust_common::power::can_hibernate();
    let update = crate::mac() && crate::mac::update_waits(); // a Windows update waits for the restart (the macOS style)
    let spec = build_winx_menu(hibernate, update);
    let targets = spec.targets;
    let power_targets = spec.power_targets;
    fly::menu(cx, None, spec.items, move |i| {
        let Some(&to) = targets.get(i) else { return };
        match to {
            "!term" => open_terminal(),
            "!term_admin" => open_terminal_admin(),
            "!run" => run_box(),
            "!desktop" => winrust_common::desktop::toggle(),
            "!taskview" => if EXPLORER_UP.load(Relaxed) {
                keys(&[VK_LWIN, VK_TAB]); // virtual desktops (#83)
            } else {
                PostMessageW(BAR.load(Relaxed) as HWND, WIN_TAB, 0, 0);
            },
            _ => open(&wide(to)),
        }
    });
    fly::menu_keys(spec.keys);
    if let Some(row) = spec.power_row {
        fly::menu_submenu(row, spec.power_items, spec.power_keys, move |i| {
            let Some(&to) = power_targets.get(i) else { return };
            let quiet = |c: &mut Command| { let _ = c.creation_flags(NO_WINDOW).spawn(); };
            match to {
                "!lock" => if ask_power(0) { quiet(Command::new("rundll32.exe").args(["user32.dll,LockWorkStation"])) },
                "!sleep" => if ask_power(1) { fly::sleep_now() },
                "!hibernate" => if ask_power(4) { let _ = winrust_common::power::shutdown_exe(&["/h"]); },
                "!restart" => if ask_power(2) && !(update && crate::mac::power_with_update(true)) { let _ = winrust_common::power::Action::Restart.run(); },
                "!shutdown" => if ask_power(3) && !(update && crate::mac::power_with_update(false)) { let _ = winrust_common::power::Action::ShutDown.run(); },
                _ => {}
            }
        });
    }
}

pub(crate) fn winrust_settings() -> Option<PathBuf> {
    std::env::var_os("ProgramFiles").map(|p| PathBuf::from(p).join(r"rust-settings\rust-settings.exe")).filter(|p| p.is_file())
}
/// Redirects "Bar settings" to WinRust Settings' Topbar page when installed; falls back to the built-in window.
pub(crate) unsafe fn open_bar_settings() {
    if !winrust_settings().is_some_and(|exe| winrust_common::launch::executable_args(&exe, &["topbar"])) {
        bar_settings();
    }
}

pub(super) unsafe fn open_file_manager(exe: &std::path::Path, new_window: bool) {
    AllowSetForegroundWindow(u32::MAX);
    i18n::files::Target::Default.launch(exe, new_window);
}

/// True when `rust-explorer`'s `start-dir.txt` holds a user-chosen opening path.
pub(crate) fn has_custom_start_dir(path: &std::path::Path) -> bool {
    std::fs::read_to_string(path)
        .ok()
        .is_some_and(|s| s.trim_start_matches('\u{feff}').lines().map(str::trim).any(|l| !l.trim_matches('"').trim().is_empty()))
}

/// Returns `Some(rx)` when Win+E / `APPCOMMAND_LAUNCH_APP1` should launch `rust-explorer` with no path argument
/// to honor its custom start folder; `None` keeps the traditional This PC target.
pub(crate) fn files_shortcut_replacement(replacement: Option<PathBuf>, has_custom_start: bool) -> Option<PathBuf> {
    replacement.filter(|_| has_custom_start)
}

/// Opens the file manager for Win+E and `APPCOMMAND_LAUNCH_APP1`: honors `rust-explorer`'s custom start folder
/// when configured, otherwise keeps Windows' traditional This PC target.
pub(crate) unsafe fn open_files_shortcut() {
    let custom = std::env::var_os("APPDATA")
        .filter(|v| !v.is_empty())
        .map(|a| PathBuf::from(a).join(r"rust-explorer\start-dir.txt"))
        .is_some_and(|p| has_custom_start_dir(&p));
    if let Some(rx) = files_shortcut_replacement(i18n::replacement_file_manager(), custom) {
        open_file_manager(&rx, false);
    } else {
        open(&wide(winrust_common::THIS_PC));
    }
}

/// Keyboard volume key step (matches Windows' default 2% step and mouse-wheel volume scrolling, #4711).
pub(super) const VOLKEY_STEP: i32 = 2;

/// Maps `VOLKEY` `wParam` (0 = up, 1 = down, 2 = mute) to a volume delta, or `None` for mute/unknown.
pub(super) fn volkey_delta(wp: usize) -> Option<i32> {
    match wp {
        0 => Some(VOLKEY_STEP),
        1 => Some(-VOLKEY_STEP),
        _ => None,
    }
}

/// Extracts the `APPCOMMAND_*` code from a `WM_APPCOMMAND` / `HSHELL_APPCOMMAND` `lParam`.
pub(super) fn appcommand_of(lp: LPARAM) -> u32 {
    (((lp as usize >> 16) & 0xFFFF) & !(FAPPCOMMAND_MASK as usize)) as u32
}

/// Dispatches shell-level media and launch `APPCOMMAND_*` keys when Explorer is not running (#572).
pub(super) unsafe fn handle_appcommand(hwnd: HWND, cmd: u32) -> bool {
    match cmd {
        APPCOMMAND_VOLUME_UP => { crate::popups::request_vol_osd(); PostMessageW(hwnd, VOLKEY, 0, 0); true }
        APPCOMMAND_VOLUME_DOWN => { crate::popups::request_vol_osd(); PostMessageW(hwnd, VOLKEY, 1, 0); true }
        APPCOMMAND_VOLUME_MUTE => { crate::popups::request_vol_osd(); PostMessageW(hwnd, VOLKEY, 2, 0); true }
        APPCOMMAND_MEDIA_PREVIOUSTRACK => { quick::media(0); true }
        APPCOMMAND_MEDIA_PLAY_PAUSE => { quick::media(1); true }
        APPCOMMAND_MEDIA_NEXTTRACK => { quick::media(2); true }
        APPCOMMAND_MEDIA_STOP => { quick::media(3); true }
        APPCOMMAND_MEDIA_PLAY => { quick::media(4); true }
        APPCOMMAND_MEDIA_PAUSE => { quick::media(5); true }
        APPCOMMAND_LAUNCH_APP2 => { open(&wide("calc.exe")); true }
        APPCOMMAND_LAUNCH_APP1 => { open_files_shortcut(); true }
        APPCOMMAND_LAUNCH_MAIL => { open(&wide("mailto:")); true }
        APPCOMMAND_BROWSER_SEARCH => open_launcher(),
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn custom_start_dir_detection_ignores_missing_and_blank_files() {
        let dir = std::env::temp_dir().join(format!("topbar-start-dir-{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("start-dir.txt");

        assert!(!has_custom_start_dir(&file));
        std::fs::write(&file, "  \r\n\t ").unwrap();
        assert!(!has_custom_start_dir(&file));
        std::fs::write(&file, "\u{feff}\"\"\n").unwrap();
        assert!(!has_custom_start_dir(&file));

        std::fs::write(&file, r"D:\Work").unwrap();
        assert!(has_custom_start_dir(&file));
        std::fs::write(&file, winrust_common::THIS_PC).unwrap();
        assert!(has_custom_start_dir(&file));

        let rx = PathBuf::from(r"C:\Program Files\rust-explorer\rust-explorer.exe");
        assert_eq!(files_shortcut_replacement(Some(rx.clone()), true), Some(rx.clone()));
        assert_eq!(files_shortcut_replacement(Some(rx), false), None);
        assert_eq!(files_shortcut_replacement(None, true), None);

        let _ = std::fs::remove_dir_all(&dir);
    }

    #[test]
    fn volume_key_step_matches_windows_default() {
        assert_eq!(volkey_delta(0), Some(2));
        assert_eq!(volkey_delta(1), Some(-2));
        assert_eq!(volkey_delta(2), None);
        assert_eq!(volkey_delta(99), None);
    }
}
