//! Application state, widget lifecycle, live Oxid sync, and event handling.

use crate::config::{DeskGridConfig, WidgetInstance, new_id};
use crate::draw::{self, FocusTimer, HitAction};
use crate::drop_preview::DropPreview;
use crate::gallery_win::{GalleryEvent, GalleryWindow, drain_gallery_events};
use crate::gdi::wide;
use crate::grid::{DesktopGrid, WidgetSize};
use crate::telemetry::TelemetryService;
use crate::theme::DeskTheme;
use crate::wallpaper;
use crate::widget_win::{WidgetEvent, WidgetWindow, drain_events};
use std::ptr::{null, null_mut};
use windows_sys::Win32::UI::Shell::ShellExecuteW;
use windows_sys::Win32::UI::WindowsAndMessaging::*;

pub struct App {
    pub cfg: DeskGridConfig,
    pub theme: DeskTheme,
    pub telemetry: TelemetryService,
    pub focus: FocusTimer,
    pub windows: Vec<Box<WidgetWindow>>,
    pub gallery: Box<GalleryWindow>,
    pub drop_preview: DropPreview,
    pub edit_mode: bool,
    pub hidden_all: bool,
    tick: u64,
    last_weather_rev: u64,
    last_day: u16,
}

impl App {
    pub fn new(reset: bool) -> Box<Self> {
        let mut cfg = if reset {
            let d = DeskGridConfig::create_default();
            d.save();
            d
        } else {
            DeskGridConfig::load()
        };
        let m = DesktopGrid::metrics();
        if DesktopGrid::snap_all(m, &mut cfg.widgets) {
            cfg.save();
        }
        let theme = DeskTheme::load_from_oxid();
        let mut telemetry = TelemetryService::new();
        let city = active_weather_city(&cfg);
        telemetry.request_weather(&city, true);
        let _ = telemetry.sample(&city);

        let mut app = Box::new(Self {
            cfg,
            theme,
            telemetry,
            focus: FocusTimer::default(),
            windows: Vec::new(),
            gallery: GalleryWindow::create(),
            drop_preview: DropPreview::create(),
            edit_mode: false,
            hidden_all: false,
            tick: 0,
            last_weather_rev: 0,
            last_day: draw::local_time().wDay,
        });
        app.spawn_all();
        app
    }

    pub fn spawn_all(&mut self) {
        self.windows.clear();
        let snap = self.telemetry.latest.clone();
        for inst in &self.cfg.widgets {
            let mut win = WidgetWindow::create(inst);
            win.set_edit_mode(self.edit_mode);
            win.render(inst, &self.cfg, &self.theme, &snap, &self.focus, false);
            self.windows.push(win);
        }
    }

    pub fn render_all(&mut self) {
        let snap = self.telemetry.latest.clone();
        for win in &mut self.windows {
            if let Some(inst) = self.cfg.widgets.iter().find(|w| w.id == win.id) {
                win.sync_bounds(inst);
                win.render(inst, &self.cfg, &self.theme, &snap, &self.focus, false);
            }
        }
        if self.edit_mode {
            self.gallery.render(&self.theme, &snap);
        }
    }

    pub fn set_edit_mode(&mut self, enabled: bool) {
        self.edit_mode = enabled;
        if !enabled { self.drop_preview.hide(); }
        for w in &mut self.windows { w.set_edit_mode(enabled); }
        self.gallery.set_visible(enabled);
        self.render_all();
    }

    pub fn align_all(&mut self) {
        let m = DesktopGrid::metrics();
        DesktopGrid::snap_all(m, &mut self.cfg.widgets);
        self.cfg.save();
        self.render_all();
    }

    pub fn toggle_hide_all(&mut self) {
        self.hidden_all = !self.hidden_all;
        if self.hidden_all && self.edit_mode { self.set_edit_mode(false); }
        for w in &self.windows {
            unsafe { ShowWindow(w.hwnd, if self.hidden_all { SW_HIDE } else { SW_SHOWNOACTIVATE }) };
        }
    }

    fn add_widget(&mut self, kind: String, size: WidgetSize) {
        let m = DesktopGrid::metrics();
        let slot = DesktopGrid::find_best_open_for_new(m, size, &self.cfg.widgets);
        let inst = WidgetInstance {
            id: new_id(),
            kind: kind.clone(),
            size,
            x: slot.x,
            y: slot.y,
            city: self.cfg.default_city.clone(),
            use_fahrenheit: self.cfg.use_fahrenheit,
        };
        let mut win = WidgetWindow::create(&inst);
        win.set_edit_mode(self.edit_mode);
        let snap = self.telemetry.latest.clone();
        win.render(&inst, &self.cfg, &self.theme, &snap, &self.focus, false);
        self.cfg.widgets.push(inst);
        self.cfg.save();
        self.windows.push(win);
        if kind == "weather" {
            let city = active_weather_city(&self.cfg);
            self.telemetry.request_weather(&city, true);
        }
    }

