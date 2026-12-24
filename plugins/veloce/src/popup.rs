//! The flyout window: one at a time, opened by a click on a pill, placed under it, faded in. It closes when it
//! loses focus (a click anywhere else), on Esc, or on a second click on its pill. What it shows is built by
//! `flyout.rs`; this file is the window and its messages. The launcher flyout also takes typed text and starts apps.

use crate::anim::Fade;
use crate::calendar;
use crate::commands::{self, Command, Do, Entry, Kind};
use crate::flyout::{self, FlyoutKind, LauncherView, Metrics};
use crate::quick::QuickView;
use crate::launcher::{self, MAX_ROWS};
use crate::layout::Bounds;
use crate::modules::sys::{calendar_view, local_time, system_rows};
use crate::palette::Palette;
use crate::renderer::{Frame, Gpu, Renderer};
use std::cell::RefCell;
use std::collections::HashSet;
use std::rc::Rc;
use crate::scene::{Action, Scene};
use crate::win::{App, WM_MOUSELEAVE, client_point, create_layer_window, log, register_class, track_leave, with_app};
use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows::Win32::Graphics::Gdi::ValidateRect;
use windows::Win32::System::Com::{COINIT_APARTMENTTHREADED, CoInitializeEx};
use windows::Win32::UI::Input::KeyboardAndMouse::{GetKeyState, ReleaseCapture, SetCapture, VK_BACK, VK_CONTROL, VK_DOWN, VK_ESCAPE, VK_LEFT, VK_RETURN, VK_RIGHT, VK_SHIFT, VK_TAB, VK_UP, VK_SPACE, VK_DELETE};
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
    pub kind: FlyoutKind,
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
    /// The launcher's state.
    query: String,
    /// The launcher's rows, best first: apps and commands.
    results: Vec<Row>,
    /// The dock's pins as launcher rows (name, row), for the list before anything is typed and for searches: WinRust's
    /// own programs are not in the Start menu's app list.
    pins: Vec<(String, String)>,
    /// Files from WinRust's search for `files_for`, and the number of the request asked last.
    files: Vec<String>,
    files_for: String,
    files_req: u64,
    /// Tab on a row: the row, the selection to go back to; `results` then holds its actions.
    acts: Option<(Row, usize)>,
    selected: usize,
    /// The launcher shows all apps as a grid ("Show all apps"), and its first visible row.
    grid: bool,
    scroll: usize,
    /// The app list was read (until then the launcher says it is loading).
    apps_loaded: bool,
    /// Set by an action that ends the flyout (an app was started): closed once the handler returns.
    closing: bool,
    /// The bar's GPU objects: the flyout draws with them and keeps the launcher's app icons in their cache.
    gpu: Option<Rc<Gpu>>,
    /// Picture keys of app icons the shell could not give.
    no_icon: RefCell<HashSet<u64>>,
    /// Quick settings: the volume and brightness read last, the slider being dragged, seconds since the radios were read.
    volume: Option<(u32, bool)>,
    brightness: Option<u32>,
    link: Option<crate::link::Link>,
    drag: Option<Action>,
    radio_age: u32,
    /// The power button waiting for its second click, and when the first came (ms).
    armed: Option<(flyout::Power, u64)>,
}

impl Flyout {
    /// Builds the content, creates the window under `anchor` (screen pixels) and gives it focus, so a click elsewhere
    /// closes it.
    pub fn open(app: &mut App, kind: FlyoutKind, pill: usize, anchor: Bounds, monitor: Bounds) -> Result<Flyout> {
        // where the clipboard history pastes, if it is opened from here (the launcher's "Clipboard")
        crate::clips::sys::remember_target();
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
            query: String::new(),
            results: Vec::new(),
            pins: Vec::new(),
            files: Vec::new(),
            files_for: String::new(),
            files_req: 0,
            acts: None,
            selected: 0,
            grid: false,
            scroll: 0,
            apps_loaded: false,
            closing: false,
            gpu: app.gpu(),
            no_icon: RefCell::new(HashSet::new()),
            volume: None,
            brightness: None,
            link: None,
            drag: None,
            radio_age: 0,
            armed: None,
        };
        if kind == FlyoutKind::Notifications {
            crate::notif::refresh();
        }
        if kind == FlyoutKind::Quick {
            crate::radio::refresh(true);
            f.read_levels(app);
        }
        if kind == FlyoutKind::Launcher {
            // Apps get installed while the bar runs: read the list again when it is older than ten minutes.
            winrust_common::apps::refresh_if_older(std::time::Duration::from_secs(600));
            f.pins = pin_rows(&app.config.dock.pinned);
            f.search();
        }
        f.scene = f.build(app);
        let (x, y, w, h) = f.rect(app.scale);
        f.hwnd = create_layer_window(CLASS, w!("veloce flyout"), x, y, w, h)?;
        f.opacity.to(1.0);
        f.paint(&app.palette);
        // Opened by the Win key (from the keyboard hook) veloce did not get the last input, and a plain
        // SetForegroundWindow is refused: the flyout would show but typing would go to the window below.
        winrust_common::fg::force(f.hwnd.0);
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
            FlyoutKind::System => {
                let labels = power_labels();
                let sleeps = can_sleep();
                let power = flyout::PowerView {
                    buttons: flyout::Power::ALL
                        .into_iter()
                        .zip(labels)
                        .filter(|(p, _)| sleeps || *p != flyout::Power::Sleep)
                        .map(|(p, l)| (p, l.to_string()))
                        .collect(),
                    armed: self.armed.map(|(p, _)| p),
                    confirm: confirm_label().to_string(),
                };
                flyout::system_scene(&system_rows(&app.sampler, &app.config), &m, Some(&power), self.hover)
            }
            FlyoutKind::Launcher => {
                let v = LauncherView {
                    query: self.field_text(),
                    query_width: app.measure_ui(&self.field_text()),
                    placeholder: t!("Приложения, параметры, действия", "Apps, settings, actions", ja: "アプリ、設定、操作",
                        pt: "Apps, configurações, ações", zh: "应用、设置、操作", tw: "應用程式、設定、動作", ko: "앱, 설정, 작업",
                        cs: "Aplikace, nastavení, akce", es: "Aplicaciones, configuración, acciones", de: "Apps, Einstellungen, Aktionen",
                        fr: "Applications, paramètres, actions", tr: "Uygulamalar, ayarlar, eylemler").to_string(),
                    rows: self.shown().iter().map(|r| self.row_label(r)).collect(),
                    images: self
                        .shown()
                        .iter()
                        .map(|r| match r {
                            Row::App { row, .. } | Row::File(row) => self.app_icon(row, self.icon_px(app.scale)),
                            Row::Cmd(_) => 0,
                        })
                        .collect(),
                    glyphs: self.shown().iter().map(|r| if let Row::Cmd(c) = r { Some(c.glyph) } else { None }).collect(),
                    selected: self.selected,
                    grid: self.grid,
                    first: self.first_shown(),
                    total: self.results.len(),
                    toggle_label: if self.acts.is_some() {
                        t!("Назад (Esc)", "Back (Esc)", ja: "戻る (Esc)", pt: "Voltar (Esc)", zh: "返回 (Esc)", tw: "返回 (Esc)",
                            ko: "뒤로 (Esc)", cs: "Zpět (Esc)", es: "Volver (Esc)", de: "Zurück (Esc)", fr: "Retour (Échap)", tr: "Geri (Esc)")
                    } else if self.grid {
                        t!("Свернуть", "Show less", ja: "表示を減らす", pt: "Mostrar menos", zh: "收起", tw: "顯示較少", ko: "간단히 보기",
                            cs: "Zobrazit méně", es: "Mostrar menos", de: "Weniger anzeigen", fr: "Afficher moins", tr: "Daha az göster")
                    } else {
                        t!("Все приложения", "Show all apps", ja: "すべてのアプリを表示", pt: "Mostrar todos os apps", zh: "显示所有应用",
                            tw: "顯示所有應用程式", ko: "모든 앱 표시", cs: "Zobrazit všechny aplikace", es: "Mostrar todas las aplicaciones",
                            de: "Alle Apps anzeigen", fr: "Afficher toutes les applications", tr: "Tüm uygulamaları göster")
                    }
                    .to_string(),
                    empty: if self.apps_loaded {
                        t!("Приложения не найдены", "No apps found", ja: "アプリが見つかりません", pt: "Nenhum app encontrado",
                            zh: "未找到应用", tw: "找不到應用程式", ko: "앱을 찾을 수 없음", cs: "Žádné aplikace nenalezeny",
                            es: "No se encontraron aplicaciones", de: "Keine Apps gefunden", fr: "Aucune application trouvée",
                            tr: "Uygulama bulunamadı").to_string()
                    } else {
                        t!("Загрузка приложений…", "Loading apps…", ja: "アプリを読み込み中…", pt: "Carregando apps…",
                            zh: "正在加载应用…", tw: "正在載入應用程式…", ko: "앱을 불러오는 중…", cs: "Načítání aplikací…",
                            es: "Cargando aplicaciones…", de: "Apps werden geladen…", fr: "Chargement des applications…",
                            tr: "Uygulamalar yükleniyor…").to_string()
                    },
                };
                let hover = match self.hover {
                    Some(Action::Launch(i)) => Some(i),
                    Some(Action::ToggleGrid) => Some(flyout::TOGGLE_HOVER),
                    _ => None,
                };
                flyout::launcher_scene(&v, &m, hover)
            }
            FlyoutKind::Quick => crate::quick::quick_scene(&self.quick_view(), &m, self.hover),
            FlyoutKind::Notifications => crate::notes::notes_scene(&notes_view(), &m, self.hover),
            FlyoutKind::Clips => crate::clips::clips_scene(&clips_view(self.selected), &m, self.hover),
            FlyoutKind::TrayOverflow => {
                let keys = crate::traywin::image_keys();
                let hover = match self.hover {
                    Some(Action::TrayIcon(i)) => Some(i),
                    _ => None,
                };
                flyout::tray_scene(keys.get(app.tray_on_bar()..).unwrap_or(&[]), &m, hover)
            }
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

