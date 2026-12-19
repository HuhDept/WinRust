//! veloce: a floating bar of pills (launcher, clock, date, cpu, memory) at the top of the primary monitor, drawn with
//! Direct3D 11 / Direct2D / DirectWrite through DirectComposition. It runs in overlay mode on top of a running
//! explorer.exe and changes nothing in the system: close it and everything is as before.
//!
//! main.rs is the window: DPI awareness, the bar `HWND`, its message procedure and the state it keeps.
//! The pure parts are `palette` (tokens), `config` (which modules go where), `files` (finding and watching both
//! files), `layout` (taffy Flexbox, hit tests) and the arithmetic of `modules`; the GPU part is `renderer`.
//! Saving `palette.toml` or `veloce.toml` applies within about two seconds, no restart needed.

#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
#![cfg_attr(not(windows), allow(dead_code))]

#[cfg(windows)]
#[macro_use]
extern crate winrust_common;

mod config;
mod files;
mod layout;
mod modules;
mod palette;
#[cfg(windows)]
mod renderer;

#[cfg(not(windows))]
fn main() {
    eprintln!("veloce runs only on Windows");
}

#[cfg(windows)]
fn main() {
    if let Err(e) = win::run() {
        eprintln!("veloce: {e}");
        std::process::exit(1);
    }
}

