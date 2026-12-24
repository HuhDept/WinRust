//! topbar: starting the bar itself once no CLI mode matched — single-instance guard, windows, hooks, and the message loop.

use super::super::*;
use super::{init_dpi_awareness, main_bar_scale, run_priority_loop};

pub(super) unsafe fn start_main_bar() {
    // Atomic single-instance guard (FindWindow alone raced when two launchers started us at once); the handle lives until exit.
    let m = windows_sys::Win32::System::Threading::CreateMutexW(null(), 0, wide("Local\\topbar-single").as_ptr());
    if m.is_null() || GetLastError() == ERROR_ALREADY_EXISTS || !FindWindowW(wide("topbar").as_ptr(), null()).is_null() {
        return; // already running
    }
    // our Shell_TrayWnd up before Explorer's kept a sign-in Explorer from becoming the shell (no Settings, no Win+I)
    winrust_common::settings::wait_for_explorer(std::time::Duration::from_secs(45));
    let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
    // Without explorer nobody hides minimized windows: they sit as small caption stubs at the bottom left of the screen.
    // ARW_HIDE moves them off screen (this session only: fWinIni 0 does not touch the saved setting).
    let mut mm: MINIMIZEDMETRICS = zeroed();
    mm.cbSize = size_of::<MINIMIZEDMETRICS>() as u32;
    if SystemParametersInfoW(SPI_GETMINIMIZEDMETRICS, mm.cbSize, &mut mm as *mut _ as *mut _, 0) != 0 {
        mm.iArrange |= ARW_HIDE;
        SystemParametersInfoW(SPI_SETMINIMIZEDMETRICS, mm.cbSize, &mut mm as *mut _ as *mut _, 0);
    }
    let (mut gtok, mut gin): (usize, GdiplusStartupInput) = (0, zeroed());
    gin.GdiplusVersion = 1;
    GdiplusStartup(&mut gtok, &gin, null_mut()); // anti-aliased shapes; fill() falls back to GDI if this failed
    winrust_common::style::load_private_fonts(); // Inter for the macOS style, when it ships next to the exe
    TB_MSG.set(RegisterWindowMessageW(wide("TaskbarCreated").as_ptr()));
    SH_MSG.set(RegisterWindowMessageW(wide("SHELLHOOK").as_ptr()));
    init_dpi_awareness();
    barmon::apply(); // the monitor chosen for the main bar (default: the primary one)
    let s = main_bar_scale();
    SCALE.set(s);
    SCALE_BITS.store(s.to_bits(), Relaxed);
    thread::spawn(fly::load_apps); // overlap the shortcut scan with reading tray preferences and pins
    // our own list once the user moved an icon; before that, what Windows 11 shows on its taskbar
    SHOWN.set(std::fs::read_to_string(appdata_file("topbar-tray.txt")).ok().map(|s| s.lines().map(str::to_string).collect()).or_else(windows_promoted));
    load_pins();
    fly::init(GetModuleHandleW(null()));
    thread::spawn(winrust_common::eco::auto_loop); // efficiency mode for background CPU hogs while the Game profile is on
    thread::spawn(winrust_common::mem::auto_loop); // standby purge when memory runs short, switched on from the task manager's Speed page
    let hi = GetModuleHandleW(null());
    let class = wide("topbar");
    let wc = WNDCLASSW { lpfnWndProc: Some(wndproc), hInstance: hi, hCursor: LoadCursorW(null_mut(), IDC_ARROW), lpszClassName: class.as_ptr(), ..zeroed() };
    RegisterClassW(&wc);
    let [bx, by, br, _] = barmon::rect();
    let hwnd = CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_LAYERED, class.as_ptr(), class.as_ptr(), WS_POPUP, bx, by, br - bx, bar_h(), null_mut(), null_mut(), hi, null());
    create_host();
    // The bar may run elevated while apps and explorer do not; UIPI would drop their messages to us (appbar callbacks).
    ChangeWindowMessageFilterEx(hwnd, SH_MSG.get(), MSGFLT_ALLOW, null_mut());
    ChangeWindowMessageFilterEx(hwnd, CALLBACK, MSGFLT_ALLOW, null_mut());
    ChangeWindowMessageFilterEx(hwnd, TB_MSG.get(), MSGFLT_ALLOW, null_mut()); // explorer restarted (it runs unelevated)
    drop_target::install(hwnd); // OLE drops: a file on an app's button opens with it; WM_DROPFILES stays as well
    ChangeWindowMessageFilterEx(hwnd, WM_COPYDATA, MSGFLT_ALLOW, null_mut());
    let fc = wide("topbar_trayfly");
    RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(fly_proc), hInstance: hi, hCursor: LoadCursorW(null_mut(), IDC_ARROW), lpszClassName: fc.as_ptr(), ..zeroed() });
    TRAYFLY.set(CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_LAYERED, fc.as_ptr(), null(), WS_POPUP, 0, 0, 1, 1, null_mut(), null_mut(), hi, null()));
    let tipc = wide("topbar_tip");
    RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(tip_proc), hInstance: hi, lpszClassName: tipc.as_ptr(), ..zeroed() });
    TIPWND.set(CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE, tipc.as_ptr(), null(), WS_POPUP, 0, 0, 1, 1, null_mut(), null_mut(), hi, null()));
    let swc = wide("topbar_alttab");
    RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(sw_proc), hInstance: hi, lpszClassName: swc.as_ptr(), ..zeroed() });
    SWWND.set(CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_TOPMOST, swc.as_ptr(), null(), WS_POPUP, 0, 0, 1, 1, null_mut(), null_mut(), hi, null()));
    let pvc = wide("topbar_preview");
    RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(thumbs::pv_proc), hInstance: hi, hCursor: LoadCursorW(null_mut(), IDC_ARROW), lpszClassName: pvc.as_ptr(), ..zeroed() });
    thumbs::PVWND.set(CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE, pvc.as_ptr(), null(), WS_POPUP, 0, 0, 1, 1, null_mut(), null_mut(), hi, null()));
    OLD_STATE.set(remember_taskbar_state());
    appbar_new(hwnd);
    // Without explorer nobody is the "taskman" window, so Windows treats minimized windows as loose icons and leaves
    // them as caption stubs on the desktop. Becoming that window (what explorer's taskbar does) makes them hide properly
    // and gets us HSHELL_GETMINRECT. Only when explorer's taskbar is absent: with it running its own registration stays.
    if find_other("Shell_TrayWnd").is_null() {
        if let Some(f) = GetProcAddress(GetModuleHandleW(wide("user32.dll").as_ptr()), b"SetTaskmanWindow\0".as_ptr()) {
            std::mem::transmute::<_, unsafe extern "system" fn(HWND) -> i32>(f)(hwnd);
        }
    }
    // window events for the shell (minimize target, HSHELL_FLASH): also next to explorer, whose taskbar we hide
    RegisterShellHookWindow(hwnd);
    hide_taskbar();
    lang::init(hwnd); refresh_lang();
    listen_unlock(hwnd);
    place(hwnd);
    refresh();
    update_remote_fg(GetForegroundWindow());
    quick::refresh();
    announce(); // apps already running re-add their icons to us
    SetTimer(hwnd, 1, 1000, None); // status poll; windows come from win_event
    SetTimer(hwnd, LANG_TIMER, lang::LANG_FAST_MS, None); // lang_ready slows it down when nothing needs the fast tick
    BAR.store(hwnd as isize, Relaxed);
    touchpad::listen(hwnd); // three-finger swipe down: Explorer's own does nothing while its taskbar is hidden
    i18n::shortcuts::allow_broadcast(hwnd as _); // the bar may run elevated, rust-shortcuts does not
    shared::let_users_write();
    hist::init(hwnd);
    island::update(); dim::sync(hwnd); // Dynamic Island (when on) and idle dimming
    bar_anim(hwnd); // the bar slides in (it starts hidden above the screen)
    mac::welcome(); // a first install of Oxid: its welcome page, once
    SetTimer(hwnd, 3, 250, None); // fullscreen watch
    windows_sys::Win32::UI::Accessibility::SetWinEventHook(0x000A, 0x000B, null_mut(), Some(snap_proc), 0, 0, 0); // EVENT_SYSTEM_MOVESIZESTART..END
    // Foreground includes our own popups, so opening Start or another panel dismisses the tray.
    windows_sys::Win32::UI::Accessibility::SetWinEventHook(0x0003, 0x0003, null_mut(), Some(win_event), 0, 0, 0);
    // Minimize start/end, create..hide, name, cloaked/uncloaked (2 = WINEVENT_SKIPOWNPROCESS). Not
    // LOCATIONCHANGE: it fires for every caret and cursor move; a fullscreen switch comes as ABN_FULLSCREENAPP and the 1 s tick
    for (a, b) in [(0x0016, 0x0017), (0x8000, 0x8003), (0x800C, 0x800C), (0x8017, 0x8018)] {
        windows_sys::Win32::UI::Accessibility::SetWinEventHook(a, b, null_mut(), Some(win_event), 0, 0, 2);
    }
    i18n::shortcuts::reload();
    let legacy_shot = opt(Opt::ShotKey);
    if legacy_shot != 0 {
        if i18n::shortcuts::get(i18n::shortcuts::Action::BarScreenshot) == i18n::shortcuts::Action::BarScreenshot.default() {
            let _ = i18n::shortcuts::set(i18n::shortcuts::Action::BarScreenshot, shotcfg::to_shortcut(legacy_shot));
        }
        set_opt(Opt::ShotKey, 0);
    }
    snip::watch_external_capture();
    thread::spawn(|| {
        // every key waits for this thread: a game using all cores must not delay it (#308)
        windows_sys::Win32::System::Threading::SetThreadPriority(windows_sys::Win32::System::Threading::GetCurrentThread(), 15); // THREAD_PRIORITY_TIME_CRITICAL
        let mut hook = SetWindowsHookExW(WH_KEYBOARD_LL, Some(kb_hook), GetModuleHandleW(null()), 0);
        // Windows silently drops a low-level hook that once answers too slowly (busy boot), leaving Win+R, Start and
        // Alt+Tab dead with no explorer to fall back on: set it again now and then. Callbacks run only inside
        // GetMessageW on this thread, so swapping here never delivers a key twice.
        SetTimer(null_mut(), 0, 30_000, None);
        let mut m: MSG = zeroed();
        while winrust_common::msg::next(&mut m) {
            if m.message == WM_TIMER {
                if !REMOTE_FG.load(Relaxed) {
                    let new = SetWindowsHookExW(WH_KEYBOARD_LL, Some(kb_hook), GetModuleHandleW(null()), 0);
                    if !new.is_null() {
                        if !hook.is_null() {
                            UnhookWindowsHookEx(hook);
                        }
                        hook = new;
                    }
                }
            }
        }
    });
    run_priority_loop(|m| fly::start_admin_key(m));
}