    /// Once a second: new loads in the system flyout, a new day in the calendar, the app list once it is read.
    pub fn refresh(&mut self, app: &mut App) {
        // A power button armed and not clicked again within four seconds goes back to normal.
        if self.armed.is_some_and(|(_, t)| crate::win::now_ms().saturating_sub(t) > 4000) {
            self.armed = None;
        }
        if self.kind == FlyoutKind::Launcher && !self.apps_loaded {
            self.search();
        }
        if self.kind == FlyoutKind::Quick && self.drag.is_none() {
            self.read_levels(app);
            // Radios and networks every few seconds: a scan finds new networks, the list follows.
            self.radio_age += 1;
            if self.radio_age >= 3 {
                self.radio_age = 0;
                crate::radio::refresh(false);
            }
        }
        self.update(app);
    }

    /// The launcher's rows for the current query: the most launched apps while it is empty, else the best matches
    /// (by name, word starts, initials; launches break ties), as rust-search and Start rank them.
    /// The app index of the first result shown: the grid shows a window of rows.
    fn first_shown(&self) -> usize {
        if self.grid { self.scroll * launcher::GRID_COLS } else { 0 }
    }

    /// The results on screen now: all in the list (at most MAX_ROWS), a window of the grid.
    fn shown(&self) -> &[Row] {
        let n = if self.grid { launcher::GRID_COLS * launcher::GRID_ROWS } else { MAX_ROWS };
        let first = self.first_shown().min(self.results.len());
        &self.results[first..(first + n).min(self.results.len())]
    }

    fn icon_px(&self, scale: f32) -> f32 {
        if self.grid { flyout::grid_icon_px(scale) } else { flyout::launcher_icon_px(scale) }
    }

    /// Moves the launcher's selection by an arrow key and keeps it in view.
    fn move_launcher(&mut self, dx: i32, dy: i32, app: &App) {
        let len = self.results.len().min(if self.grid { usize::MAX } else { MAX_ROWS });
        self.selected = if self.grid {
            launcher::grid_move(self.selected, len, launcher::GRID_COLS, dx, dy)
        } else {
            launcher::move_selection(self.selected, len, dy)
        };
        if self.grid {
            self.scroll = launcher::scroll_to(self.selected, self.scroll, launcher::GRID_COLS, launcher::GRID_ROWS);
        }
        self.update(app);
    }

    /// The wheel over the grid scrolls it a row per notch.
    fn scroll_grid(&mut self, delta: i16, app: &App) {
        let max = launcher::max_scroll(self.results.len(), launcher::GRID_COLS, launcher::GRID_ROWS);
        self.scroll = if delta > 0 { self.scroll.saturating_sub(1) } else { (self.scroll + 1).min(max) };
        self.update(app);
    }

    /// The launcher's rows for the query, and a request to WinRust's search when the query is new.
    fn search(&mut self) {
        let q = self.query.trim().to_string();
        if q != self.files_for {
            self.files_for = q.clone();
            self.files.clear();
            if !self.grid {
                if let Some(ask) = crate::finder::worth_asking(&q) {
                    self.files_req = NEXT_FILES_REQ.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                    crate::finder::sys::ask(self.files_req, ask, self.hwnd);
                }
            }
        }
        self.compose();
    }

    /// WinRust's search answered request `number`: its files join the rows, the selection stays where it was.
    pub fn files_ready(&mut self, number: u64, app: &App) {
        if number != self.files_req || self.kind != FlyoutKind::Launcher {
            return;
        }
        let Some((files, up)) = crate::finder::sys::answer(number) else { return };
        if !up && cfg!(debug_assertions) {
            eprintln!("veloce: WinRust's search is not running: no files in the launcher");
        }
        self.files = files;
        if self.acts.is_some() {
            return; // shown when the actions are left
        }
        let selected = self.selected;
        self.compose();
        self.selected = selected.min(self.results.len().saturating_sub(1));
        self.update(app);
    }

    fn compose(&mut self) {
        use winrust_common::{apps, usage};
        let Some(list) = apps::cached() else {
            self.apps_loaded = false;
            self.results.clear();
            return;
        };
        self.apps_loaded = true;
        let q = self.query.trim();
        self.scroll = 0;
        let app_row = |name: &str, row: &str| Row::App { name: name.to_string(), row: row.to_string() };
        self.results = if q.is_empty() && self.grid {
            let names: Vec<&str> = list.iter().map(|a| a.name.as_str()).collect();
            launcher::by_name(&names).into_iter().map(|i| app_row(&list[i].name, &list[i].row)).collect()
        } else if q.is_empty() {
            // The apps the user starts, then the dock's pins.
            let items: Vec<(&str, u32)> = list.iter().map(|a| (a.name.as_str(), usage::count(&a.name.to_lowercase()))).collect();
            let names: Vec<String> = self.pins.iter().map(|(n, _)| pin_display(n, &list)).collect();
            let pins: Vec<&str> = names.iter().map(|n| n.as_str()).collect();
            launcher::start_list(&items, &pins, MAX_ROWS)
                .into_iter()
                .map(|(from_apps, i)| if from_apps { app_row(&list[i].name, &list[i].row) } else { app_row(&names[i], &self.pins[i].1) })
                .collect()
        } else {
            // Commands (Settings pages, veloce's actions) share the list, not the grid.
            let (cmds, first) =
                if self.grid { (Vec::new(), false) } else { commands::find(q, &command_entries(), &command_words()) };
            let prefixed = q.starts_with(['>', '?', '=', '/']);
            let files_only = q.starts_with('/');
            let files: Vec<Row> = if self.grid {
                Vec::new()
            } else {
                let n = if files_only { MAX_ROWS } else { crate::finder::MIXED };
                self.files.iter().take(n).map(|p| Row::File(p.clone())).collect()
            };
            // A sum or a conversion: its answer first, Enter copies it.
            let answer = if self.grid {
                None
            } else {
                crate::calc::answer(q).map(|a| Row::Cmd(Command { label: a.label, glyph: '\u{E8EF}', run: Do::Copy(a.copy) }))
            };
            let cmds = if q.starts_with(['=', '/']) { Vec::new() } else { cmds };
            let apps: Vec<Row> = if prefixed {
                Vec::new()
            } else {
                let mut found: Vec<Row> = apps::app_rows_by(&mut Vec::new(), &list, q, usage::count)
                    .into_iter()
                    .filter_map(|row| list.iter().find(|a| a.row == row).map(|a| app_row(&a.name, &row)))
                    .collect();
                // Pins the app list does not have (WinRust's programs, a program by its path), by name.
                for (name, row) in &self.pins {
                    let name = pin_display(name, &list);
                    let listed = found.iter().any(|r| matches!(r, Row::App { name: n, .. } if n.eq_ignore_ascii_case(&name)));
                    if !listed && commands::words_match(q, &name) {
                        found.push(app_row(&name, row));
                    }
                }
                found
            };
            if self.grid {
                apps
            } else {
                // A command with its value ("vol 30") goes first; the others after the apps, keeping room for a few.
                let mut cmds = cmds.into_iter().map(Row::Cmd);
                let mut rows: Vec<Row> = answer.into_iter().collect();
                if first {
                    rows.extend(cmds.next());
                }
                let rest: Vec<Row> = cmds.collect();
                let room = MAX_ROWS.saturating_sub(rows.len() + rest.len().min(3) + files.len());
                rows.extend(apps.into_iter().take(room));
                rows.extend(files);
                rows.extend(rest);
                rows.truncate(MAX_ROWS);
                rows
            }
        };
        self.selected = 0;
    }

    /// A typed character or Backspace in the launcher.
    fn edit_query(&mut self, app: &App, change: impl FnOnce(&mut String) -> bool) {
        if self.kind != FlyoutKind::Launcher {
            return;
        }
        // Typing in a row's actions goes back to the results and types there. (Tab also arrives here as a character,
        // which changes nothing and must not leave the actions.)
        let mut q = self.query.clone();
        if !change(&mut q) {
            return;
        }
        self.acts = None;
        self.query = q;
        self.search();
        self.update(app);
    }

    /// A row's text: an app's name, a command's label (and "Confirm" on a power command waiting for its second Enter).
    fn row_label(&self, r: &Row) -> String {
        match r {
            Row::App { name, .. } => name.clone(),
            Row::Cmd(Command { label, run: Do::Power(p), .. }) if self.armed.map(|(a, _)| a) == Some(*p) => {
                format!("{label}: {}", confirm_label())
            }
            Row::Cmd(c) => c.label.clone(),
            Row::File(path) => crate::finder::label(path),
        }
    }

    /// Runs a command of the launcher, and closes it.
    fn run_command(&mut self, run: Do, app: &mut App) {
        match run {
            Do::Settings(page) => return self.open_settings(page),
            Do::Tile(t, on) => crate::radio::set_tile(t, on.unwrap_or_else(|| !crate::radio::tile(t).unwrap_or(false))),
            Do::Volume(v) => {
                app.sampler.devices().set_volume(v);
                app.status_changed();
            }
            Do::Mute => {
                app.sampler.devices().toggle_mute();
                app.status_changed();
            }
            Do::Brightness(v) => crate::radio::set_brightness(v),
            Do::Act(act) => return self.run_act(act, app),
            Do::Clips => {
                // opened by the host once the launcher is gone
                crate::clips::sys::open_later(app.host());
            }
            Do::Copy(text) => {
                if !copy_text(self.hwnd, &text) {
                    eprintln!("veloce: could not copy {text:?} to the clipboard");
                }
            }
            Do::Power(p) => {
                if p.needs_confirm() && self.armed.map(|(a, _)| a) != Some(p) {
                    self.armed = Some((p, crate::win::now_ms()));
                    self.update(app);
                    return;
                }
                return self.power(p);
            }
        }
        self.closing = true;
    }