#[cfg(windows)]
mod win {
    use super::*;
    use crate::config::{Config, ModuleKind};
    use crate::files::{self, Watch};
    use crate::layout::BarLayout;
    use crate::modules::sys::{Sampler, local_time};
    use crate::palette::Palette;
    use crate::renderer::{Frame, PillContent, Pointer, Renderer};
    use std::cell::RefCell;
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, POINT, RECT, WPARAM};
    use windows::Win32::Graphics::Gdi::{
        CombineRgn, CreateRectRgn, DeleteObject, GetMonitorInfoW, MONITOR_DEFAULTTOPRIMARY, MONITORINFO,
        MonitorFromPoint, RGN_OR, ScreenToClient, SetWindowRgn, ValidateRect,
    };
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, GetDpiForWindow, SetProcessDpiAwarenessContext};
    use windows::Win32::UI::Input::KeyboardAndMouse::{TME_LEAVE, TRACKMOUSEEVENT, TrackMouseEvent, VK_ESCAPE};
    use windows::Win32::UI::WindowsAndMessaging::*;
    use windows::core::{Result, w};

    const CLASS: windows::core::PCWSTR = w!("WinRustVeloce");
    const CLOCK_TIMER: usize = 1;
    /// From `Win32_UI_Controls`, which this program needs for nothing else.
    const WM_MOUSELEAVE: u32 = 0x02A3;

    struct App {
        hwnd: HWND,
        palette: Palette,
        config: Config,
        sampler: Sampler,
        /// Both settings files, polled on every clock tick.
        watch: Watch,
        /// The left, center and right modules, flattened in the order of `layout.pills`.
        modules: Vec<ModuleKind>,
        /// How many of `modules` are in the left, center and right group.
        group_sizes: [usize; 3],
        scale: f32,
        width: i32,
        height: i32,
        layout: BarLayout,
        renderer: Option<Renderer>,
        items: Vec<PillContent>,
        ptr: Pointer,
        tracking_leave: bool,
    }

    thread_local! {
        static APP: RefCell<Option<App>> = const { RefCell::new(None) };
    }

    /// Runs `f` on the app state. None while the state is missing or already borrowed: a message sent to the window
    /// from inside another handler (SetWindowPos, SetWindowRgn) then gets the default handling instead of a panic.
    fn with_app<R>(f: impl FnOnce(&mut App) -> R) -> Option<R> {
        APP.with(|cell| {
            let mut guard = cell.try_borrow_mut().ok()?;
            guard.as_mut().map(f)
        })
    }

    fn log(what: &str, e: &windows::core::Error) {
        eprintln!("veloce: {what}: {e}");
    }

    pub fn run() -> Result<()> {
        // Before any window exists, so every coordinate the bar gets is in physical pixels of its monitor.
        // SAFETY: process-wide setting without pointers. It fails only if a manifest set it already.
        if let Err(e) = unsafe { SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2) } {
            log("SetProcessDpiAwarenessContext", &e);
        }
        let hwnd = create_window()?;
        let mut watched = files::candidates(Palette::FILE);
        watched.extend(files::candidates(Config::FILE));
        let mut app = App {
            hwnd,
            palette: files::settle(Palette::find(), None),
            config: files::settle(Config::find(), None),
            modules: Vec::new(),
            group_sizes: [0; 3],
            sampler: Sampler::default(),
            watch: Watch::new(watched),
            scale: 1.0,
            width: 0,
            height: 0,
            layout: BarLayout::default(),
            renderer: None,
            items: Default::default(),
            ptr: Pointer::default(),
            tracking_leave: false,
        };
        app.set_modules();
        APP.with(|cell| *cell.borrow_mut() = Some(app));
        with_app(|a| {
            a.sampler.tick();
            a.refresh_items();
            a.place();
            a.arm_clock();
        });
        message_loop();
        // Release the GPU and composition objects while the thread that made them still runs.
        APP.with(|cell| cell.borrow_mut().take());
        Ok(())
    }

    fn create_window() -> Result<HWND> {
        // SAFETY: registering a class whose strings are static, then a popup window of it.
        unsafe {
            let instance = GetModuleHandleW(None)?;
            let class = WNDCLASSEXW {
                cbSize: size_of::<WNDCLASSEXW>() as u32,
                lpfnWndProc: Some(wnd_proc),
                hInstance: instance.into(),
                hCursor: LoadCursorW(None, IDC_ARROW)?,
                lpszClassName: CLASS,
                ..Default::default()
            };
            if RegisterClassExW(&class) == 0 {
                return Err(windows::core::Error::from_thread());
            }
            // No redirection bitmap: DirectComposition supplies all content, so the gaps stay truly transparent.
            CreateWindowExW(
                WS_EX_NOREDIRECTIONBITMAP | WS_EX_TOPMOST | WS_EX_TOOLWINDOW,
                CLASS,
                w!("veloce"),
                WS_POPUP | WS_VISIBLE,
                0,
                0,
                1,
                1,
                None,
                None,
                Some(instance.into()),
                None,
            )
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
            self.group_sizes = groups.map(|g| g.len());
        }

        /// Reads both settings files again and rebuilds what depends on them. A file that does not parse keeps the
        /// settings in use, so a typo while editing does not throw the bar back to its defaults.
        fn reload(&mut self) {
            self.palette = files::settle(Palette::find(), Some(std::mem::take(&mut self.palette)));
            self.config = files::settle(Config::find(), Some(std::mem::take(&mut self.config)));
            self.set_modules();
            self.ptr = Pointer::default();
            self.refresh_items();
            // Font and sizes may have changed: new window height, new text format, new layout.
            self.place();
        }

        /// Moves the window over the top of the primary monitor for the current DPI and rebuilds the GPU resources.
        fn place(&mut self) {
            let Some(mon) = primary_monitor() else { return };
            // SAFETY: a live window of this thread.
            let dpi = unsafe { GetDpiForWindow(self.hwnd) };
            self.scale = if dpi == 0 { 1.0 } else { dpi as f32 / 96.0 };
            let l = &self.palette.layout;
            self.width = mon.right - mon.left;
            self.height = ((l.top_margin + l.bar_height) * self.scale).ceil() as i32;
            // SAFETY: a live window of this thread; plain numbers.
            let moved = unsafe {
                SetWindowPos(self.hwnd, Some(HWND_TOPMOST), mon.left, mon.top, self.width, self.height, SWP_NOACTIVATE)
            };
            if let Err(e) = moved {
                log("SetWindowPos", &e);
            }
            // Size or DPI changed: one DirectComposition target per window, so the old renderer goes first.
            self.renderer = None;
            self.paint();
        }

        fn ensure_renderer(&mut self) -> bool {
            if self.renderer.is_none() {
                match Renderer::new(self.hwnd, self.width as u32, self.height as u32, &self.palette, self.scale) {
                    Ok(r) => self.renderer = Some(r),
                    Err(e) => log("renderer", &e),
                }
                self.relayout();
            }
            self.renderer.is_some()
        }

        /// Measures the pills, lays them out and limits the window's hit area to them.
        fn relayout(&mut self) {
            let Some(r) = &self.renderer else { return };
            let widths: Vec<f32> = self
                .items
                .iter()
                .map(|item| r.content_width(item).unwrap_or_else(|e| {
                    log("measure", &e);
                    0.0
                }))
                .collect();
            let [l, c, _] = self.group_sizes;
            let (left, rest) = widths.split_at(l.min(widths.len()));
            let (center, right) = rest.split_at(c.min(rest.len()));
            match layout::compute(&self.palette.layout, self.scale, self.width as f32, [left, center, right]) {
                Ok(l) => {
                    if l != self.layout {
                        self.layout = l;
                        set_hit_region(self.hwnd, &self.layout);
                    }
                }
                Err(e) => eprintln!("veloce: layout: {e}"),
            }
        }

        /// Draws a frame; on a lost device builds a new renderer and tries once more.
        fn paint(&mut self) {
            for _ in 0..2 {
                if !self.ensure_renderer() {
                    return;
                }
                let Some(r) = &self.renderer else { return };
                match r.draw(&self.layout, &self.palette, &self.items, self.ptr) {
                    Ok(Frame::Shown) => return,
                    Ok(Frame::DeviceLost) => {
                        eprintln!("veloce: GPU device lost, recreating");
                        self.renderer = None;
                    }
                    Err(e) => {
                        log("draw", &e);
                        return;
                    }
                }
            }
        }

        /// Rebuilds every pill's content. True if anything visible changed.
        fn refresh_items(&mut self) -> bool {
            let items: Vec<PillContent> =
                self.modules.iter().map(|&k| self.sampler.pill(k, &self.config, &self.palette)).collect();
            let changed = items != self.items;
            self.items = items;
            changed
        }

        /// Next tick just after the next whole second, so the clock does not lag behind the system one.
        fn arm_clock(&self) {
            // SAFETY: plain value out; a timer on a live window of this thread.
            unsafe {
                let ms = 1000 - u32::from(local_time().wMilliseconds).min(999) + 15;
                SetTimer(Some(self.hwnd), CLOCK_TIMER, ms, None);
            }
        }

        fn set_pointer(&mut self, ptr: Pointer) {
            if ptr != self.ptr {
                self.ptr = ptr;
                self.paint();
            }
        }
    }

    fn primary_monitor() -> Option<RECT> {
        let mut info = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
        // SAFETY: `info` outlives the call and carries its size.
        unsafe {
            let mon = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
            GetMonitorInfoW(mon, &mut info).as_bool().then_some(info.rcMonitor)
        }
    }

    /// The window region is the union of the pill rectangles: outside it clicks go to the windows below, in any
    /// process. (`HTTRANSPARENT` alone passes them only to windows of this thread.)
    fn set_hit_region(hwnd: HWND, l: &BarLayout) {
        // SAFETY: regions are created, combined and deleted here; SetWindowRgn takes ownership of the result.
        unsafe {
            let all = CreateRectRgn(0, 0, 0, 0);
            if all.is_invalid() {
                return;
            }
            for p in &l.pills {
                let r = CreateRectRgn(p.x.floor() as i32, p.y.floor() as i32, p.right().ceil() as i32, p.bottom().ceil() as i32);
                if !r.is_invalid() {
                    CombineRgn(Some(all), Some(all), Some(r), RGN_OR);
                    let _ = DeleteObject(r.into());
                }
            }
            if SetWindowRgn(hwnd, Some(all), true) == 0 {
                let _ = DeleteObject(all.into());
            }
        }
    }

    fn client_point(lp: LPARAM) -> (f32, f32) {
        let x = (lp.0 & 0xFFFF) as u16 as i16 as f32;
        let y = ((lp.0 >> 16) & 0xFFFF) as u16 as i16 as f32;
        (x, y)
    }

    fn hit_test(hwnd: HWND, lp: LPARAM) -> LRESULT {
        let (sx, sy) = client_point(lp);
        let mut pt = POINT { x: sx as i32, y: sy as i32 };
        // SAFETY: a live window; `pt` outlives the call.
        let _ = unsafe { ScreenToClient(hwnd, &mut pt) };
        let inside = with_app(|a| a.layout.is_inside_any_pill(pt.x as f32 + 0.5, pt.y as f32 + 0.5)).unwrap_or(false);
        LRESULT(if inside { HTCLIENT as isize } else { HTTRANSPARENT as isize })
    }

    fn track_leave(hwnd: HWND) {
        let mut t = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
        // SAFETY: `t` outlives the call.
        let _ = unsafe { TrackMouseEvent(&mut t) };
    }

    extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        match msg {
            WM_NCHITTEST => return hit_test(hwnd, lp),
            WM_TIMER if wp.0 == CLOCK_TIMER => {
                with_app(|a| {
                    a.sampler.tick();
                    if a.watch.poll() {
                        a.reload();
                        a.arm_clock();
                        return;
                    }
                    // Nothing changed (clock without seconds, same loads): no frame, near-zero idle work.
                    if a.refresh_items() {
                        a.relayout();
                        a.paint();
                    }
                    a.arm_clock();
                });
                return LRESULT(0);
            }
            WM_MOUSEMOVE => {
                let (x, y) = client_point(lp);
                let start = with_app(|a| {
                    let hover = a.layout.pill_at(x + 0.5, y + 0.5);
                    let pressed = a.ptr.pressed.filter(|p| Some(*p) == hover);
                    a.set_pointer(Pointer { hover, pressed });
                    !std::mem::replace(&mut a.tracking_leave, true)
                });
                if start == Some(true) {
                    track_leave(hwnd);
                }
                return LRESULT(0);
            }
            WM_MOUSELEAVE => {
                with_app(|a| {
                    a.tracking_leave = false;
                    a.set_pointer(Pointer::default());
                });
                return LRESULT(0);
            }
            WM_LBUTTONDOWN => {
                with_app(|a| a.set_pointer(Pointer { pressed: a.ptr.hover, ..a.ptr }));
                return LRESULT(0);
            }
            WM_LBUTTONUP => {
                with_app(|a| a.set_pointer(Pointer { pressed: None, ..a.ptr }));
                return LRESULT(0);
            }
            // Escape hatch: Esc closes the bar while it has focus (click a pill first). Kept in release builds too:
            // the bar has no taskbar button and no close control.
            WM_KEYDOWN if wp.0 == usize::from(VK_ESCAPE.0) => {
                // SAFETY: our own window, outside any borrow of the app state.
                let _ = unsafe { DestroyWindow(hwnd) };
                return LRESULT(0);
            }
            WM_DPICHANGED | WM_DISPLAYCHANGE => {
                with_app(|a| a.place());
                return LRESULT(0);
            }
            WM_PAINT => {
                // Nothing to draw through GDI: DirectComposition shows the last frame. Just validate.
                // SAFETY: our own window.
                let _ = unsafe { ValidateRect(Some(hwnd), None) };
                with_app(|a| a.paint());
                return LRESULT(0);
            }
            WM_DESTROY => {
                // SAFETY: ends this thread's message loop.
                unsafe { PostQuitMessage(0) };
                return LRESULT(0);
            }
            _ => {}
        }
        // SAFETY: default handling of a message for our own window.
        unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
    }
}
