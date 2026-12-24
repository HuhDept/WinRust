//! veloce: a floating bar of pills (launcher, clock, date, cpu, memory) at the top of the primary monitor, drawn with
//! Direct3D 11 / Direct2D / DirectWrite through DirectComposition. It runs in overlay mode on top of a running
//! explorer.exe and changes nothing in the system: close it and everything is as before.
//!
//! main.rs is the bar window: DPI awareness, the bar `HWND`, its message procedure and the state it keeps.
//! `popup` is the flyout window a pill opens. Pure and tested: `palette` (tokens), `config` (which modules go
//! where), `files` (finding and watching both files), `layout` (taffy Flexbox, hit tests), `scene` / `bar` /
//! `flyout` (what is drawn), `anim` (fades), `calendar` (dates) and the arithmetic of `modules`. The GPU part is
//! `renderer`. Saving `palette.toml` or `veloce.toml` applies within about two seconds, no restart needed.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![cfg_attr(not(windows), allow(dead_code))]

#[cfg(windows)]
#[macro_use]
extern crate winrust_common;

mod actions;
mod anim;
mod bar;
mod calendar;
mod calc;
mod clips;
mod commands;
mod config;
mod dock;
#[cfg(windows)]
mod dockwin;
#[cfg(windows)]
mod desk;
#[cfg_attr(not(windows), allow(dead_code))]
mod deskicons;
mod files;
mod finder;
mod flyout;
#[cfg_attr(not(windows), allow(dead_code))]
mod keys;
mod launcher;
mod layout;
// The network rule shared with topbar. Included by path, not through winrust-common, because that crate builds only
// on Windows and the status tests run anywhere.
#[path = "../../../common/src/link.rs"]
mod link;
#[cfg_attr(not(windows), allow(dead_code))]
mod logo;
mod modules;
#[cfg_attr(not(windows), allow(dead_code))]
mod notes;
#[cfg(windows)]
mod notif;
mod palette;
#[cfg(windows)]
mod popup;
#[cfg_attr(not(windows), allow(dead_code))]
mod quick;
#[cfg_attr(not(windows), allow(dead_code))]
mod runcopy;
#[cfg(windows)]
mod radio;
#[cfg(windows)]
mod renderer;
mod scene;
mod shell;
mod status;
#[cfg_attr(not(windows), allow(dead_code))]
mod tray;
#[cfg(windows)]
mod tip;
#[cfg(windows)]
mod traywin;

#[cfg(not(windows))]
fn main() {
    eprintln!("veloce runs only on Windows");
}

#[cfg(windows)]
fn main() {
    use crate::runcopy::{Args, sys as run};
    let args = Args::parse(&std::env::args().skip(1).collect::<Vec<_>>());
    // Started at sign-in: a debug build is a console program, and its console (which would end veloce when closed)
    // is let go at once.
    if args.autostart {
        // SAFETY: no pointers; this process's console only.
        let _ = unsafe { windows::Win32::System::Console::FreeConsole() };
        // With no console, veloce's messages go to %LOCALAPPDATA%\Veloce\veloce.log.
        run::log_to_file();
    }
    // After a crash or a kill: give the taskbar and the full work area back, then end.
    if args.restore {
        win::restore_after_crash();
        return;
    }
    // The watcher of a running veloce (`runcopy`).
    if let Some(pid) = args.watch {
        run::watch(pid, win::restore_after_crash);
        return;
    }
    if args.no_autostart {
        let ok = run::set_autostart(false);
        eprintln!("veloce: {}", if ok { "no longer starts at sign-in" } else { "could not remove the sign-in entry" });
        return;
    }
    // From a copy, so a rebuild finds veloce.exe free.
    if run::relaunch_from_copy(&args) {
        return;
    }
    run::enter_home(&args);
    run::take_over();
    if args.autostart {
        shell::sys::wait_for_taskbar();
    }
    if let Err(e) = win::run() {
        eprintln!("veloce: {e}");
        std::process::exit(1);
    }
}

/// What a right-click on a dock icon adds to veloce's menu: the icon's windows (window, title), the one in front, and
/// what starts one more of its app.
#[cfg(windows)]
#[derive(Default)]
pub(crate) struct DockMenu {
    pub windows: Vec<(isize, String)>,
    pub front: isize,
    pub new: Option<String>,
}

/// Menu ids of a dock icon's windows, and how many are listed.
#[cfg(windows)]
const MENU_FIRST_WINDOW: u32 = 100;
#[cfg(windows)]
const MENU_WINDOWS: usize = 20;