    /// Tab: the selected row's actions in place of the results; Tab again (or Shift+Tab) goes back.
    fn tab(&mut self, back: bool, app: &App) {
        if self.kind != FlyoutKind::Launcher || self.grid {
            return;
        }
        // Tab or Shift+Tab in a row's actions goes back; Shift+Tab on the results does nothing.
        if self.leave_acts(app) || back {
            return;
        }
        let Some(row) = self.results.get(self.selected).cloned() else { return };
        let Some(subject) = self.subject(&row, app) else { return };
        let rows = crate::actions::of(&subject)
            .into_iter()
            .map(|a| Row::Cmd(Command { label: act_label(a).to_string(), glyph: crate::actions::glyph(a), run: Do::Act(a) }))
            .collect();
        self.acts = Some((row, self.selected));
        self.results = rows;
        self.selected = 0;
        self.update(app);
    }

    /// The search field's text: the query, or in a row's actions "name ›" (a file's name without its folder).
    fn field_text(&self) -> String {
        match &self.acts {
            Some((Row::File(path), _)) => {
                let name = path.trim_end_matches('\\').rsplit('\\').next().unwrap_or(path);
                format!("{name}  \u{203A}")
            }
            Some((row, _)) => format!("{}  \u{203A}", self.row_label(row)),
            None => self.query.clone(),
        }
    }

    /// Back from a row's actions to the results (with any files that came meanwhile).
    fn leave_acts(&mut self, app: &App) -> bool {
        let Some((_, selected)) = self.acts.take() else { return false };
        self.compose();
        self.selected = selected.min(self.results.len().saturating_sub(1));
        self.update(app);
        true
    }

    /// What is known about a row for its actions; `None` for a command.
    fn subject(&self, row: &Row, app: &App) -> Option<crate::actions::Subject> {
        let pinned = |spec: &str| app.config.dock.pinned.iter().any(|p| p.trim().eq_ignore_ascii_case(spec));
        match row {
            Row::Cmd(_) => None,
            Row::File(path) => {
                let dir = std::path::Path::new(path).is_dir();
                let exe = path.to_ascii_lowercase().ends_with(".exe");
                let path = if dir && !path.ends_with('\\') { format!("{path}\\") } else { path.clone() };
                Some(crate::actions::Subject { file: true, pinned: exe.then(|| pinned(&path)), path: Some(path) })
            }
            Row::App { row, .. } => {
                use winrust_common::apps;
                let path = match apps::id_of(row) {
                    Some(id) => apps::program_path(id),
                    None => Some(row.clone()),
                };
                let spec = pin_spec(row);
                Some(crate::actions::Subject { file: false, pinned: spec.map(|s| pinned(&s)), path })
            }
        }
    }

    /// Runs an action of the row Tab was pressed on, and closes the launcher.
    fn run_act(&mut self, act: crate::actions::Act, app: &mut App) {
        use crate::actions::Act;
        let Some((row, _)) = self.acts.take() else { return };
        let subject = self.subject(&row, app);
        let path = subject.as_ref().and_then(|s| s.path.clone()).map(|p| p.trim_end_matches('\\').to_string());
        match act {
            Act::Open => {
                self.results = vec![row];
                return self.launch(0, app);
            }
            Act::Pin | Act::Unpin => {
                let spec = match &row {
                    Row::App { row, .. } => pin_spec(row),
                    _ => path.clone(),
                };
                if let Some(spec) = spec {
                    app.set_pin(&spec, act == Act::Pin);
                }
            }
            Act::CopyPath => {
                if let Some(p) = &path {
                    copy_text(self.hwnd, p);
                }
            }
            Act::OpenWith | Act::RunAsAdmin | Act::ShowInFolder => {
                if let Some(p) = path {
                    let _ = std::thread::Builder::new().name("action".into()).spawn(move || {
                        let ok = match act {
                            Act::OpenWith => shell_verb("openas", &p),
                            Act::RunAsAdmin => shell_verb("runas", &p),
                            _ => show_in_folder(&p),
                        };
                        if !ok {
                            eprintln!("veloce: {act:?} {p:?} failed");
                        }
                    });
                }
            }
        }
        self.closing = true;
    }

