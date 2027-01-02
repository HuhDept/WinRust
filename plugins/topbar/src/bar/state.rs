//! topbar: core bar constants, option table, and shared thread-local/atomic state.
//! (split out of main.rs; shares its items through `super::*`).
use crate::*;
pub(crate) const GOOD: u32 = winrust_common::style::GOOD;
pub(crate) const BAD: u32 = winrust_common::style::BAD;
pub(crate) const WARN: u32 = winrust_common::style::WARN;
pub(crate) const CALLBACK: u32 = WM_APP + 1;
pub(crate) const WM_MOUSELEAVE: u32 = 0x02A3; // not exported under the enabled features
pub(crate) const NO_WINDOW: u32 = 0x0800_0000;
pub(crate) const BAR_H: i32 = 48; // Windows 11's taskbar is 48 px at 100%; a button is the icon plus 8 px of air on each side
// hit-test results. Buttons (Start, pins, windows) are >= 0 in left-to-right order; tray apps are TAPP + index.
pub(crate) const NONE: i32 = -1;
pub(crate) const SEARCH: i32 = -10;
pub(crate) const TRASH: i32 = -40; // Recycle Bin button, right of Task View (#956)
pub(crate) const TASKVIEW: i32 = -14; // Task View button (virtual desktops), right of search (#83)
pub(crate) const CLOCK: i32 = -4;
pub(crate) const LANG: i32 = -6;
pub(crate) const WIFI_I: i32 = -7;
pub(crate) const VOL_I: i32 = -8;
pub(crate) const BAT_I: i32 = -9;
pub(crate) const TAPP: i32 = -1000;
pub(crate) const SHOWDESK: i32 = -13; // the thin strip right of the clock: show desktop (#87)
pub(crate) const GEAR: i32 = -12; // the gear at the left end: the bar's settings window
pub(crate) const TOOLS: i32 = -41; // Win7: the dropdown that holds Search, Task View, Recycle Bin and the gear
/// Registers shell and Settings IPC messages on the main bar window and allows them through UIPI.
pub(crate) unsafe fn register_bar_msgs(hwnd: HWND) {
    TB_MSG.set(RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()));
    OPEN_BAR_SETTINGS_MSG.set(RegisterWindowMessageW(wide("WinRustOpenBarSettings").as_ptr()));
    RELOAD_OPTS_MSG.set(RegisterWindowMessageW(wide("WinRustReloadBarOpts").as_ptr()));
    ChangeWindowMessageFilterEx(hwnd, TB_MSG.get(), MSGFLT_ALLOW, null_mut());
    ChangeWindowMessageFilterEx(hwnd, OPEN_BAR_SETTINGS_MSG.get(), MSGFLT_ALLOW, null_mut());
    ChangeWindowMessageFilterEx(hwnd, RELOAD_OPTS_MSG.get(), MSGFLT_ALLOW, null_mut());
}
pub(crate) const GEAR_X: (i32, i32) = (6, 36); // its left edge and width, before scaling (sc() is applied where used)
pub(crate) const POW_R: i32 = -15; // Restart button next to the clock (#173)
pub(crate) const POW_S: i32 = -16; // Shut down button
pub(crate) const POW_H: i32 = -19; // Hibernate button, next to them where the PC can hibernate
pub(crate) const CPU_METER: i32 = -18;
pub(crate) const KEYB: i32 = -17; // touch keyboard button, in the same pill (#195)
pub(crate) const DEV_I: i32 = -31; // the connected devices' batteries, at the end of the system pill
pub(crate) const BELL: i32 = -30; // the macOS style's notification bell, left of the clock (clear of WinRust's own ids, which grow downwards)
pub(crate) const CLOCK_PAD: i32 = 6; // air on each side of the clock block
pub(crate) const CLOCK_MIN: i32 = 72; // a short date ("1/1/2026") must not make the block hug its edges
pub(crate) const SYS_GRP: i32 = -11; // hover key of the one pill around wifi + volume + battery (they open the same panel)
pub(crate) const FLYOUT_CHANGED: u32 = WM_APP + 22;
pub(crate) const WIN_START: u32 = WM_APP + 10; // posted by the keyboard hook: Win key pressed alone
pub(crate) const ALT_TAB: u32 = WM_APP + 11; // posted by the keyboard hook: Alt+Tab (wp 1 = backwards, lp 1 = move by row)
pub(crate) const WIN_TAB: u32 = WM_APP + 90; pub(crate) const BAR_TOGGLE: u32 = WM_APP + 91; // hook: Win+Tab (#1424) / toggle bar (#2950)
pub(crate) const SHOW_DESKTOP_SHORTCUT: u32 = WM_APP + 92; // posted by the keyboard hook: Show desktop closes our flyouts first
pub(crate) const ALWAYS_ON_TOP: u32 = WM_APP + 93; // posted by the keyboard hook: toggle Always on top (#3943)
pub(crate) const ALT_UP: u32 = WM_APP + 12; // posted by the keyboard hook: Alt released while switching (wp 1 = Esc: cancel)
pub(crate) static SWITCHING: AtomicBool = AtomicBool::new(false); // Alt+Tab switcher open (the hook thread reads it)
pub(crate) static HOT_TASKVIEW: AtomicBool = AtomicBool::new(false); // pointer is on the bar's Task View button (outside-click hook reads it)
pub(crate) static FULLSCREEN: AtomicBool = AtomicBool::new(false);
pub(crate) static DESK_HIDE: AtomicBool = AtomicBool::new(false); // the desktop in front and the pointer away from the bar for 2 s
pub(crate) static BAR: AtomicIsize = AtomicIsize::new(0); // the bar window, for the hook thread
pub(crate) static BAR_TID: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0); // bar/flyout UI thread id, for hook layout snapshots
pub(crate) static OWN_APPBAR: AtomicIsize = AtomicIsize::new(0); // bar being registered via ABM_NEW, before BAR is stored
pub(crate) static HOST_HWND: AtomicIsize = AtomicIsize::new(0); // our Shell_TrayWnd host, readable from any thread
pub(crate) static CLOSING: AtomicBool = AtomicBool::new(false); // close_bar handoff to Explorer is in progress
pub(crate) const WIN_NUM: u32 = WM_APP + 15; // posted by the keyboard hook: Win+1..9,0 (wp 0..9); lp != 0 requests a new instance
pub(crate) const WIN_X: u32 = WM_APP + 17; // posted by the keyboard hook: Win+X = our power-user menu (start_menu)
pub(crate) const FOCUS_WIN: u32 = WM_APP + 44; // posted by fly::focus_when_shown: bring window wp to the front
pub(crate) const TOAST: u32 = WM_APP + 20; // posted by notif::poll: new notifications wait in notif::FRESH
pub(crate) const VOLUME_READ: u32 = WM_APP + 29; // posted by poll_volume's thread: a new volume or output device
pub(crate) const BRIGHTNESS_READ: u32 = WM_APP + 30; // posted by poll_brightness_osd's thread: panel brightness and AC state
pub(crate) const DESKTOP_CHANGED: u32 = WM_APP + 31; // posted by desk_osd watcher when the active virtual desktop changes
pub(crate) const BRIGHTNESS_SET: u32 = WM_APP + 32; // posted by bar::wheel's worker: wheel brightness level (0..=100)
pub(crate) const NEXT_LANG: u32 = WM_APP + 16; // posted by the keyboard hook: Win+Space (wp 1 = Shift held; wp 2 = flyout Alt+Shift/Ctrl+Shift fallback with before-HKL in lp)
pub(crate) const FLASH_TIMER: usize = 47; // the blink of a window asking for attention
pub(crate) const DIM_TIMER: usize = 49; // idle taskbar dimming fade and hover poll
pub(crate) const DIM_CHANGED: u32 = WM_APP + 28; // dim settings updated
pub(crate) const LANG_TIMER: usize = 10; // 9 is the charging animation
pub(crate) const LANG_READY: u32 = WM_APP + 21; // a lang worker has a new label
pub(crate) const TILE_WINDOWS: u32 = WM_APP + 19; // posted by the keyboard hook: Ctrl+Alt+T
pub(crate) const TILER: u32 = WM_APP + 77; // posted by the keyboard hook: a tiler shortcut (wp = tiler::Command)
pub(crate) const HDR_DONE: u32 = WM_APP + 45; // posted by quick::hdr_key: how switching HDR went (wp, see hdr_text)
pub(crate) const VOLKEY: u32 = WM_APP + 14; // posted by the keyboard hook: a volume key (wp 0 up, 1 down, 2 mute)
pub(crate) const WIN_PANEL: u32 = WM_APP + 39; // Win+A / G / N / P without Explorer
pub(crate) const WIN_V: u32 = WM_APP + 18; // posted by the keyboard hook: Win+V with no explorer (our clipboard history, #171)
pub(crate) const WIN_ARROW: u32 = WM_APP + 26; // posted by the keyboard hook: Win+arrow with no explorer (wp 0 left, 1 right, 2 up, 3 down; lp 1 = Shift)
pub(crate) const WIN_MIN: u32 = WM_APP + 25; // posted by the keyboard hook with no explorer: wp 0 Win+M, 1 Win+Shift+M, 2 Win+Home
pub(crate) const WIN_EMOJI: u32 = WM_APP + 23; // not 22: that is FLYOUT_CHANGED // posted by the keyboard hook: Win+. / Win+; with no explorer (#581)
pub(crate) const EXPLORER_GONE: u32 = WM_APP + 24; // posted by watch_explorer: the process of explorer's taskbar ended
pub(crate) const CLOSE_HOST: u32 = WM_APP + 27; // sent by close_bar: wp 0 = release host for Explorer, 1 = restore after rollback
pub(crate) const HOST_TIMER: usize = 48; // tray host gone with explorer: is the new explorer the shell yet (host_back)
pub(crate) const EJECT_TIMER: usize = 60; // USB removal: deferred Safely Remove leftover prune (not FLASH_TIMER=47)
pub(crate) const SNIP: u32 = WM_APP + 13; // posted by the keyboard hook: PrtSc / Win+Shift+S with no explorer to handle them
pub(crate) static EXPLORER_UP: AtomicBool = AtomicBool::new(true); // explorer's taskbar exists (it handles PrtSc itself then); refreshed by the bar
pub(crate) static RTASKMGR_INSTALLED: AtomicBool = AtomicBool::new(false); // refreshed off the keyboard hook thread (#4474)
/// Windows' own Win+Space switcher lives in Explorer (#400: seen as the shell with no taskbar but ours).
pub(crate) fn system_switcher() -> bool {
    EXPLORER_UP.load(Relaxed) || SHELL_EXPLORER.load(Relaxed)
}
pub(crate) struct Pin {
    pub(crate) lnk: Vec<u16>,
    pub(crate) target: String, // lower-case exe path, "" if unknown
    pub(crate) args: String,   // what the shortcut passes to it (browser profile), "" if none
    pub(crate) aumid: String,  // lower-case AppUserModelID the shortcut carries (a browser profile's own, #132), "" if none
    pub(crate) icon: HICON,
    pub(crate) file_manager: bool,
}
#[derive(Clone)]
pub(crate) struct Btn {
    pub(crate) pin: Option<usize>,
    pub(crate) wins: Vec<HWND>,
    pub(crate) icon: HICON, // the window's icon for unpinned buttons, looked up on refresh, not every animation frame
    pub(crate) mon: isize, // the other monitor whose bar alone shows it; 0 = the main bar
    pub(crate) title: String,
}
/// One notification-area icon, as an app registered it through Shell_NotifyIcon (we own the "Shell_TrayWnd" they talk to).
pub(crate) struct TIcon {
    pub(crate) hwnd: HWND, // the app's callback window
    pub(crate) uid: u32,
    pub(crate) guid: [u8; 16], // zero unless the app identifies the icon by GUID
    pub(crate) pid: u32,       // process that registered the icon: a GUID icon may only be changed by it
    pub(crate) icon: HICON,    // our own copy
    pub(crate) cb: u32,        // uCallbackMessage
    pub(crate) ver: u32,       // NIM_SETVERSION value; >= 4 means the NOTIFYICON_VERSION_4 message format
    pub(crate) hidden: bool,
    pub(crate) standard_tip: bool,
    pub(crate) tip: String,
    pub(crate) overflow_key: String, // stable per-icon key for the order inside the chevron
    pub(crate) key: String, // owner exe file name, lower-case: what the "keep on the bar" choice is stored under
}
#[repr(C)]
pub(crate) struct Cds {
    pub(crate) dw: usize,
    pub(crate) cb: u32,
    pub(crate) p: *const u8,
}
pub(crate) use super::opts::{Opt, OPTS};
thread_local! {
    pub(crate) static HOST: Cell<HWND> = const { Cell::new(null_mut()) };
    pub(crate) static SKIP: RefCell<Vec<HWND>> = const { RefCell::new(Vec::new()) }; // windows their app took off the taskbar (ITaskbarList::DeleteTab)
    pub(crate) static PINS: RefCell<Vec<Pin>> = const { RefCell::new(Vec::new()) };
    pub(crate) static BTNS: RefCell<Vec<Btn>> = const { RefCell::new(Vec::new()) }; // [0] is always Start (pin None, no wins)
    pub(crate) static BUTTON_ORDER: RefCell<Vec<DragButton>> = const { RefCell::new(Vec::new()) };
    pub(crate) static TAPPS: RefCell<Vec<TIcon>> = const { RefCell::new(Vec::new()) };
    pub(crate) static SHOWN: RefCell<Option<Vec<String>>> = const { RefCell::new(None) }; // tray icons kept on the bar (by exe); None = none: every tray icon lives in the chevron flyout
    pub(crate) static TRAYFLY: Cell<HWND> = const { Cell::new(null_mut()) };
    pub(crate) static HOT: Cell<i32> = const { Cell::new(NONE) };
    pub(crate) static ORDER: RefCell<Vec<HWND>> = const { RefCell::new(Vec::new()) }; // unpinned windows in the order their buttons were added
    // the per-pixel compositing snapshot of the bar's background, kept across paints so the screen-sized copy is
    // not reallocated every frame. The main bar and each secondary bar share it; their paints never interleave.
    pub(crate) static BG_SNAP: RefCell<Vec<u32>> = const { RefCell::new(Vec::new()) };
    pub(crate) static HV: RefCell<HashMap<i32, (f32, u64)>> = RefCell::new(HashMap::new()); // hover fade per element: (0..1, last update ms)
    pub(crate) static BUSY: Cell<bool> = const { Cell::new(false) }; // a fade is still running: the painter asks for another frame
    pub(crate) static BAR_P: Cell<f32> = const { Cell::new(0.0) }; // bar slide: 0 = off screen, 1 = in place
    pub(crate) static SCALE: Cell<f32> = const { Cell::new(0.0) }; // 0 = not set on this thread, see display_scale
    pub(crate) static FS_WND: Cell<isize> = const { Cell::new(0) }; // the window last seen fullscreen (fullscreen_now)
    pub(crate) static OLD_STATE: Cell<usize> = const { Cell::new(ABS_ALWAYSONTOP as usize) };
    pub(crate) static BAT: Cell<(i32, bool)> = const { Cell::new((-1, false)) }; // (percent or -1 = no battery, on AC)
    pub(crate) static VOL: Cell<(i32, bool)> = const { Cell::new((-1, false)) }; // (percent or -1 = unknown, muted)
    pub(crate) static WIFI: Cell<i32> = const { Cell::new(-1) }; // signal quality 0..100, -1 = not on wifi
    pub(crate) static INET: Cell<bool> = const { Cell::new(true) }; // Windows sees a way to the internet (any adapter)
    pub(crate) static TB_MSG: Cell<u32> = const { Cell::new(0) }; // "TaskbarCreated"
    pub(crate) static OPEN_BAR_SETTINGS_MSG: Cell<u32> = const { Cell::new(0) }; // "WinRustOpenBarSettings"
    pub(crate) static RELOAD_OPTS_MSG: Cell<u32> = const { Cell::new(0) }; // "WinRustReloadBarOpts"
    pub(crate) static EXP_TRAY: Cell<HWND> = const { Cell::new(null_mut()) }; // explorer's taskbar we registered with
    pub(crate) static OVERLAYS: RefCell<Vec<(HWND, HICON)>> = const { RefCell::new(Vec::new()) };
    pub(crate) static FLASH: RefCell<Vec<HWND>> = const { RefCell::new(Vec::new()) }; // windows asking for attention (FlashWindowEx) until activated (#129)
    pub(crate) static FLASH_ON: Cell<bool> = const { Cell::new(true) }; // blink phase of the flashing buttons/tray icons, toggled by FLASH_TIMER
}
pub(crate) static SCALE_BITS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0x3F80_0000); // 1.0f32 shared across worker threads
// ---------- taskbar / appbar ----------
pub(crate) const FCELL: i32 = 38;
#[cfg(test)]
mod tests {
    use super::*;

    /// The first arm that matches takes a tick: HOST_TIMER was once 45, a number `bar::timer` uses for a drag, and never ran.
    #[test]
    fn named_bar_timers_do_not_reuse_a_number_of_bar_timer() {
        let used: Vec<usize> = include_str!("timer.rs").split("wp == ").skip(1)
            .filter_map(|s| s.split(|c: char| !c.is_ascii_digit()).next()?.parse().ok()).collect();
        assert!(used.contains(&45));
        let named = [HOST_TIMER, FLASH_TIMER, DIM_TIMER, LANG_TIMER, UNLOCK_TIMER, tray::hover::TIMER, EJECT_TIMER, TASKBAR_REHIDE_TIMER];
        for (i, t) in named.iter().enumerate() { assert!(!used.contains(t) && !named[..i].contains(t), "{t}"); }
    }
}