#[cfg(windows)]
mod win {
    use crate::anim::{self, Fade};
    use crate::{DockMenu, MENU_FIRST_WINDOW, MENU_WINDOWS};
    use crate::bar::{self, BarStyle, Measured, PillContent};
    use crate::config::{Config, ModuleKind};
    use crate::dockwin::Dock;
    use crate::files::{self, Watch};
    use crate::flyout;
    use crate::layout::{self, BarLayout, Bounds};
    use crate::modules::sys::{Sampler, local_time};
    use crate::palette::Palette;
    use crate::popup::Flyout;
    use crate::renderer::{Frame, Gpu, Renderer};
    use crate::scene::{Font, Weight};
    use crate::shell::sys as shell;
    use std::sync::atomic::{AtomicU32, Ordering};
    use std::cell::RefCell;
    use std::rc::Rc;
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
    use windows::Win32::Graphics::Gdi::{GetMonitorInfoW, HMONITOR, MONITOR_DEFAULTTOPRIMARY, MONITORINFO, MonitorFromPoint, ValidateRect};
    use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::SystemInformation::GetTickCount64;
    use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForMonitor, MDT_EFFECTIVE_DPI, SetProcessDpiAwarenessContext};
    use windows::Win32::UI::Input::KeyboardAndMouse::{TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VK_ESCAPE};
    use windows::Win32::UI::Shell::ABN_FULLSCREENAPP;
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows::core::{PCWSTR, Result, w};

    const CLASS: PCWSTR = w!("WinRustVeloce");
    const PILL_CLASS: PCWSTR = w!("WinRustVelocePill");
    /// Posted to the host window: monitor or DPI changed, lay the bar out again (not from inside a pill's handler).
    const WM_APP_PLACE: u32 = WM_APP + 1;
    /// Windows opened, closed or came to the front: the dock is read again once they settle.
    const DOCK_TIMER: usize = 3;
    /// A fullscreen app was reported: checked again once the window in front has settled.
    const FULLSCREEN_TIMER: usize = 7;
    /// After a Win key shortcut: the strips are reserved again, at once and on this timer's few ticks. Pressing Win
    /// shows the auto-hidden Windows taskbar for a moment and Explorer works out the work area again without the bar's
    /// strip: a window opened by Win+1 then covered the bar.
    const WORKAREA_TIMER: usize = 8;
    const WORKAREA_MS: u32 = 150;
    const WORKAREA_TICKS: u32 = 8;
    const FULLSCREEN_SETTLE_MS: u32 = 300;
    const DOCK_SETTLE_MS: u32 = 60;
    /// "TaskbarCreated": explorer (re)started; its appbar list is empty and its taskbar visible again.
    static TASKBAR_CREATED: AtomicU32 = AtomicU32::new(0);
    const CLOCK_TIMER: usize = 1;
    const ANIM_TIMER: usize = 2;
    /// From `Win32_UI_Controls`, which this program needs for nothing else.
    pub(crate) const WM_MOUSELEAVE: u32 = 0x02A3;
    /// A click on the pill whose flyout just closed (by that very click) must not open it again.
    const REOPEN_GUARD_MS: u64 = 400;

    /// One pill on screen. Each pill is a window of its own, so the gaps between pills belong to no window of
    /// veloce and clicks there reach whatever is below, in any program. (A window region cut to the pills hides
    /// DirectComposition content, so one wide window cannot do it.)
    struct PillWindow {
        hwnd: HWND,
        /// Screen rectangle the window was last moved to.
        rect: RECT,
        renderer: Option<Renderer>,
        tracking_leave: bool,
    }

    pub(crate) struct App {
        /// The hidden host window: timers, display changes and the message loop's end.
        hwnd: HWND,
        pub(crate) palette: Palette,
        pub(crate) config: Config,
        pub(crate) sampler: Sampler,
        /// Both settings files, polled on every clock tick.
        watch: Watch,
        /// The left, center and right modules, flattened in the order of `layout.pills`.
        modules: Vec<ModuleKind>,
        /// The group (0 left, 1 center, 2 right) of each of `modules`.
        module_group: Vec<usize>,
        /// The module index of each shown pill: a module with nothing to show (no battery) has no pill.
        visible: Vec<usize>,
        /// How many shown pills are in the left, center and right group.
        group_sizes: [usize; 3],
        pub(crate) scale: f32,
        monitor: Bounds,
        width: i32,
        height: i32,
        layout: BarLayout,
        /// GPU shared by the pill windows; None until first drawn and after the device was lost.
        gpu: Option<Rc<Gpu>>,
        pills: Vec<PillWindow>,
        items: Vec<PillContent>,
        /// Measured icon and text widths of each pill, from the last layout.
        measured: Vec<Measured>,
        hovered: Option<usize>,
        pressed: Option<usize>,
        /// Hover shade of each pill.
        hover: Vec<Fade>,
        pub(crate) flyout: Option<Flyout>,
        /// The pill whose flyout closed because it lost focus, and when.
        last_close: Option<(usize, u64)>,
        anim_running: bool,
        anim_last: u64,
        /// The first frame reached the screen (for the debug trace).
        shown_once: bool,
        /// Registered as an appbar with the taskbar hidden (`hide_taskbar`).
        took_taskbar: bool,
        /// The bar and dock are hidden for a fullscreen app.
        fullscreen: bool,
        /// Ticks of `WORKAREA_TIMER` left.
        workarea_ticks: u32,
        pub(crate) dock: Option<Dock>,
        /// Switched to the Windows taskbar from the menu: taskbar shown, no dock, until switched back.
        windows_mode: bool,
        /// Width of each `width_template` at the font size it was measured at: measuring its twenty variants on every
        /// clock tick would be waste. Cleared when the renderer is made anew (font or DPI change).
        template_widths: std::collections::HashMap<(String, u32), f32>,
        /// The tray icon under the pointer on the bar, for its tooltip.
        tip_icon: Option<usize>,
    }

    thread_local! {
        static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    }

    /// Runs `f` on the app state. None while the state is missing or already borrowed: a message sent to a window
    /// from inside another handler (SetWindowPos, DestroyWindow) then gets the default handling instead of a panic.
    pub(crate) fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
        APP.with(|cell| {
            let mut guard = cell.try_borrow_mut().ok()?;
            guard.as_mut().map(f)
        })
    }

    pub(crate) fn log(what: &str, e: &windows::core::Error) {
        eprintln!("veloce: {what}: {e}");
    }

    /// Startup and drawing steps, printed in a debug build's console only, so a bar that does not show can be traced.
    macro_rules! trace {
        ($($t:tt)*) => {
            if cfg!(debug_assertions) {
                eprintln!("veloce: {}", format_args!($($t)*));
            }
        };
    }

    /// The window in front, as its top-level window, and its class name.
    fn front() -> Option<(HWND, String)> {
        use windows::Win32::UI::WindowsAndMessaging::{GA_ROOT, GetAncestor, GetClassNameW, GetForegroundWindow};
        // SAFETY: plain lookups of the window in front and its class name into our buffer.
        unsafe {
            let h = GetForegroundWindow();
            if h.is_invalid() {
                return None;
            }
            let root = GetAncestor(h, GA_ROOT);
            let h = if root.is_invalid() { h } else { root };
            let mut class = [0u16; 64];
            let n = GetClassNameW(h, &mut class).max(0) as usize;
            Some((h, String::from_utf16_lossy(&class[..n])))
        }
    }

    fn front_class() -> String {
        front().map_or_else(|| "nothing".into(), |(_, c)| c)
    }

    /// Whether an app covers the bar's whole monitor from the front: not a desktop (Explorer's or WinRust's, class
    /// "Progman", or a "WorkerW"), not veloce's own windows, and not a window that leaves part of the monitor free.
    fn fullscreen_in_front() -> bool {
        use windows::Win32::System::Threading::GetCurrentProcessId;
        use windows::Win32::UI::WindowsAndMessaging::{GetWindowRect, GetWindowThreadProcessId, IsIconic};
        let Some((h, class)) = front() else { return false };
        if matches!(class.as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd") {
            return false;
        }
        let Some(m) = primary_monitor() else { return false };
        let mut r = RECT::default();
        let mut pid = 0;
        // SAFETY: plain reads of a window's owner, state and rectangle.
        unsafe {
            GetWindowThreadProcessId(h, Some(&mut pid));
            if pid == GetCurrentProcessId() || IsIconic(h).as_bool() || GetWindowRect(h, &mut r).is_err() {
                return false;
            }
        }
        r.left <= m.left && r.top <= m.top && r.right >= m.right && r.bottom >= m.bottom
    }

    pub(crate) fn now_ms() -> u64 {
        // SAFETY: plain value out.
        unsafe { GetTickCount64() }
    }

    pub fn run() -> Result<()> {
        // Before any window exists, so every coordinate the bar gets is in physical pixels of its monitor.
        // SAFETY: process-wide setting without pointers. It fails only if a manifest set it already.
        if let Err(e) = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) } {
            log("SetProcessDpiAwarenessContext", &e);
        }
        // Core Audio (the volume pill) needs COM on this thread.
        // SAFETY: once, on the UI thread, before any COM object exists.
        let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
        trace!("starting in {}", std::env::current_dir().map(|d| d.display().to_string()).unwrap_or_default());
        let hwnd = create_window()?;
        trace!("host window created");
        crate::runcopy::sys::accept_quit(hwnd);
        crate::runcopy::sys::start_watcher();
        crate::runcopy::sys::refresh_autostart();
        // Ctrl+C, a closed console or a panic must give the taskbar back too.
        shell::restore_on_abnormal_exit();
        // SAFETY: a static string.
        TASKBAR_CREATED.store(unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) }, Ordering::SeqCst);
        crate::popup::register()?;
        crate::tip::register()?;
        crate::dockwin::register()?;
        crate::dockwin::watch_windows();
        crate::keys::sys::start(hwnd);
        crate::clips::sys::listen(hwnd);
        // The launcher's app list: read once in the background now (a few hundred ms), so it is there on first use.
        winrust_common::apps::refresh_if_older(std::time::Duration::ZERO);
        let mut watched = files::candidates(Palette::FILE);
        watched.extend(files::candidates(Config::FILE));
        let mut app = App {
            hwnd,
            palette: files::settle(Palette::find(), None),
            config: files::settle(Config::find(), None),
            modules: Vec::new(),
            module_group: Vec::new(),
            visible: Vec::new(),
            group_sizes: [0; 3],
            sampler: Sampler::default(),
            watch: Watch::new(watched),
            scale: 1.0,
            monitor: Bounds::default(),
            width: 0,
            height: 0,
            layout: BarLayout::default(),
            gpu: None,
            pills: Vec::new(),
            items: Vec::new(),
            measured: Vec::new(),
            hovered: None,
            pressed: None,
            hover: Vec::new(),
            flyout: None,
            last_close: None,
            anim_running: false,
            anim_last: 0,
            shown_once: false,
            took_taskbar: false,
            fullscreen: false,
            workarea_ticks: 0,
            dock: None,
            windows_mode: false,
            template_widths: std::collections::HashMap::new(),
            tip_icon: None,
        };
        trace!("settings: {} / {}", source(Palette::find()), source(Config::find()));
        app.set_modules();
        trace!("modules: {:?}", app.modules);
        APP.with(|cell| *cell.borrow_mut() = Some(app));
        with_app(|a| {
            a.sampler.tick(&a.modules);
            a.refresh_items();
            trace!("{} pills to show", a.items.len());
            a.place();
            a.arm_clock();
        });
        trace!("running; Esc on the bar quits");
        message_loop();
        trace!("message loop ended");
        // Release the GPU and composition objects while the thread that made them still runs.
        APP.with(|cell| cell.borrow_mut().take());
        crate::traywin::destroy();
        crate::desk::stop();
        shell::restore();
        trace!("taskbar given back");
        Ok(())
    }

    /// A borderless, always-on-top, taskbar-less window whose only content is DirectComposition's, so its transparent
    /// parts stay truly transparent. The bar and the flyouts are made the same way.
    pub(crate) fn create_layer_window(class: PCWSTR, title: PCWSTR, x: i32, y: i32, w: i32, h: i32) -> Result<HWND> {
        // SAFETY: a window of a class this program registered; the strings are static.
        unsafe {
            let instance = GetModuleHandleW(None)?;
            CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                class,
                title,
                WS_POPUP | WS_VISIBLE,
                x,
                y,
                w,
                h,
                None,
                None,
                Some(instance.into()),
                None,
            )
        }
    }

    pub(crate) fn register_class(class: PCWSTR, proc: WNDPROC) -> Result<()> {
        // SAFETY: registering a class whose strings are static.
        unsafe {
            let instance = GetModuleHandleW(None)?;
            let wc = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: proc,
                hInstance: instance.into(),
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                lpszClassName: class,
                ..Default::default()
            };
            if RegisterClassExW(&wc) == 0 {
                return Err(windows::core::Error::from_thread());
            }
        }
        Ok(())
    }

    /// The host: a 1x1 tool window, fully transparent and click-through, so it never shows and never takes clicks.
    /// Top-level, not message-only, so it still gets WM_DISPLAYCHANGE. It is the bar's appbar, and it is shown
    /// (though nothing of it can be seen): Explorer leaves out the appbars of hidden windows when it works out the
    /// work area again, and then maximized windows covered the bar and the desktop laid its icons out under it.
    fn create_window() -> Result<HWND> {
        register_class(CLASS, Some(wnd_proc))?;
        register_class(PILL_CLASS, Some(pill_proc))?;
        // SAFETY: a window of a class this program registered; the strings are static.
        unsafe {
            let instance = GetModuleHandleW(None)?;
            let style = WS_EX_TOOLWINDOW | WS_EX_LAYERED | WS_EX_TRANSPARENT | WS_EX_NOACTIVATE;
            let h = CreateWindowExW(style, CLASS, w!("veloce"), WS_POPUP, 0, 0, 1, 1, None, None, Some(instance.into()), None)?;
            let _ = SetLayeredWindowAttributes(h, windows::Win32::Foundation::COLORREF(0), 0, LWA_ALPHA);
            let _ = ShowWindow(h, SW_SHOWNOACTIVATE);
            Ok(h)
        }
    }

    fn message_loop() {
        let mut msg = MSG::default();
        // SAFETY: the standard loop over this thread's queue; GetMessage returns -1 on error, 0 on WM_QUIT.
        unsafe {
            while GetMessageW(&mut msg, None, 0, 0).0 > 0 {
                let _ = TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }
    }

    impl App {
        /// Flattens the configured groups into the pill order.
        fn set_modules(&mut self) {
            let groups = self.config.groups.as_array();
            self.modules = groups.iter().flat_map(|g| g.iter().copied()).collect();
            self.module_group = groups.iter().enumerate().flat_map(|(gi, g)| std::iter::repeat_n(gi, g.len())).collect();
            self.visible.clear();
            self.items.clear();
            // The tray window exists only while the bar shows a tray: without it in veloce.toml, apps' icons go
            // straight to Explorer as if veloce were not running.
            let want = self.modules.contains(&ModuleKind::Tray);
            if want != crate::traywin::exists() {
                if want {
                    crate::traywin::create(self.hwnd);
                } else {
                    crate::traywin::destroy();
                }
            }
        }

        pub(crate) fn font_px(&self) -> f32 {
            self.palette.text.font_size * self.scale
        }

        /// Width of `text` in the bar's text font and size, in pixels (0 before the renderer exists).
        pub(crate) fn measure_ui(&self, text: &str) -> f32 {
            if text.is_empty() {
                return 0.0;
            }
            self.gpu.as_ref().and_then(|g| g.measure(text, Font::Ui, self.font_px(), Weight::Regular).ok()).unwrap_or(0.0)
        }

        /// Reads both settings files again and rebuilds what depends on them. A file that does not parse keeps the
        /// settings in use, so a typo while editing does not throw the bar back to its defaults.
        fn reload(&mut self) {
            self.close_flyout(false);
            self.palette = files::settle(Palette::find(), Some(std::mem::take(&mut self.palette)));
            self.config = files::settle(Config::find(), Some(std::mem::take(&mut self.config)));
            self.set_modules();
            self.refresh_items();
            // Font and sizes may have changed: new window height, new text formats, new layout.
            self.place();
        }

        /// Moves the window over the top of the primary monitor for the current DPI and rebuilds the GPU resources.
        fn place(&mut self) {
            self.close_flyout(false);
            self.no_tip();
            crate::keys::sys::set_enabled(self.config.win_key && !self.windows_mode, self.config.remote_keys);
            trace!("desktop: {:?}{}", self.config.desktop, if self.windows_mode { " (Windows taskbar mode: Windows' desktop)" } else { "" });
            let Some(mon) = primary_monitor() else {
                eprintln!("veloce: no primary monitor found");
                return;
            };
            self.monitor = Bounds {
                x: mon.left as f32,
                y: mon.top as f32,
                w: (mon.right - mon.left) as f32,
                h: (mon.bottom - mon.top) as f32,
            };
            let dpi = monitor_dpi(primary_hmonitor());
            self.scale = if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 };
            let l = &self.palette.layout;
            self.width = mon.right - mon.left;
            self.height = ((l.top_margin + l.bar_height) * self.scale).ceil() as i32;
            trace!(
                "bar at {},{} size {}x{} (dpi scale {}), monitor {}x{}",
                mon.left, mon.top, self.width, self.height, self.scale, mon.right - mon.left, mon.bottom - mon.top
            );
            let bottom = self.place_dock();
            self.take_taskbar(mon, bottom);
            // After the strips are reserved: WinRust's desktop lays its icons out from the work area it finds at start.
            let screen = (mon.right - mon.left, mon.bottom - mon.top, (self.scale * 100.0).round() as u32);
            crate::desk::sync(self.config.desktop == crate::config::Desktop::WinRust && !self.windows_mode, screen);
            // Size, DPI or font changed: new GPU resources, text formats and pill windows' surfaces.
            self.drop_gpu();
            self.paint();
        }

        /// With `hide_taskbar`: hides the Windows taskbar and reserves the bar's strip; without it, gives both back.
        fn take_taskbar(&mut self, mon: RECT, bottom: i32) {
            if !self.config.hide_taskbar || self.windows_mode {
                if self.took_taskbar {
                    shell::restore();
                    self.took_taskbar = false;
                    trace!("taskbar given back");
                }
                return;
            }
            if !self.took_taskbar {
                shell::appbar_new(self.hwnd);
                self.took_taskbar = true;
            }
            // Hide first: setting the taskbar to auto-hide makes explorer work out the work area again, and the strip
            // reserved after that is the one that stays.
            shell::hide_taskbar();
            shell::reserve(self.hwnd, (mon.left, mon.top, mon.right, mon.bottom), self.height, bottom);
            if let Some(d) = &self.dock {
                shell::reserve_bottom(d.hwnd, (mon.left, mon.top, mon.right, mon.bottom), bottom);
            }
            trace!("taskbar hidden, top {} px and bottom {bottom} px reserved", self.height);
            self.clear_desktop_icons();
        }

        /// Explorer's desktop keeps its icons where they were: moves the ones under the bar (WinRust's desktop lays its
        /// icons out from the work area itself). Also a few seconds after start, when Explorer has laid out its
        /// desktop, and when the work area was reset (Explorer then lays the icons out again).
        fn clear_desktop_icons(&self) {
            if !self.took_taskbar || self.config.desktop != crate::config::Desktop::Windows {
                return;
            }
            let Some(mon) = primary_monitor() else { return };
            let bottom = self.dock.as_ref().map_or(0, |d| d.reserved());
            let area = (mon.left, mon.top + self.height, mon.right, mon.bottom - bottom);
            crate::deskicons::sys::clear(area, (mon.left, mon.top, mon.right, mon.bottom));
        }

        /// Creates, places or removes the dock; returns the strip it keeps at the bottom of the screen.
        fn place_dock(&mut self) -> i32 {
            if !self.config.dock.enabled || self.windows_mode {
                if let Some(d) = self.dock.take() {
                    shell::remove_bottom();
                    // SAFETY: our own window; its handler finds no dock any more.
                    let _ = unsafe { DestroyWindow(d.hwnd) };
                }
                return 0;
            }
            if self.dock.is_none() {
                match Dock::new() {
                    Ok(d) => self.dock = Some(d),
                    Err(e) => {
                        log("dock", &e);
                        return 0;
                    }
                }
            }
            let Some(d) = self.dock.as_mut() else { return 0 };
            let c = &self.config.dock;
            d.place(self.monitor, self.scale, &self.palette, c.icon_size, &c.pinned);
            d.reserved()
        }

        /// A window opened, closed, or came to the front: read the dock again once things settle.
        pub(crate) fn dock_changed(&mut self) {
            if self.dock.is_some() {
                // SAFETY: a timer on our own window; setting it again pushes it back (events come in bursts).
                unsafe { SetTimer(Some(self.hwnd), DOCK_TIMER, DOCK_SETTLE_MS, None) };
            }
        }

        fn refresh_dock(&mut self) {
            if self.dock.as_mut().is_some_and(Dock::refresh) {
                self.paint_dock();
            }
        }

        /// Draws the dock; on a lost device builds the GPU objects again and draws everything.
        pub(crate) fn paint_dock(&mut self) {
            if !self.ensure_gpu() {
                return;
            }
            let Some(gpu) = self.gpu.clone() else { return };
            let Some(d) = self.dock.as_mut() else { return };
            if !d.paint(&gpu, &self.palette) {
                eprintln!("veloce: GPU device lost, recreating");
                self.drop_gpu();
                self.paint();
            }
        }

        /// The right-click menu of the bar and the dock: veloce in the taskbar's place, or the Windows taskbar back;
        /// and quitting.
        /// The bar's and the dock's right-click menu. `pin`: the dock icon right-clicked, its pin and whether it is
        /// pinned now, for "Pin to dock" / "Unpin from dock" at the top.
        pub(crate) fn show_menu(&mut self, pin: Option<(String, bool)>, dock: DockMenu) {
            let Some(owner) = self.pills.first().map(|p| p.hwnd) else { return };
            let pin_label = pin_label(pin.as_ref().is_some_and(|(_, on)| *on));
            let windows = t!("Панель задач Windows", "Windows taskbar", ja: "Windows タスクバー",
                pt: "Barra de tarefas do Windows", zh: "Windows 任务栏", tw: "Windows 工作列", ko: "Windows 작업 표시줄",
                cs: "Hlavní panel Windows", es: "Barra de tareas de Windows", de: "Windows-Taskleiste",
                fr: "Barre des tâches Windows", tr: "Windows görev çubuğu");
            let new_window = t!("Новое окно", "New window", ja: "新しいウィンドウ", pt: "Nova janela", zh: "新建窗口", tw: "新視窗",
                ko: "새 창", cs: "Nové okno", es: "Nueva ventana", de: "Neues Fenster", fr: "Nouvelle fenêtre", tr: "Yeni pencere");
            let at_sign_in = t!("Запускать при входе", "Start at sign-in", ja: "サインイン時に起動", pt: "Iniciar ao entrar",
                zh: "登录时启动", tw: "登入時啟動", ko: "로그인 시 시작", cs: "Spustit po přihlášení", es: "Iniciar al iniciar sesión",
                de: "Bei Anmeldung starten", fr: "Lancer à la connexion", tr: "Oturum açınca başlat");
            let quit = t!("Закрыть veloce", "Quit veloce", ja: "veloce を終了", pt: "Sair do veloce",
                zh: "退出 veloce", tw: "結束 veloce", ko: "veloce 종료", cs: "Ukončit veloce", es: "Salir de veloce",
                de: "veloce beenden", fr: "Quitter veloce", tr: "veloce'dan çık");
            // SAFETY: a WinRust menu made, shown and destroyed here, owned by our first pill (its proc draws the rows).
            // The owner must be in front for the menu to close on a click elsewhere, and gets a WM_NULL afterwards
            // (both as Windows documents).
            let cmd = unsafe {
                use winrust_common::menu;
                let Ok(m) = CreatePopupMenu() else { return };
                let m = m.0;
                // A dock icon's windows by title, the one in front ticked: pick one without Windows' thumbnails.
                for (k, (w, title)) in dock.windows.iter().enumerate().take(MENU_WINDOWS) {
                    let title: String = if title.chars().count() > 60 { title.chars().take(59).chain(['…']).collect() } else { title.clone() };
                    menu::item(m, (MENU_FIRST_WINDOW + k as u32) as usize, "\u{E737}", &title, *w == dock.front);
                }
                if dock.new.is_some() {
                    menu::item(m, 11, "\u{E710}", new_window, false);
                }
                if !dock.windows.is_empty() || dock.new.is_some() {
                    menu::sep(m);
                }
                if let Some((_, pinned)) = &pin {
                    menu::item(m, 10, if *pinned { "\u{E77A}" } else { "\u{E718}" }, pin_label, false);
                    menu::sep(m);
                }
                menu::item(m, 1, "\u{E8A9}", "Veloce", !self.windows_mode);
                menu::item(m, 2, "\u{E7C4}", windows, self.windows_mode);
                menu::sep(m);
                menu::item(m, 4, "\u{E7E8}", at_sign_in, crate::runcopy::sys::autostart_on());
                menu::item(m, 3, "\u{E711}", quit, false);
                let _ = SetForegroundWindow(owner);
                let cmd = menu::track(owner.0, m);
                let _ = PostMessageW(Some(owner), WM_NULL, WPARAM(0), LPARAM(0));
                cmd as u32
            };
            match cmd {
                c if (MENU_FIRST_WINDOW..MENU_FIRST_WINDOW + MENU_WINDOWS as u32).contains(&c) => {
                    if let Some((w, _)) = dock.windows.get((c - MENU_FIRST_WINDOW) as usize) {
                        winrust_common::fg::force_restore(*w as *mut core::ffi::c_void);
                    }
                }
                11 => {
                    if let Some(row) = dock.new {
                        let _ = std::thread::Builder::new().name("launch".into()).spawn(move || crate::popup::launch_row(row));
                    }
                }
                1 | 2 => {
                    let windows = cmd == 2;
                    if windows != self.windows_mode {
                        self.windows_mode = windows;
                        trace!("switched to {}", if windows { "the Windows taskbar" } else { "veloce" });
                        self.place();
                    }
                }
                10 => {
                    if let Some((spec, pinned)) = pin {
                        self.set_pin(&spec, !pinned);
                    }
                }
                4 => {
                    let on = !crate::runcopy::sys::autostart_on();
                    let ok = crate::runcopy::sys::set_autostart(on);
                    trace!("start at sign-in: {} ({})", if on { "on" } else { "off" }, if ok { "saved" } else { "FAILED" });
                }
                3 => {
                    // SAFETY: posting to our own window; it closes once this handler has returned.
                    let _ = unsafe { PostMessageW(Some(self.hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) };
                }
                _ => {}
            }
        }

        /// Pins `spec` to the dock or unpins it: writes `[dock] pinned` in the settings file in use (or a new
        /// `.\veloce.toml`; the user's own copy when that one is read-only), keeping its comments; the file watcher then
        /// reloads the settings.
        pub(crate) fn set_pin(&mut self, spec: &str, pin: bool) {
            let candidates = files::candidates(Config::FILE);
            let Some(path) = candidates.iter().find(|p| p.is_file()).or(candidates.first()).cloned() else { return };
            let text = std::fs::read_to_string(&path).unwrap_or_default();
            let pins = crate::config::change_pins(&self.config.dock.pinned, spec, pin);
            let new = crate::config::write_pins(&text, &pins);
            // the installer's defaults are read-only for the user: the change goes to the user's own copy, which is
            // read before them from then on
            let written = std::fs::write(&path, &new).map(|_| path.clone()).or_else(|e| match files::user_file(Config::FILE) {
                Some(u) if u != path => {
                    u.parent().map_or(Ok(()), std::fs::create_dir_all).and_then(|_| std::fs::write(&u, &new)).map(|_| u)
                }
                _ => Err(e),
            });
            match written {
                Ok(p) => trace!("{} {spec} in {}", if pin { "pinned" } else { "unpinned" }, p.display()),
                Err(e) => eprintln!("veloce: could not write {}: {e}", path.display()),
            }
        }

        /// A fullscreen app (a game, a video) came up or went away on the bar's monitor: get out of its way.
        fn set_fullscreen(&mut self, fullscreen: bool) {
            self.fullscreen = fullscreen;
            if fullscreen {
                self.close_flyout(false);
            }
            for p in &self.pills {
                // SAFETY: our own windows.
                let _ = unsafe { ShowWindow(p.hwnd, if fullscreen { SW_HIDE } else { SW_SHOWNA }) };
            }
            if let Some(d) = &self.dock {
                d.show(!fullscreen);
            }
        }

        fn ensure_gpu(&mut self) -> bool {
            if self.gpu.is_none() {
                match Gpu::new(&self.palette.text.font_family) {
                    Ok(g) => {
                        trace!("GPU ready");
                        self.gpu = Some(g);
                    }
                    Err(e) => log("GPU", &e),
                }
                self.relayout();
            }
            self.gpu.is_some()
        }

        /// Drops every GPU object; the next paint builds them again.
        fn drop_gpu(&mut self) {
            self.template_widths.clear();
            for p in &mut self.pills {
                p.renderer = None;
            }
            if let Some(d) = self.dock.as_mut() {
                d.drop_renderer();
            }
            self.gpu = None;
        }

        /// Measures the pills, lays them out and limits the window's hit area to them.
        fn relayout(&mut self) {
            let Some(r) = &self.gpu else { return };
            let font = self.font_px();
            let measure = |t: &str, f: Font, px: f32| {
                if t.is_empty() {
                    return 0.0;
                }
                r.measure(t, f, px, Weight::Regular).unwrap_or_else(|e| {
                    log("measure", &e);
                    0.0
                })
            };
            let mut cache = std::mem::take(&mut self.template_widths);
            let mut template_width = |t: &str| {
                *cache.entry((t.to_string(), font.to_bits())).or_insert_with(|| {
                    bar::template_variants(t).iter().map(|v| measure(v, Font::Ui, font)).fold(0.0, f32::max)
                })
            };
            self.measured = self
                .items
                .iter()
                .map(|item| Measured {
                    icon: if !item.glyphs.is_empty() {
                        bar::glyphs_width(item.glyphs.len(), font, self.scale)
                    } else if item.images.is_empty() {
                        item.icon.map_or(0.0, |(g, _)| measure(&g.to_string(), Font::Icons, font * bar::ICON_SCALE))
                    } else {
                        bar::images_width(item.images.len(), self.scale)
                    },
                    text: measure(&item.text, Font::Ui, font).max(item.width_template.as_deref().map_or(0.0, &mut template_width)),
                })
                .collect();
            self.template_widths = cache;
            let widths: Vec<f32> =
                self.items.iter().zip(&self.measured).map(|(i, m)| bar::content_width(i, *m, self.scale)).collect();
            let [l, c, _] = self.group_sizes;
            let (left, rest) = widths.split_at(l.min(widths.len()));
            let (center, right) = rest.split_at(c.min(rest.len()));
            match layout::compute(&self.palette.layout, self.scale, self.width as f32, [left, center, right]) {
                Ok(l) => {
                    if l != self.layout {
                        trace!(
                            "layout: {}",
                            l.pills.iter().map(|p| format!("[{:.0},{:.0} {:.0}x{:.0}]", p.x, p.y, p.w, p.h)).collect::<Vec<_>>().join(" ")
                        );
                        self.layout = l;
                    }
                }
                Err(e) => eprintln!("veloce: layout: {e}"),
            }
            self.sync_windows();
        }

        /// One window per pill, each moved over its pill. A moved or resized window gets a new surface.
        fn sync_windows(&mut self) {
            let n = self.layout.pills.len();
            while self.pills.len() > n {
                if let Some(p) = self.pills.pop() {
                    drop(p.renderer);
                    // SAFETY: our own window; its handler finds no pill for it any more.
                    let _ = unsafe { DestroyWindow(p.hwnd) };
                }
            }
            while self.pills.len() < n {
                match create_layer_window(PILL_CLASS, w!("veloce"), 0, 0, 1, 1) {
                    Ok(hwnd) => self.pills.push(PillWindow { hwnd, rect: RECT::default(), renderer: None, tracking_leave: false }),
                    Err(e) => {
                        log("pill window", &e);
                        break;
                    }
                }
            }
            let (mx, my) = (self.monitor.x as i32, self.monitor.y as i32);
            for (p, b) in self.pills.iter_mut().zip(&self.layout.pills) {
                let rect = RECT {
                    left: mx + b.x.floor() as i32,
                    top: my + b.y.floor() as i32,
                    right: mx + b.right().ceil() as i32,
                    bottom: my + b.bottom().ceil() as i32,
                };
                if rect == p.rect {
                    continue;
                }
                p.rect = rect;
                p.renderer = None;
                // SAFETY: our own window; plain numbers.
                let moved = unsafe {
                    SetWindowPos(
                        p.hwnd,
                        Some(HWND_TOPMOST),
                        rect.left,
                        rect.top,
                        rect.right - rect.left,
                        rect.bottom - rect.top,
                        SWP_NOACTIVATE,
                    )
                };
                if let Err(e) = moved {
                    log("SetWindowPos", &e);
                }
            }
        }

        /// The shown pill whose window is `hwnd`.
        fn pill_of(&self, hwnd: HWND) -> Option<usize> {
            self.pills.iter().position(|p| p.hwnd == hwnd)
        }

        /// Draws every pill window's part of the bar; on a lost device builds the GPU objects again and tries once more.
        fn paint(&mut self) {
            for _ in 0..2 {
                if !self.ensure_gpu() {
                    return;
                }
                let style = BarStyle {
                    scale: self.scale,
                    font_px: self.font_px(),
                    border_px: (self.palette.layout.border_width * self.scale).max(0.0),
                };
                let hover: Vec<f32> = self.hover.iter().map(Fade::eased).collect();
                let scene = bar::bar_scene(&self.layout, &self.items, &self.measured, &hover, self.pressed, style);
                let Some(gpu) = self.gpu.clone() else { return };
                crate::traywin::ensure_images(&gpu);
                crate::traywin::set_slots(self.tray_rects());
                let (mx, my) = (self.monitor.x as i32, self.monitor.y as i32);
                let mut lost = false;
                let mut shown = 0;
                for p in &mut self.pills {
                    if p.renderer.is_none() {
                        let (w, h) = ((p.rect.right - p.rect.left) as u32, (p.rect.bottom - p.rect.top) as u32);
                        match Renderer::new(&gpu, p.hwnd, w, h) {
                            Ok(r) => p.renderer = Some(r),
                            Err(e) => log("pill renderer", &e),
                        }
                    }
                    let Some(r) = &p.renderer else { continue };
                    let offset = (-(p.rect.left - mx) as f32, -(p.rect.top - my) as f32);
                    match r.draw_at(&scene, &self.palette, 1.0, offset) {
                        Ok(Frame::Shown) => shown += 1,
                        Ok(Frame::DeviceLost) => {
                            lost = true;
                            break;
                        }
                        Err(e) => log("draw", &e),
                    }
                }
                if !lost {
                    if let Some(d) = self.dock.as_mut() {
                        lost = !d.paint(&gpu, &self.palette);
                    }
                }
                if !lost {
                    if !self.shown_once && shown > 0 {
                        self.shown_once = true;
                        trace!("first frame shown in {shown} pill windows");
                    }
                    return;
                }
                eprintln!("veloce: GPU device lost, recreating");
                self.drop_gpu();
            }
        }

        /// Rebuilds every pill's content and which modules have a pill. True if anything visible changed.
        fn refresh_items(&mut self) -> bool {
            let (mut items, mut visible, mut sizes) = (Vec::new(), Vec::new(), [0usize; 3]);
            for (i, &k) in self.modules.iter().enumerate() {
                if let Some(p) = self.sampler.pill(k, &self.config) {
                    items.push(p);
                    visible.push(i);
                    sizes[self.module_group[i]] += 1;
                }
            }
            if visible != self.visible {
                // Pills came or went (a battery appeared): indexes moved, so pointer state and flyout start over.
                self.close_flyout(false);
                self.hover = vec![Fade::default(); visible.len()];
                self.hovered = None;
                self.pressed = None;
            }
            let changed = items != self.items || visible != self.visible;
            self.items = items;
            self.visible = visible;
            self.group_sizes = sizes;
            changed
        }

        /// The module of shown pill `i`.
        fn module_of(&self, i: usize) -> Option<ModuleKind> {
            self.visible.get(i).and_then(|&m| self.modules.get(m)).copied()
        }

        /// After the volume changed by a click or the wheel: read it back and show it now, not at the next tick.
        pub(crate) fn status_changed(&mut self) {
            self.sampler.read_status(&self.modules);
            if self.refresh_items() {
                self.relayout();
                self.paint();
            }
        }

        /// The wheel over pill `i`: the volume pill changes the volume.
        fn wheel_pill(&mut self, i: usize, delta: i32) {
            if matches!(self.module_of(i), Some(ModuleKind::Volume | ModuleKind::Status)) {
                self.sampler.devices().wheel_volume(delta);
                self.status_changed();
            }
        }

        /// Next tick just after the next whole second, so the clock does not lag behind the system one.
        fn arm_clock(&self) {
            // SAFETY: plain value out; a timer on a live window of this thread.
            unsafe {
                let ms = 1000 - u32::from(local_time().wMilliseconds).min(999) + 15;
                SetTimer(Some(self.hwnd), CLOCK_TIMER, ms, None);
            }
        }

        fn clock_tick(&mut self) {
            if self.took_taskbar {
                shell::hide_taskbar_if_shown();
                if shell::keep_work_area() {
                    trace!("the work area was reset: the bar's and the dock's strips are reserved again");
                    self.clear_desktop_icons();
                }
                // Explorer may lay out its desktop after veloce started (signing in): look again at 3 s and 15 s.
                static TICKS: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);
                let t = TICKS.fetch_add(1, Ordering::Relaxed);
                if t == 3 || t == 15 {
                    self.clear_desktop_icons();
                }
            }
            // Windows does not report every fullscreen app (an app's own fullscreen mode, F11): looked at once a second.
            let full = fullscreen_in_front();
            if full != self.fullscreen {
                trace!("fullscreen in front: {full} ({})", front_class());
                self.set_fullscreen(full);
            }
            self.sampler.tick(&self.modules);
            if self.watch.poll() {
                self.reload();
                return;
            }
            // Events cover windows coming and going; this catches anything they missed.
            self.refresh_dock();
            if self.modules.contains(&ModuleKind::Notifications) {
                crate::notif::poll(now_ms());
            }
            // Nothing changed (clock without seconds, same loads): no frame, near-zero idle work.
            if self.refresh_items() {
                self.relayout();
                self.paint();
            }
            if let Some(mut f) = self.flyout.take() {
                f.refresh(self);
                self.flyout = Some(f);
            }
        }

        /// The pointer moved to `hovered` (None: off every pill).
        fn set_hovered(&mut self, hovered: Option<usize>) {
            if hovered == self.hovered {
                return;
            }
            self.hovered = hovered;
            for (i, f) in self.hover.iter_mut().enumerate() {
                f.to(if Some(i) == hovered { 1.0 } else { 0.0 });
            }
            if self.pressed.is_some() && self.pressed != hovered {
                self.pressed = None;
                self.paint();
            }
            self.start_anim();
        }

        /// Runs the 60 Hz animation timer until every fade has arrived.
        pub(crate) fn start_anim(&mut self) {
            if self.anim_running {
                return;
            }
            self.anim_running = true;
            self.anim_last = now_ms();
            // SAFETY: a timer on a live window of this thread.
            unsafe { SetTimer(Some(self.hwnd), ANIM_TIMER, anim::FRAME_MS, None) };
        }

        fn anim_tick(&mut self) {
            let now = now_ms();
            let dt = now.saturating_sub(self.anim_last) as f32;
            self.anim_last = now;
            let mut bar_moved = false;
            let mut moving = false;
            for f in &mut self.hover {
                if f.moving() {
                    bar_moved = true;
                    moving |= f.step(dt);
                }
            }
            if bar_moved {
                self.paint();
            }
            if self.dock.as_ref().is_some_and(Dock::fading) {
                if let Some(d) = self.dock.as_mut() {
                    moving |= d.anim_step(dt);
                }
                self.paint_dock();
            }
            if let Some(mut f) = self.flyout.take() {
                moving |= f.anim_step(dt, &self.palette);
                self.flyout = Some(f);
            }
            if !moving {
                self.anim_running = false;
                // SAFETY: our own timer.
                let _ = unsafe { KillTimer(Some(self.hwnd), ANIM_TIMER) };
            }
        }

        /// A click on pill `i`: opens its flyout, or closes it when it is open.
        fn click_pill(&mut self, i: usize) {
            self.no_tip();
            // The tray pill opens its overflow only when some icons do not fit.
            if self.module_of(i) == Some(ModuleKind::Tray) && crate::traywin::image_keys().len() <= self.tray_on_bar() {
                return;
            }
            let Some(kind) = self.module_of(i).and_then(flyout::for_module) else { return };
            if self.flyout.as_ref().is_some_and(|f| f.pill == i) {
                self.close_flyout(false);
                return;
            }
            // The press that activated the bar already closed this pill's flyout: that click was the toggle.
            if let Some((p, t)) = self.last_close.take() {
                if p == i && now_ms().saturating_sub(t) < REOPEN_GUARD_MS {
                    return;
                }
            }
            self.close_flyout(false);
            let Some(pill) = self.layout.pills.get(i) else { return };
            let anchor = Bounds { x: pill.x + self.monitor.x, y: pill.y + self.monitor.y, ..*pill };
            match Flyout::open(self, kind, i, anchor, self.monitor) {
                Ok(f) => {
                    self.flyout = Some(f);
                    self.start_anim();
                }
                Err(e) => log("flyout", &e),
            }
        }

        /// The hidden host window: timers and posted messages go here.
        pub(crate) fn host(&self) -> HWND {
            self.hwnd
        }

        /// The primary monitor, in screen pixels.
        pub(crate) fn monitor(&self) -> Bounds {
            self.monitor
        }

        /// How many shown tray icons sit on the bar; the rest are in the overflow flyout.
        pub(crate) fn tray_on_bar(&self) -> usize {
            crate::tray::split(crate::traywin::image_keys().len(), self.config.tray.max_icons).0
        }

        /// The pointer moved over pill `i`: a tray icon under it gets its tooltip after a short rest.
        fn tray_hover(&mut self, i: usize, lp: LPARAM) {
            let (x, _) = self.bar_point(i, lp);
            let icon = self.tray_icon_at(i, x);
            if icon == self.tip_icon {
                return;
            }
            self.tip_icon = icon;
            let tip = icon.and_then(|k| {
                crate::traywin::hover(k);
                let r = *self.tray_rects().get(k)?;
                let text = crate::traywin::tip(k);
                let anchor = Bounds { x: r.left as f32, y: r.top as f32, w: (r.right - r.left) as f32, h: (r.bottom - r.top) as f32 };
                (!text.trim().is_empty()).then_some((text, anchor))
            });
            crate::tip::schedule(self.hwnd, tip);
        }

        /// No tooltip now (the pointer left, a click).
        fn no_tip(&mut self) {
            self.tip_icon = None;
            crate::tip::schedule(self.hwnd, None);
        }

        /// The bar's GPU objects, shared with the flyouts (so their pictures stay cached between openings).
        pub(crate) fn gpu(&self) -> Option<Rc<Gpu>> {
            self.gpu.clone()
        }

        /// The shown pill of the tray, if any.
        fn tray_pill(&self) -> Option<usize> {
            (0..self.visible.len()).find(|&i| self.module_of(i) == Some(ModuleKind::Tray))
        }

        /// Where the tray pill draws each icon, in bar coordinates.
        fn tray_slots(&self) -> Vec<Bounds> {
            let Some(i) = self.tray_pill() else { return Vec::new() };
            match (self.layout.pills.get(i), self.items.get(i)) {
                (Some(&b), Some(item)) => {
                    bar::image_slots(b, item, self.measured.get(i).copied().unwrap_or_default(), self.layout.pad_x, self.scale)
                }
                _ => Vec::new(),
            }
        }

        /// The tray icons' rectangles on screen.
        fn tray_rects(&self) -> Vec<RECT> {
            let (mx, my) = (self.monitor.x, self.monitor.y);
            self.tray_slots()
                .iter()
                .map(|b| RECT {
                    left: (b.x + mx) as i32,
                    top: (b.y + my) as i32,
                    right: (b.right() + mx) as i32,
                    bottom: (b.bottom() + my) as i32,
                })
                .collect()
        }

        /// The tray icon at bar point `(x, y)`; a click between two icons belongs to the nearer one.
        fn tray_icon_at(&self, i: usize, x: f32) -> Option<usize> {
            if self.module_of(i) != Some(ModuleKind::Tray) {
                return None;
            }
            let slots = self.tray_slots();
            let gap = bar::image_size(self.scale).1 / 2.0;
            slots.iter().position(|b| x >= b.x - gap && x < b.right() + gap)
        }

        /// The bar point of a pill window's client point.
        fn bar_point(&self, i: usize, lp: LPARAM) -> (f32, f32) {
            let (cx, cy) = client_point(lp);
            let r = self.pills.get(i).map_or(RECT::default(), |p| p.rect);
            (r.left as f32 - self.monitor.x + cx, r.top as f32 - self.monitor.y + cy)
        }

        /// The bar's rectangle on screen.
        fn bar_rect(&self) -> RECT {
            let (x, y) = (self.monitor.x as i32, self.monitor.y as i32);
            RECT { left: x, top: y, right: x + self.width, bottom: y + self.height }
        }

        /// The Win key on its own: opens the launcher, or closes it when it is open.
        fn start_key(&mut self) {
            if self.windows_mode {
                return;
            }
            match (0..self.visible.len()).find(|&i| self.module_of(i) == Some(ModuleKind::Launcher)) {
                Some(i) => {
                    // The flyout loses focus to nobody here, so no click guard applies: forget an earlier close.
                    self.last_close = None;
                    self.click_pill(i);
                }
                None => trace!("Win key: no launcher pill in veloce.toml"),
            }
        }

        /// Reserves the bar's and the dock's strips again if Explorer reset them, and hides its taskbar again.
        fn keep_strips(&mut self) {
            if self.took_taskbar {
                shell::hide_taskbar_if_shown();
                if shell::keep_work_area() {
                    trace!("the work area was reset (Win key): the strips are reserved again");
                }
            }
        }

        /// A Win key shortcut: keeps the strips now and for the next second or so (see `WORKAREA_TIMER`).
        fn watch_strips(&mut self) {
            self.keep_strips();
            self.workarea_ticks = WORKAREA_TICKS;
            // SAFETY: our own timer.
            let _ = unsafe { SetTimer(Some(self.hwnd), WORKAREA_TIMER, WORKAREA_MS, None) };
        }

        /// Win+1…9: the dock's app at that place, as a click on it would (start, bring forward, next window, minimize).
        /// Win+A: quick settings, from the status pill (or the network, volume or battery pill). Win+N: notifications.
        fn combo(&mut self, c: crate::keys::Combo) {
            trace!("Win shortcut {c:?}");
            if self.windows_mode {
                return;
            }
            match c {
                crate::keys::Combo::Dock(i) => {
                    if let Some(d) = self.dock.as_mut() {
                        d.click(i);
                    }
                    self.paint_dock();
                }
                crate::keys::Combo::Quick => {
                    self.key_pill(&[ModuleKind::Status, ModuleKind::Network, ModuleKind::Volume, ModuleKind::Battery]);
                }
                crate::keys::Combo::Clips => self.open_clips(),
                crate::keys::Combo::Notes => self.key_pill(&[ModuleKind::Notifications]),
            }
        }

        /// Opens (or closes) the flyout of the first shown pill of these kinds, for a shortcut.
        fn key_pill(&mut self, kinds: &[ModuleKind]) {
            match (0..self.visible.len()).find(|&i| self.module_of(i).is_some_and(|k| kinds.contains(&k))) {
                Some(i) => {
                    // As in `start_key`: no click guard applies to a key.
                    self.last_close = None;
                    self.click_pill(i);
                }
                None => trace!("Win shortcut: none of {kinds:?} is on the bar"),
            }
        }

        /// Win+V: clipboard history, under the middle of the bar. A pick is pasted into the window in front now.
        pub(crate) fn open_clips(&mut self) {
            if self.flyout.as_ref().is_some_and(|f| f.kind == flyout::FlyoutKind::Clips) {
                self.close_flyout(false);
                return;
            }
            self.close_flyout(false);
            crate::clips::sys::remember_target();
            let (y, h) = self.layout.pills.first().map_or((0.0, 1.0), |p| (p.y, p.h));
            let anchor = Bounds { x: self.monitor.x + (self.monitor.w / 2.0).round() - 1.0, y: self.monitor.y + y, w: 2.0, h };
            match Flyout::open(self, flyout::FlyoutKind::Clips, usize::MAX, anchor, self.monitor) {
                Ok(f) => {
                    self.flyout = Some(f);
                    self.start_anim();
                }
                Err(e) => log("flyout", &e),
            }
        }

        /// Closes the open flyout. `lost_focus`: it closed because the user clicked elsewhere.
        pub(crate) fn close_flyout(&mut self, lost_focus: bool) {
            if let Some(f) = self.flyout.take() {
                if lost_focus {
                    self.last_close = Some((f.pill, now_ms()));
                }
                f.close();
            }
        }
    }

    /// "Pin to dock", or "Unpin from dock" for an app that is pinned.
    pub(crate) fn pin_label(pinned: bool) -> &'static str {
        if pinned {
            t!("Открепить от дока", "Unpin from dock", ja: "ドックからピン留めを外す", pt: "Desafixar do dock", zh: "从程序坞取消固定",
                tw: "從 Dock 取消釘選", ko: "독에서 고정 해제", cs: "Odepnout z doku", es: "Desanclar del dock", de: "Vom Dock lösen",
                fr: "Détacher du dock", tr: "Dock'tan ayır")
        } else {
            t!("Закрепить в доке", "Pin to dock", ja: "ドックにピン留め", pt: "Fixar no dock", zh: "固定到程序坞", tw: "釘選到 Dock",
                ko: "독에 고정", cs: "Připnout do doku", es: "Anclar al dock", de: "An Dock anheften", fr: "Épingler au dock",
                tr: "Dock'a sabitle")
        }
    }

    /// Where a settings file came from, for the debug trace.
    fn source<T>(f: files::Found<T>) -> String {
        match f {
            files::Found::Parsed { path, .. } => path.display().to_string(),
            files::Found::Invalid { path, .. } => format!("{} (invalid)", path.display()),
            files::Found::Missing => "defaults".into(),
        }
    }

    fn primary_hmonitor() -> HMONITOR {
        // SAFETY: plain value out.
        unsafe { MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY) }
    }

    fn primary_monitor() -> Option<RECT> {
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        // SAFETY: `info` outlives the call and carries its size.
        unsafe { GetMonitorInfoW(primary_hmonitor(), &mut info).as_bool().then_some(info.rcMonitor) }
    }

    /// `veloce --restore`.
    pub fn restore_after_crash() {
        if let Some(m) = primary_monitor() {
            shell::restore_after_crash((m.left, m.top, m.right, m.bottom));
        }
    }

    /// The monitor's effective DPI (its scale setting); 0 if unknown.
    fn monitor_dpi(mon: HMONITOR) -> u32 {
        let (mut x, mut y) = (0u32, 0u32);
        // SAFETY: out values outlive the call.
        match unsafe { GetDpiForMonitor(mon, MDT_EFFECTIVE_DPI, &mut x, &mut y) } {
            Ok(()) => x,
            Err(_) => 0,
        }
    }

    /// The (signed) coordinates packed in a mouse message's LPARAM.
    pub(crate) fn client_point(lp: LPARAM) -> (f32, f32) {
        let x = (lp.0 & 0xFFFF) as u16 as i16 as f32;
        let y = ((lp.0 >> 16) & 0xFFFF) as u16 as i16 as f32;
        (x, y)
    }

    /// Asks for one WM_MOUSELEAVE when the pointer leaves `hwnd`.
    pub(crate) fn track_leave(hwnd: HWND) {
        let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
        // SAFETY: `t` outlives the call.
        let _ = unsafe { TrackMouseEvent(&mut t) };
    }

    /// The host window: timers and display changes.
    extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        // A newer veloce takes over: end as on "Quit veloce".
        if msg == crate::runcopy::sys::quit_message() {
            trace!("another veloce takes over: ending");
            // SAFETY: posting to our own window.
            let _ = unsafe { PostMessageW(Some(hwnd), WM_CLOSE, WPARAM(0), LPARAM(0)) };
            return LRESULT(0);
        }
        match msg {
            WM_TIMER if wp.0 == CLOCK_TIMER => {
                with_app(|a| {
                    a.clock_tick();
                    a.arm_clock();
                    crate::traywin::keep_in_front(Some(a.bar_rect()));
                });
                return LRESULT(0);
            }
            WM_TIMER if wp.0 == WORKAREA_TIMER => {
                with_app(|a| {
                    a.keep_strips();
                    a.workarea_ticks = a.workarea_ticks.saturating_sub(1);
                    if a.workarea_ticks == 0 {
                        // SAFETY: our own timer.
                        let _ = unsafe { KillTimer(Some(hwnd), WORKAREA_TIMER) };
                    }
                });
                return LRESULT(0);
            }
            WM_TIMER if wp.0 == FULLSCREEN_TIMER => {
                // SAFETY: our own timer.
                let _ = unsafe { KillTimer(Some(hwnd), FULLSCREEN_TIMER) };
                let full = fullscreen_in_front();
                trace!("in front: {}, fullscreen: {full}", front_class());
                with_app(|a| a.set_fullscreen(full));
                return LRESULT(0);
            }
            WM_TIMER if wp.0 == DOCK_TIMER => {
                // SAFETY: our own timer.
                let _ = unsafe { KillTimer(Some(hwnd), DOCK_TIMER) };
                with_app(App::refresh_dock);
                return LRESULT(0);
            }
            WM_TIMER if wp.0 == crate::tip::TIP_TIMER => {
                with_app(|a| crate::tip::fire(a));
                return LRESULT(0);
            }
            WM_TIMER if wp.0 == ANIM_TIMER => {
                with_app(App::anim_tick);
                return LRESULT(0);
            }
            crate::traywin::WM_APP_TRAY => {
                with_app(|a| {
                    if a.refresh_items() {
                        a.relayout();
                    }
                    a.paint();
                });
                return LRESULT(0);
            }
            crate::keys::sys::WM_APP_START => {
                with_app(|a| {
                    a.watch_strips();
                    a.start_key();
                });
                return LRESULT(0);
            }
            WM_CLIPBOARDUPDATE => {
                crate::clips::sys::on_update(hwnd);
                return LRESULT(0);
            }
            crate::clips::sys::WM_APP_OPEN => {
                with_app(|a| a.open_clips());
                return LRESULT(0);
            }
            crate::clips::sys::WM_APP_PASTE => {
                crate::clips::sys::paste_pending(hwnd);
                return LRESULT(0);
            }
            crate::keys::sys::WM_APP_COMBO => {
                if let Some(c) = crate::keys::Combo::from_code(wp.0) {
                    with_app(|a| {
                        a.watch_strips();
                        a.combo(c);
                    });
                }
                return LRESULT(0);
            }
            WM_DISPLAYCHANGE | WM_APP_PLACE => {
                with_app(|a| a.place());
                return LRESULT(0);
            }
            shell::CALLBACK => {
                if wp.0 == ABN_FULLSCREENAPP as usize {
                    trace!("Windows reports a fullscreen app: {} (in front: {})", lp.0 != 0, front_class());
                    if lp.0 != 0 {
                        // WinRust's desktop covers the whole screen, so Windows reports it as a fullscreen app when
                        // it comes to the front (the last window minimized). Checked again in a moment, by what is
                        // really in front.
                        // SAFETY: our own timer.
                        let _ = unsafe { SetTimer(Some(hwnd), FULLSCREEN_TIMER, FULLSCREEN_SETTLE_MS, None) };
                    } else {
                        // SAFETY: our own timer.
                        let _ = unsafe { KillTimer(Some(hwnd), FULLSCREEN_TIMER) };
                        with_app(|a| a.set_fullscreen(false));
                    }
                }
                return LRESULT(0);
            }
            m if m != 0 && m == TASKBAR_CREATED.load(Ordering::SeqCst) => {
                // Our own call for tray icons comes back here too: nothing restarted.
                if crate::traywin::announced_lately() {
                    return LRESULT(0);
                }
                // Explorer restarted: register again, reserve the strip again, hide its new taskbar. Its new tray window
                // may now be found first: put ours back in front and ask the apps for their icons again.
                with_app(|a| {
                    a.took_taskbar = false;
                    a.place();
                });
                crate::traywin::keep_in_front(None);
                crate::traywin::announce();
                return LRESULT(0);
            }
            WM_QUERYENDSESSION => {
                // Restart, shut down or sign out: give the taskbar back now, before Explorer saves its settings on
                // the way out (restored later, Explorer had already written down our auto-hide, and the next sign-in
                // had no taskbar).
                with_app(|a| {
                    crate::desk::stop();
                    shell::restore();
                    a.took_taskbar = false;
                });
                return LRESULT(1);
            }
            WM_ENDSESSION => {
                if wp.0 == 0 {
                    // The end was called off: take the taskbar's place again.
                    with_app(|a| a.place());
                } else {
                    shell::restore();
                }
                return LRESULT(0);
            }
            WM_DESTROY => {
                trace!("bar window destroyed");
                // SAFETY: ends this thread's message loop.
                unsafe { PostQuitMessage(0) };
                return LRESULT(0);
            }
            _ => {}
        }
        // SAFETY: default handling of a message for our own window.
        unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
    }

    /// A pill's window: pointer, clicks, wheel and Esc.
    extern "system" fn pill_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        // The right-click menu's rows (WinRust's menu, drawn by its owner): before anything borrows the app state,
        // which is busy while the menu is open.
        // SAFETY: the system's own WM_MEASUREITEM / WM_DRAWITEM to our window.
        if unsafe { winrust_common::menu::message(hwnd.0, msg, lp.0) } {
            return LRESULT(1);
        }
        match msg {
            WM_MOUSEMOVE => {
                let start = with_app(|a| {
                    let i = a.pill_of(hwnd)?;
                    a.set_hovered(Some(i));
                    a.tray_hover(i, lp);
                    let p = a.pills.get_mut(i)?;
                    Some(!std::mem::replace(&mut p.tracking_leave, true))
                });
                if start == Some(Some(true)) {
                    track_leave(hwnd);
                }
                return LRESULT(0);
            }
            WM_MOUSELEAVE => {
                with_app(|a| {
                    let Some(i) = a.pill_of(hwnd) else { return };
                    a.pills[i].tracking_leave = false;
                    a.no_tip();
                    if a.hovered == Some(i) {
                        a.set_hovered(None);
                    }
                });
                return LRESULT(0);
            }
            WM_LBUTTONDOWN => {
                with_app(|a| {
                    a.no_tip();
                    a.pressed = a.pill_of(hwnd);
                    a.paint();
                });
                return LRESULT(0);
            }
            WM_LBUTTONUP => {
                with_app(|a| {
                    let here = a.pill_of(hwnd);
                    let clicked = a.pressed.take().filter(|p| Some(*p) == here && a.hovered == here);
                    a.paint();
                    if let Some(i) = clicked {
                        let (x, _) = a.bar_point(i, lp);
                        match a.tray_icon_at(i, x) {
                            Some(icon) => crate::traywin::click(icon, true),
                            None => a.click_pill(i),
                        }
                    }
                });
                return LRESULT(0);
            }
            // Escape hatch: Esc closes the bar while a pill has focus (click one first). Kept in release builds too:
            // the bar has no taskbar button and no close control.
            WM_KEYDOWN if wp.0 == usize::from(VK_ESCAPE.0) => {
                let host = with_app(|a| {
                    a.close_flyout(false);
                    a.hwnd
                });
                if let Some(host) = host {
                    // SAFETY: our own window, outside any borrow of the app state.
                    let _ = unsafe { DestroyWindow(host) };
                }
                return LRESULT(0);
            }
            WM_MOUSEWHEEL => {
                let delta = ((wp.0 >> 16) & 0xFFFF) as u16 as i16 as i32;
                // The wheel message carries screen coordinates; the pill under them, whichever window got it.
                let (sx, sy) = client_point(lp);
                with_app(|a| {
                    if let Some(i) = a.layout.pill_at(sx - a.monitor.x + 0.5, sy - a.monitor.y + 0.5) {
                        a.wheel_pill(i, delta);
                    }
                });
                return LRESULT(0);
            }
            WM_RBUTTONUP => {
                with_app(|a| {
                    a.no_tip();
                    let icon = a.pill_of(hwnd).and_then(|i| a.tray_icon_at(i, a.bar_point(i, lp).0));
                    match icon {
                        Some(icon) => crate::traywin::click(icon, false),
                        None => a.show_menu(None, DockMenu::default()),
                    }
                });
                return LRESULT(0);
            }
            WM_DPICHANGED => {
                with_app(|a| {
                    // SAFETY: posting to our own window.
                    let _ = unsafe { PostMessageW(Some(a.hwnd), WM_APP_PLACE, WPARAM(0), LPARAM(0)) };
                });
                return LRESULT(0);
            }
            WM_PAINT => {
                // Nothing to draw through GDI: DirectComposition shows the last frame. Just validate.
                // SAFETY: our own window.
                let _ = unsafe { ValidateRect(Some(hwnd), None) };
                return LRESULT(0);
            }
            _ => {}
        }
        // SAFETY: default handling of a message for our own window.
        unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
    }
}