    /// Starts the launcher's row `i` (an app, or a command) and asks for the flyout to close.
    fn launch(&mut self, i: usize, app: &mut App) {
        let row = match self.results.get(i) {
            Some(Row::App { row, .. }) => row.clone(),
            Some(Row::Cmd(c)) => return self.run_command(c.run.clone(), app),
            Some(Row::File(path)) => {
                let path = path.clone();
                let _ = std::thread::Builder::new().name("open".into()).spawn(move || open_file(path));
                self.closing = true;
                return;
            }
            None => return,
        };
        // Off the UI thread: activating a Store app or starting a program can take a moment.
        let _ = std::thread::Builder::new().name("launch".into()).spawn(move || launch_row(row));
        self.closing = true;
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

    /// The picture key of a launcher row's app icon, read from the shell the first time (as the dock reads its icons);
    /// 0 when there is none.
    fn app_icon(&self, row: &str, px: f32) -> u64 {
        use std::hash::{Hash, Hasher};
        let Some(gpu) = &self.gpu else { return 0 };
        let mut h = std::collections::hash_map::DefaultHasher::new();
        row.hash(&mut h);
        (px as u32).hash(&mut h); // the grid's icons are larger than the list's
        let key = (h.finish() >> 3) | (1 << 61); // apart from the dock's and the tray's keys
        if gpu.has_image(key) {
            return key;
        }
        if self.no_icon.borrow().contains(&key) {
            return 0;
        }
        // Asked for twice the drawn size: the shell then picks a sharper image to scale down.
        let px = (px * 2.0) as i32;
        let ok = crate::dockwin::load_shell_icon(gpu, key, row, px);
        if ok {
            key
        } else {
            self.no_icon.borrow_mut().insert(key);
            0
        }
    }

    fn paint(&mut self, palette: &Palette) {
        for _ in 0..2 {
            if self.renderer.is_none() {
                let (w, h) = (self.scene.width.ceil() as u32, self.scene.height.ceil() as u32);
                let made = match &self.gpu {
                    Some(gpu) => Renderer::new(gpu, self.hwnd, w, h),
                    None => Renderer::standalone(self.hwnd, w, h, &palette.text.font_family),
                };
                match made {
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
                Ok(Frame::DeviceLost) => {
                    // The shared device is gone: draw with one of our own until the bar makes a new one.
                    self.renderer = None;
                    self.gpu = None;
                }
                Err(e) => {
                    log("flyout draw", &e);
                    return;
                }
            }
        }
    }

    /// The volume from the device itself (the volume pill may not be on the bar), the panel's brightness.
    fn read_levels(&mut self, app: &mut App) {
        self.volume = app.sampler.devices().volume();
        self.link = app.sampler.devices().read(true, false, false).network;
        self.brightness = crate::radio::brightness();
    }

    fn quick_view(&self) -> QuickView {
        use crate::quick::Tile;
        let tiles = [
            (Tile::Wifi, t!("Wi-Fi", "Wi-Fi", ja: "Wi-Fi", pt: "Wi-Fi", zh: "WLAN", tw: "Wi-Fi", ko: "Wi-Fi", cs: "Wi-Fi", es: "Wi-Fi",
                de: "WLAN", fr: "Wi-Fi", tr: "Wi-Fi")),
            (Tile::Bluetooth, t!("Bluetooth", "Bluetooth", ja: "Bluetooth", pt: "Bluetooth", zh: "蓝牙", tw: "藍牙", ko: "Bluetooth",
                cs: "Bluetooth", es: "Bluetooth", de: "Bluetooth", fr: "Bluetooth", tr: "Bluetooth")),
            (Tile::Airplane, t!("Режим «в самолёте»", "Airplane mode", ja: "機内モード", pt: "Modo avião", zh: "飞行模式", tw: "飛航模式",
                ko: "비행기 모드", cs: "Režim v letadle", es: "Modo avión", de: "Flugzeugmodus", fr: "Mode avion", tr: "Uçak modu")),
        ];
        let networks = crate::radio::networks();
        let words = crate::quick::ConnectionWords {
            ethernet: t!("Ethernet", "Ethernet", ja: "イーサネット", pt: "Ethernet", zh: "以太网", tw: "乙太網路", ko: "이더넷",
                cs: "Ethernet", es: "Ethernet", de: "Ethernet", fr: "Ethernet", tr: "Ethernet"),
            wifi: t!("Wi-Fi", "Wi-Fi", ja: "Wi-Fi", pt: "Wi-Fi", zh: "WLAN", tw: "Wi-Fi", ko: "Wi-Fi", cs: "Wi-Fi", es: "Wi-Fi",
                de: "WLAN", fr: "Wi-Fi", tr: "Wi-Fi"),
            offline: t!("Нет подключения", "Not connected", ja: "未接続", pt: "Não conectado", zh: "未连接", tw: "未連線",
                ko: "연결되지 않음", cs: "Nepřipojeno", es: "Sin conexión", de: "Nicht verbunden", fr: "Non connecté",
                tr: "Bağlı değil"),
            connected: t!("Подключено", "Connected", ja: "接続済み", pt: "Conectado", zh: "已连接", tw: "已連線", ko: "연결됨",
                cs: "Připojeno", es: "Conectado", de: "Verbunden", fr: "Connecté", tr: "Bağlı"),
            no_internet: t!("Нет интернета", "No internet", ja: "インターネットなし", pt: "Sem internet", zh: "无 Internet",
                tw: "沒有網際網路", ko: "인터넷 없음", cs: "Bez internetu", es: "Sin Internet", de: "Kein Internet",
                fr: "Pas d’Internet", tr: "İnternet yok"),
        };
        let ssid = networks.iter().find(|n| n.connected).map(|n| n.ssid.as_str());
        QuickView {
            connection: crate::quick::connection(self.link, ssid, &words),
            tiles: tiles.into_iter().filter_map(|(t, label)| crate::radio::tile(t).map(|on| (t, on, label.to_string()))).collect(),
            volume: self.volume,
            brightness: self.brightness,
            networks: networks.clone(),
            networks_title: t!("Сети Wi-Fi", "Wi-Fi networks", ja: "Wi-Fi ネットワーク", pt: "Redes Wi-Fi", zh: "WLAN 网络",
                tw: "Wi-Fi 網路", ko: "Wi-Fi 네트워크", cs: "Sítě Wi-Fi", es: "Redes Wi-Fi", de: "WLAN-Netzwerke", fr: "Réseaux Wi-Fi",
                tr: "Wi-Fi ağları").to_string(),
            connected_label: t!("Подключено", "Connected", ja: "接続済み", pt: "Conectado", zh: "已连接", tw: "已連線", ko: "연결됨",
                cs: "Připojeno", es: "Conectado", de: "Verbunden", fr: "Connecté", tr: "Bağlı").to_string(),
            settings_label: t!("Все параметры", "All settings", ja: "すべての設定", pt: "Todas as configurações", zh: "所有设置",
                tw: "所有設定", ko: "모든 설정", cs: "Všechna nastavení", es: "Toda la configuración", de: "Alle Einstellungen",
                fr: "Tous les paramètres", tr: "Tüm ayarlar").to_string(),
        }
    }

    /// The value a dragged slider takes at `x`, applied at once.
    fn drag_to(&mut self, x: f32, app: &mut App) {
        let Some(action) = self.drag else { return };
        let Some((b, _)) = self.scene.hits.iter().find(|(_, a)| *a == action).copied() else { return };
        let knob = (7.0 * app.scale).round();
        let v = crate::quick::slider_value(Bounds { x: b.x + knob, w: b.w - 2.0 * knob, ..b }, x);
        match action {
            Action::VolumeSlider => {
                app.sampler.devices().set_volume(v);
                self.volume = Some((v, v == 0));
                app.status_changed();
            }
            Action::BrightnessSlider => {
                if self.brightness != Some(v) {
                    crate::radio::set_brightness(v);
                    self.brightness = Some(v);
                }
            }
            _ => return,
        }
        self.update(app);
    }

    /// Locks, sleeps, signs out, restarts or shuts down, and closes the flyout.
    fn power(&mut self, p: flyout::Power) {
        use winrust_common::power::Action as Do;
        self.closing = true;
        let what = match p {
            flyout::Power::Lock => {
                // SAFETY: plain call.
                let _ = unsafe { windows::Win32::System::Shutdown::LockWorkStation() };
                return;
            }
            flyout::Power::Sleep => Do::Sleep,
            flyout::Power::SignOut => Do::SignOut,
            flyout::Power::Restart => Do::Restart,
            flyout::Power::ShutDown => Do::ShutDown,
        };
        if what != Do::Sleep {
            // The session ends: the taskbar back first, while Explorer still runs to take it.
            crate::desk::stop();
            crate::shell::sys::restore();
        }
        // Sleep returns only after the PC wakes up: off the UI thread.
        let _ = std::thread::Builder::new().name("power".into()).spawn(move || {
            if let Err(e) = what.run() {
                eprintln!("veloce: {what:?} failed: {e}");
            }
        });
    }

    /// Opens a page of Settings and closes the flyout.
    fn open_settings(&mut self, page: &'static str) {
        let _ = std::thread::Builder::new().name("settings".into()).spawn(move || {
            // SAFETY: this thread's own apartment, for ShellExecute.
            let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
            shell_open(page)
        });
        self.closing = true;
    }

    fn act(&mut self, action: Action, app: &mut App) {
        let now = local_time();
        self.month = match action {
            Action::PrevMonth => calendar::add_months(self.month.0, self.month.1, -1),
            Action::NextMonth => calendar::add_months(self.month.0, self.month.1, 1),
            Action::ThisMonth => (i32::from(now.wYear), u32::from(now.wMonth)),
            Action::Launch(i) => return self.launch(i, app),
            Action::ToggleGrid => {
                if self.leave_acts(app) {
                    return;
                }
                self.grid = !self.grid;
                self.search();
                self.update(app);
                return;
            }
            Action::TrayIcon(i) => return self.tray_click(i, true, app),
            Action::Tile(t) => {
                crate::radio::set_tile(t, !crate::radio::tile(t).unwrap_or(false));
                self.month
            }
            Action::Mute => {
                app.sampler.devices().toggle_mute();
                self.read_levels(app);
                app.status_changed();
                self.month
            }
            Action::Network(i) => {
                let Some(n) = self.quick_view().networks.get(i).cloned() else { return };
                if !n.connected && !crate::radio::connect(&n) {
                    // No saved profile: Settings asks for the password.
                    self.open_settings("ms-settings:network-wifi");
                }
                return;
            }
            Action::AllSettings => return self.open_settings("ms-settings:"),
            Action::NetworkStatus => return self.open_settings("ms-settings:network-status"),
            Action::Note(i) => {
                if let Some(n) = notes_view().notes.and_then(|v| v.into_iter().nth(i)) {
                    crate::notif::open(n);
                }
                return;
            }
            Action::DismissNote(i) => {
                if let Some(n) = notes_view().notes.and_then(|v| v.into_iter().nth(i)) {
                    crate::notif::dismiss(n.id);
                }
                self.month
            }
            Action::ClearNotes => {
                crate::notif::clear();
                self.month
            }
            Action::NotesAccess => return self.open_settings("ms-settings:privacy-notifications"),
            Action::Power(p) => {
                if p.needs_confirm() && self.armed.map(|(a, _)| a) != Some(p) {
                    self.armed = Some((p, crate::win::now_ms()));
                    self.update(app);
                    return;
                }
                return self.power(p);
            }
            Action::Clip(i) => return self.paste_clips(Some(i), app),
            Action::PasteClips => return self.paste_clips(None, app),
            Action::TickClip(i) => {
                crate::clips::sys::with(|c| c.toggle_tick(i));
                self.selected = i;
                self.month
            }
            Action::PinClip(i) => {
                crate::clips::sys::with(|c| c.toggle_pin(i));
                self.month
            }
            Action::RemoveClip(i) => {
                crate::clips::sys::with(|c| c.remove(i));
                self.month
            }
            Action::ClearClips => {
                crate::clips::sys::with(crate::clips::Clips::clear);
                self.selected = 0;
                self.month
            }
            Action::VolumeSlider | Action::BrightnessSlider => return,
        };
        self.update(app);
    }

    /// Pastes clip `one`, or the ticked clips together, into the window that was in front when the history opened.
    fn paste_clips(&mut self, one: Option<usize>, app: &mut App) {
        let text = crate::clips::sys::with(|c| match one {
            Some(i) => c.list.get(i).map(|x| x.text.clone()),
            None => c.joined(),
        });
        let Some(text) = text else { return };
        crate::clips::sys::with(|c| c.ticked.clear());
        self.closing = true;
        // pasted by the host once this flyout is gone, so the focus can go back to the target
        crate::clips::sys::paste_later(app.host(), text);
    }

    /// The history's keys: Up and Down choose, Space ticks, Enter pastes (the ticked ones, if any), Delete removes,
    /// P pins.
    fn clips_key(&mut self, key: u16, app: &mut App) {
        let (len, ticked) = crate::clips::sys::with(|c| (c.list.len(), !c.ticked.is_empty()));
        if len == 0 {
            return;
        }
        let i = self.selected.min(len - 1);
        if key == VK_UP.0 {
            self.selected = i.saturating_sub(1);
        } else if key == VK_DOWN.0 {
            self.selected = (i + 1).min(len - 1);
        } else if key == VK_SPACE.0 {
            return self.act(Action::TickClip(i), app);
        } else if key == VK_RETURN.0 {
            return self.paste_clips(if ticked { None } else { Some(i) }, app);
        } else if key == VK_DELETE.0 {
            crate::clips::sys::with(|c| c.remove(i));
            self.selected = i.min(len.saturating_sub(2));
        } else if key == u16::from(b'P') {
            return self.act(Action::PinClip(i), app);
        } else {
            return;
        }
        self.update(app);
    }

    fn set_hover(&mut self, hover: Option<Action>, app: &App) {
        if hover != self.hover {
            self.hover = hover;
            self.update(app);
            if self.kind == FlyoutKind::TrayOverflow {
                self.tray_tip(app);
            }
        }
    }

    /// A click on the overflow's tray icon `i`: to its app; the flyout closes (the app's menu or window takes over).
    fn tray_click(&mut self, i: usize, left: bool, app: &App) {
        crate::tip::schedule(app.host(), None);
        crate::traywin::click(app.tray_on_bar() + i, left);
        self.closing = true;
    }

    /// The launcher row `i`'s right-click menu: "Pin to dock" or "Unpin from dock".
    fn pin_menu(&mut self, i: usize, app: &mut App) {
        if self.acts.is_some() {
            return;
        }
        let Some(Row::App { row, .. }) = self.results.get(i) else { return };
        let Some(spec) = pin_spec(row) else { return };
        let pinned = app.config.dock.pinned.iter().any(|p| p.trim().eq_ignore_ascii_case(&spec));
        // SAFETY: a WinRust menu made, shown and destroyed here; our window proc draws its rows.
        let cmd = unsafe {
            use winrust_common::menu;
            let Ok(m) = CreatePopupMenu() else { return };
            let m = m.0;
            menu::item(m, 1, if pinned { "\u{E77A}" } else { "\u{E718}" }, crate::win::pin_label(pinned), false);
            menu::track(self.hwnd.0, m)
        };
        if cmd == 1 {
            app.set_pin(&spec, !pinned);
        }
    }

    /// The tooltip of the overflow icon under the pointer.
    fn tray_tip(&self, app: &App) {
        let tip = match self.hover {
            Some(Action::TrayIcon(i)) => {
                let index = app.tray_on_bar() + i;
                crate::traywin::hover(index);
                let text = crate::traywin::tip(index);
                let cell = self.scene.hits.iter().find(|(_, a)| *a == Action::TrayIcon(i)).map(|(b, _)| *b);
                let (x, y, _, _) = self.rect(app.scale);
                cell.filter(|_| !text.trim().is_empty()).map(|b| (text, Bounds { x: b.x + x as f32, y: b.y + y as f32, ..b }))
            }
            _ => None,
        };
        crate::tip::schedule(app.host(), tip);
    }

    /// Releases the GPU objects, then the window.
    pub fn close(mut self) {
        crate::tip::hide();
        self.renderer = None;
        // SAFETY: our own window; any message it sends meanwhile finds the app state busy and gets the default.
        let _ = unsafe { DestroyWindow(self.hwnd) };
    }
}

/// What a launcher row is pinned as: a Store app's id, a desktop app's exe path (a Start menu shortcut's target), or
/// the shortcut itself when it does not point at a program. None for what the dock cannot start (a Windows component).
fn pin_spec(row: &str) -> Option<String> {
    use winrust_common::apps;
    match apps::id_of(row) {
        Some(id) if id.contains('!') => Some(id.to_string()),
        Some(id) => apps::program_path(id).filter(|p| p.to_ascii_lowercase().ends_with(".exe")),
        None if row.to_ascii_lowercase().ends_with(".lnk") => {
            Some(shortcut_target(row).filter(|t| t.to_ascii_lowercase().ends_with(".exe")).unwrap_or_else(|| row.to_string()))
        }
        None => Some(row.to_string()),
    }
}

/// The file a shortcut points at.
fn shortcut_target(lnk: &str) -> Option<String> {
    use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance, IPersistFile, STGM_READ};
    use windows::Win32::UI::Shell::{IShellLinkW, ShellLink};
    use windows::core::{HSTRING, Interface};
    // SAFETY: COM on this STA thread; the buffer outlives the call.
    unsafe {
        let link: IShellLinkW = CoCreateInstance(&ShellLink, None, CLSCTX_INPROC_SERVER).ok()?;
        link.cast::<IPersistFile>().ok()?.Load(&HSTRING::from(lnk), STGM_READ).ok()?;
        let mut buf = [0u16; 260];
        link.GetPath(&mut buf, std::ptr::null_mut(), 0).ok()?;
        let n = buf.iter().position(|&c| c == 0).unwrap_or(buf.len());
        Some(String::from_utf16_lossy(&buf[..n])).filter(|s| !s.is_empty())
    }
}

/// What the clipboard history shows.
fn clips_view(selected: usize) -> crate::clips::ClipsView {
    let clips = crate::clips::sys::with(|c| c.clone());
    let n = clips.ticked.len();
    crate::clips::ClipsView {
        selected: selected.min(clips.list.len().saturating_sub(1)),
        clips,
        title: t!("Буфер обмена", "Clipboard", ja: "クリップボード", pt: "Área de transferência", zh: "剪贴板", tw: "剪貼簿",
            ko: "클립보드", cs: "Schránka", es: "Portapapeles", de: "Zwischenablage", fr: "Presse-papiers", tr: "Pano").to_string(),
        clear_label: t!("Очистить всё", "Clear all", ja: "すべてクリア", pt: "Limpar tudo", zh: "全部清除", tw: "全部清除",
            ko: "모두 지우기", cs: "Vymazat vše", es: "Borrar todo", de: "Alle löschen", fr: "Tout effacer", tr: "Tümünü temizle").to_string(),
        empty_label: t!("Пока ничего не скопировано", "Nothing copied yet", ja: "まだ何もコピーされていません",
            pt: "Nada copiado ainda", zh: "尚未复制任何内容", tw: "尚未複製任何內容", ko: "아직 복사한 항목이 없음",
            cs: "Zatím nic nezkopírováno", es: "Aún no se ha copiado nada", de: "Noch nichts kopiert",
            fr: "Rien n’a encore été copié", tr: "Henüz bir şey kopyalanmadı").to_string(),
        hint: t!("Enter вставляет, пробел отмечает несколько", "Enter pastes, Space ticks several",
            ja: "Enter で貼り付け、Space で複数選択", pt: "Enter cola, Espaço marca vários", zh: "Enter 粘贴，空格勾选多项",
            tw: "Enter 貼上，空白鍵勾選多項", ko: "Enter로 붙여넣기, Space로 여러 개 선택", cs: "Enter vloží, mezerník označí více",
            es: "Intro pega, Espacio marca varios", de: "Enter fügt ein, Leertaste markiert mehrere",
            fr: "Entrée colle, Espace en coche plusieurs", tr: "Enter yapıştırır, Boşluk birkaçını işaretler").to_string(),
        paste_label: tf!("Вставить вместе: {n}", "Paste {n} together", ja: "{n} 件をまとめて貼り付け", pt: "Colar {n} juntos",
            zh: "一起粘贴 {n} 项", tw: "一起貼上 {n} 項", ko: "{n}개 함께 붙여넣기", cs: "Vložit {n} najednou",
            es: "Pegar {n} juntos", de: "{n} zusammen einfügen", fr: "Coller {n} ensemble", tr: "{n} öğeyi birlikte yapıştır"),
    }
}

/// What the notifications flyout shows, from the last read.
fn notes_view() -> crate::notes::NotesView {
    let notes = match crate::notif::state() {
        crate::notif::Notes::Denied => None,
        crate::notif::Notes::Unread => Some(Vec::new()),
        crate::notif::Notes::Read(v) => Some(v),
    };
    let hidden = notes.as_ref().map_or(0, |v| crate::notes::hidden_count(v.len()));
    crate::notes::NotesView {
        notes,
        title: t!("Уведомления", "Notifications", ja: "通知", pt: "Notificações", zh: "通知", tw: "通知", ko: "알림",
            cs: "Oznámení", es: "Notificaciones", de: "Benachrichtigungen", fr: "Notifications", tr: "Bildirimler").to_string(),
        clear_label: t!("Очистить все", "Clear all", ja: "すべてクリア", pt: "Limpar tudo", zh: "全部清除", tw: "全部清除",
            ko: "모두 지우기", cs: "Vymazat vše", es: "Borrar todo", de: "Alle löschen", fr: "Tout effacer", tr: "Tümünü temizle").to_string(),
        empty_label: t!("Нет уведомлений", "No notifications", ja: "通知はありません", pt: "Nenhuma notificação", zh: "没有通知",
            tw: "沒有通知", ko: "알림 없음", cs: "Žádná oznámení", es: "No hay notificaciones", de: "Keine Benachrichtigungen",
            fr: "Aucune notification", tr: "Bildirim yok").to_string(),
        denied_label: t!("Разрешите доступ к уведомлениям в параметрах", "Allow notification access in Settings",
            ja: "設定で通知へのアクセスを許可してください", pt: "Permita o acesso às notificações nas Configurações",
            zh: "请在设置中允许访问通知", tw: "請在設定中允許存取通知", ko: "설정에서 알림 액세스를 허용하세요",
            cs: "Povolte přístup k oznámením v Nastavení", es: "Permite el acceso a las notificaciones en Configuración",
            de: "Benachrichtigungszugriff in den Einstellungen erlauben", fr: "Autorisez l’accès aux notifications dans Paramètres",
            tr: "Ayarlar'da bildirim erişimine izin verin").to_string(),
        more_label: tf!("и ещё {}", "and {} more", ja: "ほか {} 件", pt: "e mais {}", zh: "还有 {} 条", tw: "還有 {} 則", ko: "외 {}개",
            cs: "a {} další", es: "y {} más", de: "und {} weitere", fr: "et {} de plus", tr: "ve {} tane daha", hidden),
    }
}

/// Runs `f` on the open flyout if it is the window `hwnd`, with the rest of the app state alongside. Closes the
/// flyout afterwards when `f` asked for it.
fn with_flyout(hwnd: HWND, f: impl FnOnce(&mut Flyout, &mut App)) {
    with_app(|a| {
        let Some(mut fl) = a.flyout.take() else { return };
        if fl.hwnd == hwnd {
            f(&mut fl, a);
        }
        if fl.closing {
            fl.close();
        } else {
            a.flyout = Some(fl);
        }
    });
}

/// Starts a launcher row the way rust-search does: a Store app by its app id through the activation manager (the
/// shell's `shell:AppsFolder` address fails when Explorer is not the shell), a desktop app by the program its id
/// names, a Start Menu shortcut through the shell. Counts the launch, so Start, rust-search and the launcher rank
/// the app alike. Runs on a thread of its own.
/// Numbers of requests to WinRust's search, unique across launchers.
static NEXT_FILES_REQ: std::sync::atomic::AtomicU64 = std::sync::atomic::AtomicU64::new(1);

/// Opens a file of the launcher with its program, as a double-click would.
fn open_file(path: String) {
    // SAFETY: this thread's own apartment, for the shell call.
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    let ok = start(&path);
    if cfg!(debug_assertions) {
        eprintln!("veloce: open {path:?}: {}", if ok { "opened" } else { "FAILED" });
    }
}

pub(crate) fn launch_row(row: String) {
    let ok = launch(&row);
    if cfg!(debug_assertions) {
        eprintln!("veloce: start {row:?}: {}", if ok { "started" } else { "FAILED" });
    }
}

fn launch(row: &str) -> bool {
    use winrust_common::{apps, usage};
    let mut row = row.to_string();
    // A Store app's program in the WindowsApps folder (a pin made from its window): a normal user may not start that
    // file, only the app by its id.
    if apps::package_family(&row).is_some() {
        if let Some(id) = apps::store_id_for(&row, &apps::catalog()) {
            row = format!("{}{id}", apps::ROW_PREFIX);
        }
    }
    if let Some(name) = apps::usage_name(&row, apps::name_of) {
        usage::bump(&name);
    }
    // SAFETY: this thread's own apartment, for the shell calls below.
    let _ = unsafe { CoInitializeEx(None, COINIT_APARTMENTTHREADED) };
    if let Some(id) = apps::id_of(&row) {
        if apps::activate(id) {
            return true;
        }
        return start(&apps::program_path(id).unwrap_or_else(|| row.clone()));
    }
    start(&row)
}

/// Starts a program or opens a file. veloce running elevated (started from an admin console) asks Explorer to do it,
/// as a double-click on the desktop would: the program then runs as the signed-in user, a child of Explorer. Programs
/// started with a token borrowed from the session (what `launch::program` does for an elevated caller) were created
/// and then ended at once on some PCs, before they showed a window.
fn start(target: &str) -> bool {
    crate::dockwin::expect_window(target);
    // SAFETY: plain query.
    let elevated = unsafe { windows::Win32::UI::Shell::IsUserAnAdmin() }.as_bool();
    if elevated {
        match via_explorer(target) {
            Ok(()) => {
                trace_route("through Explorer (veloce is elevated)");
                return true;
            }
            Err(e) => eprintln!("veloce: start through Explorer: {e}"),
        }
    } else if shell_open(target) {
        // Not elevated: the program gets veloce's own token, as from `start` in a console. launch::program would use
        // `runas /trustlevel:0x20000`, a restricted token that Edge and other programs quit on at once (Windows 11).
        trace_route("with ShellExecute (veloce is not elevated)");
        return true;
    }
    trace_route("with launch::program (fallback)");
    winrust_common::launch::program(target)
}

fn trace_route(how: &str) {
    if cfg!(debug_assertions) {
        eprintln!("veloce: started {how}");
    }
}

/// ShellExecute "open", in the program's own folder. True when the shell took it.
pub(crate) fn shell_open(target: &str) -> bool {
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows::core::{HSTRING, w};
    let target = target.trim().trim_matches('"');
    let path = std::path::Path::new(target);
    let dir = if path.is_file() { path.parent().map(|d| HSTRING::from(d.as_os_str())) } else { None };
    let file = HSTRING::from(target);
    // SAFETY: strings that outlive the call.
    let r = unsafe {
        match &dir {
            Some(d) => ShellExecuteW(None, w!("open"), &file, None, d, SW_SHOWNORMAL),
            None => ShellExecuteW(None, w!("open"), &file, None, None, SW_SHOWNORMAL),
        }
    };
    r.0 as isize > 32
}

/// IShellDispatch2::ShellExecute of the desktop window's own shell view: runs inside Explorer.
fn via_explorer(target: &str) -> windows::core::Result<()> {
    use windows::Win32::System::Com::{CLSCTX_LOCAL_SERVER, CoCreateInstance, IDispatch, IServiceProvider};
    use windows::Win32::System::Variant::VARIANT;
    use windows::Win32::UI::Shell::{
        IShellBrowser, IShellDispatch2, IShellFolderViewDual, IShellView, IShellWindows, SID_STopLevelBrowser, SVGIO_BACKGROUND, SWC_DESKTOP,
        SWFO_NEEDDISPATCH, ShellWindows,
    };
    use windows::core::{BSTR, Interface};
    let target = target.trim().trim_matches('"');
    // Start a program in its own folder, as Explorer does for a double-click.
    let path = std::path::Path::new(target);
    let dir = if path.is_file() { path.parent().map(|d| d.to_string_lossy().into_owned()).unwrap_or_default() } else { String::new() };
    // SAFETY: COM calls on this thread, which launch_row initialized.
    unsafe {
        let windows: IShellWindows = CoCreateInstance(&ShellWindows, None, CLSCTX_LOCAL_SERVER)?;
        let (loc, root) = (VARIANT::from(0i32), VARIANT::default()); // CSIDL_DESKTOP
        let mut hwnd = 0i32;
        let desktop: IDispatch = windows.FindWindowSW(&loc, &root, SWC_DESKTOP, &mut hwnd, SWFO_NEEDDISPATCH)?;
        let browser: IShellBrowser = desktop.cast::<IServiceProvider>()?.QueryService(&SID_STopLevelBrowser)?;
        let view: IShellView = browser.QueryActiveShellView()?;
        let folder_view: IShellFolderViewDual = view.GetItemObject(SVGIO_BACKGROUND)?;
        let shell: IShellDispatch2 = folder_view.Application()?.cast()?;
        let none = VARIANT::default();
        shell.ShellExecute(&BSTR::from(target), &none, &VARIANT::from(dir.as_str()), &none, &VARIANT::from(1i32)) // SW_SHOWNORMAL
    }
}

extern "system" fn wnd_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    // The pin menu's rows (WinRust's menu, drawn by its owner), before anything borrows the flyout.
    // SAFETY: the system's own WM_MEASUREITEM / WM_DRAWITEM to our window.
    if unsafe { winrust_common::menu::message(hwnd.0, msg, lp.0) } {
        return LRESULT(1);
    }
    match msg {
        WM_LBUTTONDOWN => {
            let (x, y) = client_point(lp);
            with_flyout(hwnd, |f, a| {
                if let Some(action @ (Action::VolumeSlider | Action::BrightnessSlider)) = f.scene.hit(x + 0.5, y + 0.5) {
                    f.drag = Some(action);
                    // SAFETY: our own window; the drag goes on outside it.
                    unsafe { SetCapture(hwnd) };
                    f.drag_to(x, a);
                }
            });
            return LRESULT(0);
        }
        WM_MOUSEMOVE => {
            let (x, y) = client_point(lp);
            let mut start = false;
            with_flyout(hwnd, |f, a| {
                if f.drag.is_some() {
                    f.drag_to(x, a);
                    return;
                }
                f.set_hover(f.scene.hit(x + 0.5, y + 0.5), a);
                start = !std::mem::replace(&mut f.tracking_leave, true);
            });
            if start {
                track_leave(hwnd);
            }
            return LRESULT(0);
        }
        WM_CAPTURECHANGED => {
            with_flyout(hwnd, |f, _| f.drag = None);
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
                if f.drag.take().is_some() {
                    // SAFETY: plain call.
                    let _ = unsafe { ReleaseCapture() };
                    return;
                }
                if let Some(action) = f.scene.hit(x + 0.5, y + 0.5) {
                    f.act(action, a);
                }
            });
            return LRESULT(0);
        }
        WM_RBUTTONUP => {
            let (x, y) = client_point(lp);
            with_flyout(hwnd, |f, a| {
                match f.scene.hit(x + 0.5, y + 0.5) {
                    Some(Action::TrayIcon(i)) => f.tray_click(i, false, a),
                    Some(Action::Launch(i)) => f.pin_menu(i, a),
                    _ => {}
                }
            });
            return LRESULT(0);
        }
        WM_MOUSEWHEEL => {
            let delta = ((wp.0 >> 16) & 0xFFFF) as u16 as i16;
            with_flyout(hwnd, |f, a| {
                if f.kind == FlyoutKind::Launcher && f.grid && delta != 0 {
                    f.scroll_grid(delta, a);
                }
                if f.kind == FlyoutKind::Calendar && delta != 0 {
                    f.act(if delta > 0 { Action::PrevMonth } else { Action::NextMonth }, a);
                }
                // The wheel anywhere on quick settings changes the volume, as on the volume pill.
                if f.kind == FlyoutKind::Quick && delta != 0 {
                    a.sampler.devices().wheel_volume(i32::from(delta));
                    f.read_levels(a);
                    a.status_changed();
                    f.update(a);
                }
            });
            return LRESULT(0);
        }
        crate::finder::sys::WM_APP_FILES => {
            with_flyout(hwnd, |f, a| f.files_ready(wp.0 as u64, a));
            return LRESULT(0);
        }
        WM_CHAR => {
            if let Some(c) = char::from_u32(wp.0 as u32) {
                with_flyout(hwnd, |f, a| f.edit_query(a, |q| launcher::type_char(q, c)));
            }
            return LRESULT(0);
        }
        WM_KEYDOWN => {
            let key = wp.0 as u16;
            // SAFETY: plain value out.
            let ctrl = unsafe { GetKeyState(i32::from(VK_CONTROL.0)) } < 0;
            let mut clips = false;
            with_flyout(hwnd, |f, _| clips = f.kind == FlyoutKind::Clips);
            if clips && key != VK_ESCAPE.0 {
                with_flyout(hwnd, |f, a| f.clips_key(key, a));
            } else if key == VK_ESCAPE.0 {
                // Esc in a row's actions goes back to the results; else it closes.
                let mut back = false;
                with_flyout(hwnd, |f, a| back = f.leave_acts(a));
                if !back {
                    with_app(|a| a.close_flyout(false));
                }
            } else if key == VK_TAB.0 {
                // SAFETY: plain value out.
                let shift = unsafe { GetKeyState(i32::from(VK_SHIFT.0)) } < 0;
                with_flyout(hwnd, |f, a| f.tab(shift, a));
            } else if key == VK_BACK.0 {
                with_flyout(hwnd, |f, a| {
                    if !f.leave_acts(a) {
                        f.edit_query(a, |q| launcher::backspace(q, ctrl));
                    }
                });
            } else if key == VK_UP.0 || key == VK_DOWN.0 {
                with_flyout(hwnd, |f, a| {
                    if f.kind == FlyoutKind::Launcher {
                        f.move_launcher(0, if key == VK_UP.0 { -1 } else { 1 }, a);
                    }
                });
            } else if key == VK_RETURN.0 {
                with_flyout(hwnd, |f, a| {
                    if f.kind == FlyoutKind::Launcher {
                        f.launch(f.selected, a);
                    }
                });
            } else if key == VK_LEFT.0 || key == VK_RIGHT.0 {
                with_flyout(hwnd, |f, a| {
                    if f.kind == FlyoutKind::Launcher && f.grid {
                        f.move_launcher(if key == VK_LEFT.0 { -1 } else { 1 }, 0, a);
                    }
                    if f.kind == FlyoutKind::Calendar {
                        f.act(if key == VK_LEFT.0 { Action::PrevMonth } else { Action::NextMonth }, a);
                    }
                });
            }
            return LRESULT(0);
        }
        winrust_common::fg::WM_FORCE => {
            // fg::force could not take the foreground from outside: ask for it from inside our own message loop.
            winrust_common::fg::take_foreground(hwnd.0);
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

/// A launcher row: an app (its name and search row), or a command.
#[derive(Clone, Debug)]
enum Row {
    App { name: String, row: String },
    Cmd(Command),
    /// A file from WinRust's search (step 3 of the command bar).
    File(String),
}

/// Whether the PC can sleep. Windows leaves Sleep out of its own power menu otherwise (a Hyper-V virtual machine, sleep
/// turned off by policy); there it would do nothing.
fn can_sleep() -> bool {
    #[cfg(windows)]
    {
        winrust_common::power::can_sleep()
    }
    #[cfg(not(windows))]
    {
        true
    }
}

fn power_labels() -> [&'static str; 5] {
    [
        t!("Блокировать", "Lock", ja: "ロック", pt: "Bloquear", zh: "锁定", tw: "鎖定", ko: "잠금", cs: "Zamknout",
            es: "Bloquear", de: "Sperren", fr: "Verrouiller", tr: "Kilitle"),
        t!("Сон", "Sleep", ja: "スリープ", pt: "Suspender", zh: "睡眠", tw: "睡眠", ko: "절전", cs: "Režim spánku",
            es: "Suspender", de: "Energie sparen", fr: "Veille", tr: "Uyku"),
        t!("Выйти", "Sign out", ja: "サインアウト", pt: "Sair", zh: "注销", tw: "登出", ko: "로그아웃", cs: "Odhlásit",
            es: "Cerrar sesión", de: "Abmelden", fr: "Se déconnecter", tr: "Oturumu kapat"),
        t!("Перезагрузка", "Restart", ja: "再起動", pt: "Reiniciar", zh: "重启", tw: "重新啟動", ko: "다시 시작",
            cs: "Restartovat", es: "Reiniciar", de: "Neu starten", fr: "Redémarrer", tr: "Yeniden başlat"),
        t!("Завершение работы", "Shut down", ja: "シャットダウン", pt: "Desligar", zh: "关机", tw: "關機", ko: "시스템 종료",
            cs: "Vypnout", es: "Apagar", de: "Herunterfahren", fr: "Arrêter", tr: "Kapat"),
    ]
}

fn confirm_label() -> &'static str {
    t!("Ещё раз", "Confirm", ja: "確認", pt: "Confirmar", zh: "确认", tw: "確認", ko: "확인", cs: "Potvrdit", es: "Confirmar",
        de: "Bestätigen", fr: "Confirmer", tr: "Onayla")
}

