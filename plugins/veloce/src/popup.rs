//! The flyout window: one at a time, opened by a click on a pill, placed under it, faded in. It closes when it
//! loses focus (a click anywhere else), on Esc, or on a second click on its pill. What it shows is built by
//! `flyout.rs`; this file is the window and its messages.

use crate::anim::Fade;
use crate::calendar;
use crate::flyout::{self, FlyoutKind, Metrics};
use crate::layout::Bounds;
use crate::modules::sys::{calendar_view, local_time, system_rows};
use crate::palette::Palette;
use crate::renderer::{Frame, Renderer};
use crate::scene::{Action, Scene};
use crate::win::{App, WM_MOUSELEAVE, client_point, create_layer_window, log, register_class, track_leave, with_app};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::ValidateRect;
use windows::Win32::UI::Input::KeyboardAndMouse::{VK_ESCAPE, VK_LEFT, VK_RIGHT};
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, Result, w};

const CLASS: PCWSTR = w!("WinRustVeloceFlyout");
/// Gap between the bar's pill and the flyout, and between the flyout and the screen edge, in DIPs.
const GAP_DIP: f32 = 8.0;

pub fn register() -> Result<()> {
    register_class(CLASS, Some(wnd_proc))
}

pub struct Flyout {
    hwnd: HWND,
    kind: FlyoutKind,
    /// The pill that opened it.
    pub pill: usize,
    anchor: Bounds,
    monitor: Bounds,
    renderer: Option<Renderer>,
    scene: Scene,
    /// The calendar's month.
    month: (i32, u32),
    hover: Option<Action>,
    tracking_leave: bool,
    opacity: Fade,
}

impl Flyout {
    /// Builds the content, creates the window under `anchor` (screen pixels) and gives it focus, so a click elsewhere
    /// closes it.
    pub fn open(app: &App, kind: FlyoutKind, pill: usize, anchor: Bounds, monitor: Bounds) -> Result<Flyout> {
        let now = local_time();
        let mut f = Flyout {
            hwnd: HWND::default(),
            kind,
            pill,
            anchor,
            monitor,
            renderer: None,
            scene: Scene::default(),
            month: (i32::from(now.wYear), u32::from(now.wMonth)),
            hover: None,
            tracking_leave: false,
            opacity: Fade::at(0.0),
        };
        f.scene = f.build(app);
        let (x, y, w, h) = f.rect(app.scale);
        f.hwnd = create_layer_window(CLASS, w!("veloce flyout"), x, y, w, h)?;
        f.opacity.to(1.0);
        f.paint(&app.palette);
        // SAFETY: our own window, just created by this thread.
        let _ = unsafe { SetForegroundWindow(f.hwnd) };
        Ok(f)
    }

    fn metrics(app: &App) -> Metrics {
        Metrics {
            scale: app.scale,
            font_px: app.font_px(),
            radius: app.palette.layout.pill_radius * app.scale,
            border_px: (app.palette.layout.border_width * app.scale).max(0.0),
        }
    }

    fn build(&self, app: &App) -> Scene {
        let m = Self::metrics(app);
        match self.kind {
            FlyoutKind::Calendar => flyout::calendar_scene(&calendar_view(self.month.0, self.month.1), &m, self.hover),
            FlyoutKind::System => flyout::system_scene(&system_rows(&app.sampler, &app.config), &m),
        }
    }

    /// Window position and size in screen pixels for the current scene.
    fn rect(&self, scale: f32) -> (i32, i32, i32, i32) {
        let (w, h) = (self.scene.width.ceil(), self.scene.height.ceil());
        let (x, y) = flyout::place(self.anchor, w, h, self.monitor, GAP_DIP * scale);
        (x as i32, y as i32, w as i32, h as i32)
    }

    /// Rebuilds the content; draws only if it changed. A new size moves the window and rebuilds the renderer.
    fn update(&mut self, app: &App) {
        let scene = self.build(app);
        if scene == self.scene {
            return;
        }
        let resized = (scene.width, scene.height) != (self.scene.width, self.scene.height);
        self.scene = scene;
        if resized {
            let (x, y, w, h) = self.rect(app.scale);
            self.renderer = None;
            // SAFETY: our own window; plain numbers.
            let _ = unsafe { SetWindowPos(self.hwnd, Some(HWND_TOPMOST), x, y, w, h, SWP_NOACTIVATE) };
        }
        self.paint(&app.palette);
    }

    /// Once a second: new loads in the system flyout, a new day in the calendar.
    pub fn refresh(&mut self, app: &App) {
        self.update(app);
    }