    pub fn on_tick(&mut self) {
        self.tick += 1;
        self.focus.tick();
        let city = active_weather_city(&self.cfg);
        let snap = self.telemetry.sample(&city);

        let next_theme = DeskTheme::load_from_oxid();
        if next_theme.signature != self.theme.signature {
            self.theme = next_theme;
            self.render_all();
            return;
        }
        if self.tick.is_multiple_of(3) && wallpaper::check_changed() {
            self.render_all();
            return;
        }
        let today = draw::local_time().wDay;
        let day_changed = today != self.last_day;
        self.last_day = today;
        let weather_changed = snap.weather.rev != self.last_weather_rev;
        self.last_weather_rev = snap.weather.rev;

        for win in &mut self.windows {
            let Some(inst) = self.cfg.widgets.iter().find(|w| w.id == win.id) else { continue };
            let need = match inst.kind.as_str() {
                "clock" => true,
                "battery" | "activity" => self.tick.is_multiple_of(2),
                "calendar" => day_changed,
                "weather" => weather_changed,
                _ => false,
            };
            if need && !self.hidden_all {
                win.render(inst, &self.cfg, &self.theme, &snap, &self.focus, false);
            }
        }
    }

    pub fn process_events(&mut self) {
        for ev in drain_events() {
            match ev {
                WidgetEvent::EnterEdit => self.set_edit_mode(true),
                WidgetEvent::AlignAll => self.align_all(),
                WidgetEvent::Remove(id) => {
                    self.cfg.widgets.retain(|w| w.id != id);
                    self.windows.retain(|w| w.id != id);
                    self.cfg.save();
                }
                WidgetEvent::SetSize(id, sz) => {
                    let m = DesktopGrid::metrics();
                    if let Some(pos) = self.cfg.widgets.iter().position(|w| w.id == id) {
                        let (cx, cy) = (self.cfg.widgets[pos].x, self.cfg.widgets[pos].y);
                        let slot = DesktopGrid::find_nearest_free(m, cx, cy, sz, &self.cfg.widgets, Some(&id));
                        self.cfg.widgets[pos].size = sz;
                        self.cfg.widgets[pos].x = slot.x;
                        self.cfg.widgets[pos].y = slot.y;
                        self.cfg.save();
                        self.render_all();
                    }
                }
                WidgetEvent::DragEnd => {
                    self.drop_preview.hide();
                    let m = DesktopGrid::metrics();
                    for win in &mut self.windows {
                        if let Some(pos) = self.cfg.widgets.iter().position(|w| w.id == win.id) {
                            let sz = self.cfg.widgets[pos].size;
                            let slot = DesktopGrid::find_nearest_free(m, win.x, win.y, sz, &self.cfg.widgets, Some(&win.id));
                            self.cfg.widgets[pos].x = slot.x;
                            self.cfg.widgets[pos].y = slot.y;
                            win.sync_bounds(&self.cfg.widgets[pos]);
                        }
                    }
                    self.cfg.save();
                    self.render_all();
                }
                WidgetEvent::Moved(id, nx, ny) => {
                    let m = DesktopGrid::metrics();
                    if let Some(inst) = self.cfg.widgets.iter().find(|w| w.id == id).cloned() {
                        let slot = DesktopGrid::find_nearest_free(m, nx, ny, inst.size, &self.cfg.widgets, Some(&id));
                        self.drop_preview.show_slot(slot, &self.theme);
                        if let Some(win) = self.windows.iter_mut().find(|w| w.id == id) {
                            let snap = self.telemetry.latest.clone();
                            win.render(&inst, &self.cfg, &self.theme, &snap, &self.focus, true);
                            unsafe { SetWindowPos(win.hwnd, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE) };
                        }
                    }
                }
                WidgetEvent::Action(act) => match act {
                    HitAction::ToggleFocus => { self.focus.toggle(); self.render_all(); }
                    HitAction::ToggleTask(idx) => {
                        if let Some(t) = self.cfg.tasks.get_mut(idx) {
                            t.done = !t.done;
                            self.cfg.save();
                            self.render_all();
                        }
                    }
                    HitAction::Launch(idx) => {
                        if let Some(item) = self.cfg.launch_items.get(idx) {
                            let (open, tgt) = (wide("open"), wide(&item.target));
                            unsafe { ShellExecuteW(null_mut(), open.as_ptr(), tgt.as_ptr(), null(), null(), SW_SHOWNORMAL) };
                        }
                    }
                    HitAction::Configure | HitAction::AddTask => {
                        let pf = std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".into());
                        let (open, oxid) = (wide("open"), wide(&format!(r"{pf}\topbar\oxid-settings.exe")));
                        unsafe { ShellExecuteW(null_mut(), open.as_ptr(), oxid.as_ptr(), null(), null(), SW_SHOWNORMAL) };
                    }
                    _ => {}
                },
            }
        }
        for ge in drain_gallery_events() {
            match ge {
                GalleryEvent::AddWidget(k, sz) => self.add_widget(k, sz),
                GalleryEvent::AlignAll => self.align_all(),
                GalleryEvent::ResetLayout => {
                    self.cfg.widgets = DeskGridConfig::create_default().widgets;
                    self.cfg.save();
                    self.spawn_all();
                }
                GalleryEvent::Done => self.set_edit_mode(false),
                GalleryEvent::Redraw => self.render_all(),
            }
        }
    }
}

fn active_weather_city(cfg: &DeskGridConfig) -> String {
    cfg.widgets.iter()
        .find(|w| w.kind == "weather" && !w.city.trim().is_empty())
        .map(|w| w.city.clone())
        .unwrap_or_else(|| cfg.default_city.clone())
}