fn command_words() -> commands::Words {
    commands::Words {
        on: t!("вкл.", "on", ja: "オン", pt: "ligado", zh: "开", tw: "開", ko: "켬", cs: "zapnuto", es: "activado", de: "ein",
            fr: "activé", tr: "açık").to_string(),
        off: t!("выкл.", "off", ja: "オフ", pt: "desligado", zh: "关", tw: "關", ko: "끔", cs: "vypnuto", es: "desactivado",
            de: "aus", fr: "désactivé", tr: "kapalı").to_string(),
    }
}

/// The commands the launcher knows: veloce's actions, then Settings pages. English words always match; the names are
/// the user's language.
fn command_entries() -> Vec<Entry> {
    use crate::flyout::Power;
    use crate::quick::{AIRPLANE_GLYPH, BLUETOOTH_GLYPH, BRIGHTNESS_GLYPH, SETTINGS_GLYPH, Tile, WIFI_GLYPH};
    let e = |keys: &'static str, name: &str, glyph: char, kind: Kind| Entry { keys, name: name.to_string(), glyph, kind };
    let page = |keys: &'static str, name: &str, uri: &'static str| e(keys, name, SETTINGS_GLYPH, Kind::Settings(uri));
    let [lock, sleep, sign_out, restart, shut_down] = power_labels();
    vec![
        e("wifi wi-fi wireless wlan", "Wi-Fi", WIFI_GLYPH, Kind::Tile(Tile::Wifi)),
        e("bluetooth bt", "Bluetooth", BLUETOOTH_GLYPH, Kind::Tile(Tile::Bluetooth)),
        e("airplane flight mode", t!("Режим «в самолёте»", "Airplane mode", ja: "機内モード", pt: "Modo avião", zh: "飞行模式",
            tw: "飛航模式", ko: "비행기 모드", cs: "Režim letadlo", es: "Modo avión", de: "Flugzeugmodus", fr: "Mode Avion",
            tr: "Uçak modu"), AIRPLANE_GLYPH, Kind::Tile(Tile::Airplane)),
        e("volume vol sound", t!("Громкость", "Volume", ja: "音量", pt: "Volume", zh: "音量", tw: "音量", ko: "볼륨", cs: "Hlasitost",
            es: "Volumen", de: "Lautstärke", fr: "Volume", tr: "Ses düzeyi"), '\u{E767}', Kind::Volume),
        e("mute unmute silence", t!("Выключить звук", "Mute", ja: "ミュート", pt: "Silenciar", zh: "静音", tw: "靜音", ko: "음소거",
            cs: "Ztlumit", es: "Silenciar", de: "Stummschalten", fr: "Couper le son", tr: "Sesi kapat"), '\u{E74F}', Kind::Mute),
        e("clipboard clip paste history", t!("Буфер обмена", "Clipboard", ja: "クリップボード", pt: "Área de transferência",
            zh: "剪贴板", tw: "剪貼簿", ko: "클립보드", cs: "Schránka", es: "Portapapeles", de: "Zwischenablage",
            fr: "Presse-papiers", tr: "Pano"), '\u{E77F}', Kind::Clips),
        e("brightness bright screen", t!("Яркость", "Brightness", ja: "明るさ", pt: "Brilho", zh: "亮度", tw: "亮度", ko: "밝기",
            cs: "Jas", es: "Brillo", de: "Helligkeit", fr: "Luminosité", tr: "Parlaklık"), BRIGHTNESS_GLYPH, Kind::Brightness),
        e("lock", lock, '\u{E72E}', Kind::Power(Power::Lock)),
        e("sign out log off logout", sign_out, '\u{E748}', Kind::Power(Power::SignOut)),
        e("restart reboot", restart, '\u{E72C}', Kind::Power(Power::Restart)),
        e("shut down shutdown power off", shut_down, '\u{E7E8}', Kind::Power(Power::ShutDown)),
        page("settings all", t!("Все параметры", "All settings", ja: "すべての設定", pt: "Todas as configurações", zh: "所有设置",
            tw: "所有設定", ko: "모든 설정", cs: "Všechna nastavení", es: "Toda la configuración", de: "Alle Einstellungen",
            fr: "Tous les paramètres", tr: "Tüm ayarlar"), "ms-settings:"),
        page("display screen monitor resolution scale", t!("Экран", "Display", ja: "ディスプレイ", pt: "Tela", zh: "屏幕",
            tw: "螢幕", ko: "디스플레이", cs: "Obrazovka", es: "Pantalla", de: "Bildschirm", fr: "Écran", tr: "Ekran"), "ms-settings:display"),
        page("sound audio speakers microphone", t!("Звук", "Sound", ja: "サウンド", pt: "Som", zh: "声音", tw: "音效", ko: "소리",
            cs: "Zvuk", es: "Sonido", de: "Sound", fr: "Son", tr: "Ses"), "ms-settings:sound"),
        page("network internet wifi ethernet", t!("Сеть и Интернет", "Network & internet", ja: "ネットワークとインターネット",
            pt: "Rede e Internet", zh: "网络和 Internet", tw: "網路和網際網路", ko: "네트워크 및 인터넷", cs: "Síť a internet",
            es: "Red e Internet", de: "Netzwerk und Internet", fr: "Réseau et Internet", tr: "Ağ ve internet"), "ms-settings:network-status"),
        page("bluetooth devices printers mouse", t!("Bluetooth и устройства", "Bluetooth & devices", ja: "Bluetooth とデバイス",
            pt: "Bluetooth e dispositivos", zh: "蓝牙和其他设备", tw: "藍牙與裝置", ko: "Bluetooth 및 장치", cs: "Bluetooth a zařízení",
            es: "Bluetooth y dispositivos", de: "Bluetooth und Geräte", fr: "Bluetooth et appareils", tr: "Bluetooth ve cihazlar"),
            "ms-settings:bluetooth"),
        page("notifications focus", t!("Уведомления", "Notifications", ja: "通知", pt: "Notificações", zh: "通知", tw: "通知",
            ko: "알림", cs: "Oznámení", es: "Notificaciones", de: "Benachrichtigungen", fr: "Notifications", tr: "Bildirimler"),
            "ms-settings:notifications"),
        page("power battery energy", t!("Питание и батарея", "Power & battery", ja: "電源とバッテリー", pt: "Energia e bateria",
            zh: "电源和电池", tw: "電源與電池", ko: "전원 및 배터리", cs: "Napájení a baterie", es: "Inicio/apagado y batería",
            de: "Netzbetrieb und Akku", fr: "Alimentation et batterie", tr: "Güç ve pil"), "ms-settings:powersleep"),
        page("personalization background wallpaper colors theme", t!("Персонализация", "Personalization", ja: "個人用設定",
            pt: "Personalização", zh: "个性化", tw: "個人化", ko: "개인 설정", cs: "Přizpůsobení", es: "Personalización",
            de: "Personalisierung", fr: "Personnalisation", tr: "Kişiselleştirme"), "ms-settings:personalization"),
        page("apps installed uninstall programs", t!("Установленные приложения", "Installed apps", ja: "インストールされているアプリ",
            pt: "Aplicativos instalados", zh: "已安装的应用", tw: "已安裝的應用程式", ko: "설치된 앱", cs: "Nainstalované aplikace",
            es: "Aplicaciones instaladas", de: "Installierte Apps", fr: "Applications installées", tr: "Yüklü uygulamalar"),
            "ms-settings:appsfeatures"),
        page("default apps browser", t!("Приложения по умолчанию", "Default apps", ja: "既定のアプリ", pt: "Aplicativos padrão",
            zh: "默认应用", tw: "預設應用程式", ko: "기본 앱", cs: "Výchozí aplikace", es: "Aplicaciones predeterminadas",
            de: "Standard-Apps", fr: "Applications par défaut", tr: "Varsayılan uygulamalar"), "ms-settings:defaultapps"),
        page("update windows update", t!("Центр обновления Windows", "Windows Update", ja: "Windows Update", pt: "Windows Update",
            zh: "Windows 更新", tw: "Windows Update", ko: "Windows 업데이트", cs: "Windows Update", es: "Windows Update",
            de: "Windows Update", fr: "Windows Update", tr: "Windows Update"), "ms-settings:windowsupdate"),
        page("date time clock timezone", t!("Дата и время", "Date & time", ja: "日付と時刻", pt: "Data e hora", zh: "日期和时间",
            tw: "日期和時間", ko: "날짜 및 시간", cs: "Datum a čas", es: "Fecha y hora", de: "Datum und Uhrzeit", fr: "Date et heure",
            tr: "Tarih ve saat"), "ms-settings:dateandtime"),
        page("language region keyboard", t!("Язык и регион", "Language & region", ja: "言語と地域", pt: "Idioma e região",
            zh: "语言和区域", tw: "語言與地區", ko: "언어 및 지역", cs: "Jazyk a oblast", es: "Idioma y región", de: "Sprache und Region",
            fr: "Langue et région", tr: "Dil ve bölge"), "ms-settings:regionlanguage"),
        page("storage disk space cleanup", t!("Память", "Storage", ja: "記憶域", pt: "Armazenamento", zh: "存储", tw: "儲存體",
            ko: "저장소", cs: "Úložiště", es: "Almacenamiento", de: "Speicher", fr: "Stockage", tr: "Depolama"), "ms-settings:storagesense"),
    ]
    .into_iter()
    .chain(can_sleep().then(|| e("sleep suspend", sleep, '\u{E708}', Kind::Power(Power::Sleep))))
    .collect()
}