    /// One animation frame; true while still fading.
    pub fn anim_step(&mut self, dt_ms: f32, palette: &Palette) -> bool {
        if !self.opacity.moving() {
            return false;
        }
        let moving = self.opacity.step(dt_ms);
        self.paint(palette);
        moving
    }

    fn paint(&mut self, palette: &Palette) {
        for _ in 0..2 {
            if self.renderer.is_none() {
                match Renderer::new(self.hwnd, self.scene.width.ceil() as u32, self.scene.height.ceil() as u32, &palette.text.font_family) {
                    Ok(r) => self.renderer = Some(r),
                    Err(e) => {
                        log("flyout renderer", &e);
                        return;
                    }
                }
            }
            let Some(r) = &self.renderer else { return };
            match r.draw(&self.scene, palette, self.opacity.eased()) {
                Ok(Frame::Shown) => return,
                Ok(Frame::DeviceLost) => self.renderer = None,
                Err(e) => {
                    log("flyout draw", &e);
                    return;
                }
            }
        }
    }

    fn act(&mut self, action: Action, app: &App) {
        let now = local_time();
        self.month = match action {
            Action::PrevMonth => calendar::add_months(self.month.0, self.month.1, -1),
            Action::NextMonth => calendar::add_months(self.month.0, self.month.1, 1),
            Action::ThisMonth => (i32::from(now.wYear), u32::from(now.wMonth)),
        };
        self.update(app);
    }

    fn set_hover(&mut self, hover: Option<Action>, app: &App) {
        if hover != self.hover {
            self.hover = hover;
            self.update(app);
        }
    }

    /// Releases the GPU objects, then the window.
    pub fn close(mut self) {
        self.renderer = None;
        // SAFETY: our own window; any message it sends meanwhile finds the app state busy and gets the default.
        let _ = unsafe { DestroyWindow(self.hwnd) };
    }
}

/// Runs `f` on the open flyout if it is the window `hwnd`, with the rest of the app state alongside.
fn with_flyout(hwnd: HWND, f: impl FnOnce(&mut Flyout, &mut App)) {
    with_app(|a| {
        let Some(mut fl) = a.flyout.take() else { return };
        if fl.hwnd == hwnd {
            f(&mut fl, a);
        }
        a.flyout = Some(fl);
    });
}

extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_MOUSEMOVE => {
            let (x, y) = client_point(lp);
            let mut start = false;
            with_flyout(hwnd, |f, a| {
                f.set_hover(f.scene.hit(x + 0.5, y + 0.5), a);
                start = !std::mem::replace(&mut f.tracking_leave, true);
            });
            if start {
                track_leave(hwnd);
            }
            return LRESULT(0);
        }
        WM_MOUSELEAVE => {
            with_flyout(hwnd, |f, a| {
                f.tracking_leave = false;
                f.set_hover(None, a);
            });
            return LRESULT(0);
        }
        WM_LBUTTONUP => {
            let (x, y) = client_point(lp);
            with_flyout(hwnd, |f, a| {
                if let Some(action) = f.scene.hit(x + 0.5, y + 0.5) {
                    f.act(action, a);
                }
            });
            return LRESULT(0);
        }
        WM_MOUSEWHEEL => {
            let delta = ((wp.0 >> 16) & 0xFFFF) as u16 as i16;
            with_flyout(hwnd, |f, a| {
                if f.kind == FlyoutKind::Calendar && delta != 0 {
                    f.act(if delta > 0 { Action::PrevMonth } else { Action::NextMonth }, a);
                }
            });
            return LRESULT(0);
        }
        WM_KEYDOWN => {
            let key = wp.0 as u16;
            if key == VK_ESCAPE.0 {
                with_app(|a| a.close_flyout(false));
            } else if key == VK_LEFT.0 || key == VK_RIGHT.0 {
                with_flyout(hwnd, |f, a| {
                    if f.kind == FlyoutKind::Calendar {
                        f.act(if key == VK_LEFT.0 { Action::PrevMonth } else { Action::NextMonth }, a);
                    }
                });
            }
            return LRESULT(0);
        }
        WM_ACTIVATE => {
            // Lost focus: the user clicked somewhere else.
            if (wp.0 & 0xFFFF) as u32 == WA_INACTIVE {
                with_app(|a| {
                    if a.flyout.as_ref().is_some_and(|f| f.hwnd == hwnd) {
                        a.close_flyout(true);
                    }
                });
            }
        }
        WM_PAINT => {
            // SAFETY: our own window; DirectComposition shows the last frame.
            let _ = unsafe { ValidateRect(Some(hwnd), None) };
            with_flyout(hwnd, |f, a| f.paint(&a.palette));
            return LRESULT(0);
        }
        _ => {}
    }
    // SAFETY: default handling of a message for our own window.
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}