/// The dock's pins as launcher rows: (name, row to start). A Store app id becomes its Apps folder row.
fn pin_rows(pins: &[String]) -> Vec<(String, String)> {
    let program_files = std::env::var("ProgramFiles").unwrap_or_else(|_| r"C:\Program Files".into());
    let own_dir = crate::runcopy::sys::source_dir();
    let exists = |p: &str| std::path::Path::new(p).is_file();
    pins.iter()
        .filter_map(|p| crate::dock::resolve_pin(p, &program_files, own_dir.as_deref(), exists))
        .map(|r| {
            // An exe name ("msedge.exe") is made a full path, as the dock does: the shell finds no icon for a bare name,
            // and the launch goes through the same path.
            let row = if crate::dock::Pin::new(&r).is_app_id() {
                format!("{}{r}", winrust_common::apps::ROW_PREFIX)
            } else {
                crate::dockwin::icon_path(&r).unwrap_or_else(|| r.clone())
            };
            (r, row)
        })
        .collect()
}

/// The name a pin is listed under: a Store app's name from the app list, else its usual name (`launcher::pin_name`).
fn pin_display(spec: &str, list: &[winrust_common::apps::App]) -> String {
    let own = list.iter().find(|a| winrust_common::apps::id_of(&a.row) == Some(spec)).map(|a| a.name.as_str());
    launcher::pin_name(spec, own)
}

/// Puts `text` on the clipboard as Unicode text; `owner` is the window that opens it.
fn copy_text(owner: HWND, text: &str) -> bool {
    use windows::Win32::Foundation::{GlobalFree, HANDLE};
    use windows::Win32::System::DataExchange::{CloseClipboard, EmptyClipboard, OpenClipboard, SetClipboardData};
    use windows::Win32::System::Memory::{GMEM_MOVEABLE, GlobalAlloc, GlobalLock, GlobalUnlock};
    const CF_UNICODETEXT: u32 = 13;
    let wide: Vec<u16> = text.encode_utf16().chain([0]).collect();
    // SAFETY: the memory is ours until SetClipboardData takes it (then the clipboard frees it); it is freed here when
    // that fails. The clipboard is closed again on every path after it was opened.
    unsafe {
        let Ok(g) = GlobalAlloc(GMEM_MOVEABLE, wide.len() * 2) else { return false };
        let p = GlobalLock(g) as *mut u16;
        if p.is_null() {
            let _ = GlobalFree(Some(g));
            return false;
        }
        std::ptr::copy_nonoverlapping(wide.as_ptr(), p, wide.len());
        let _ = GlobalUnlock(g);
        if OpenClipboard(Some(owner)).is_err() {
            let _ = GlobalFree(Some(g));
            return false;
        }
        let _ = EmptyClipboard();
        let ok = SetClipboardData(CF_UNICODETEXT, Some(HANDLE(g.0))).is_ok();
        if !ok {
            let _ = GlobalFree(Some(g));
        }
        let _ = CloseClipboard();
        ok
    }
}

/// The text of a row's action, in the user's language.
fn act_label(a: crate::actions::Act) -> &'static str {
    use crate::actions::Act;
    match a {
        Act::Open => t!("Открыть", "Open", ja: "開く", pt: "Abrir", zh: "打开", tw: "開啟", ko: "열기", cs: "Otevřít", es: "Abrir",
            de: "Öffnen", fr: "Ouvrir", tr: "Aç"),
        Act::OpenWith => t!("Открыть с помощью…", "Open with…", ja: "プログラムから開く…", pt: "Abrir com…", zh: "打开方式…",
            tw: "開啟檔案…", ko: "연결 프로그램…", cs: "Otevřít v programu…", es: "Abrir con…", de: "Öffnen mit…", fr: "Ouvrir avec…",
            tr: "Birlikte aç…"),
        Act::RunAsAdmin => t!("Запуск от имени администратора", "Run as administrator", ja: "管理者として実行",
            pt: "Executar como administrador", zh: "以管理员身份运行", tw: "以系統管理員身分執行", ko: "관리자 권한으로 실행",
            cs: "Spustit jako správce", es: "Ejecutar como administrador", de: "Als Administrator ausführen",
            fr: "Exécuter en tant qu'administrateur", tr: "Yönetici olarak çalıştır"),
        Act::ShowInFolder => t!("Показать в папке", "Show in folder", ja: "フォルダーに表示", pt: "Mostrar na pasta", zh: "在文件夹中显示",
            tw: "在資料夾中顯示", ko: "폴더에서 보기", cs: "Zobrazit ve složce", es: "Mostrar en la carpeta", de: "Im Ordner anzeigen",
            fr: "Afficher dans le dossier", tr: "Klasörde göster"),
        Act::CopyPath => t!("Копировать путь", "Copy path", ja: "パスのコピー", pt: "Copiar caminho", zh: "复制路径", tw: "複製路徑",
            ko: "경로 복사", cs: "Kopírovat cestu", es: "Copiar ruta", de: "Pfad kopieren", fr: "Copier le chemin", tr: "Yolu kopyala"),
        Act::Pin | Act::Unpin => crate::win::pin_label(a == Act::Unpin),
    }
}

/// ShellExecute with a verb ("openas", "runas") on a file. True when the shell took it.
fn shell_verb(verb: &str, path: &str) -> bool {
    use windows::Win32::UI::Shell::ShellExecuteW;
    use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    use windows::core::HSTRING;
    // SAFETY: this thread's own apartment for the shell; strings that outlive the call.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let r = ShellExecuteW(None, &HSTRING::from(verb), &HSTRING::from(path), None, None, SW_SHOWNORMAL);
        r.0 as isize > 32
    }
}

/// Opens the folder a file is in with the file selected.
fn show_in_folder(path: &str) -> bool {
    use windows::Win32::UI::Shell::{ILCreateFromPathW, ILFree, SHOpenFolderAndSelectItems};
    use windows::core::HSTRING;
    // SAFETY: this thread's own apartment for the shell; the item id list is freed after the call.
    unsafe {
        let _ = CoInitializeEx(None, COINIT_APARTMENTTHREADED);
        let id = ILCreateFromPathW(&HSTRING::from(path));
        if id.is_null() {
            return false;
        }
        let ok = SHOpenFolderAndSelectItems(id, None, 0).is_ok();
        ILFree(Some(id));
        ok
    }
}
