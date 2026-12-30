use crate::{store, sys};
use native_windows_gui as nwg;
use std::{ptr::null, time::Instant};
use super::*;

impl App {
    /// Открывает своё окно ввода вместо диалога «Выполнить» проводника: тот живёт в отдельном
    /// COM-процессе explorer.exe и висит ещё десятки секунд после закрытия.
    pub fn open_run_dialog(&self) {
        self.search.set_visible(false);
        {
            let mut ui = self.ui.borrow_mut();
            ui.run = true;
            ui.tip = None;
        }
        self.run_input.set_text("");
        self.invalidate();
        self.place_run_input();
        self.run_input.set_focus();
    }

    pub fn close_run_dialog(&self) {
        if !self.ui.borrow().run {
            return;
        }
        self.ui.borrow_mut().run = false;
        self.run_input.set_visible(false);
        // фокус возвращаем окну: иначе он остаётся на скрытом поле ввода
        if let Some(h) = self.win.handle.hwnd() {
            unsafe { SetFocus(h) };
        }
        self.invalidate();
    }

    /// «Обзор…»: обычный диалог открытия файла, путь подставляется в поле ввода.
    pub(super) fn browse_file(&self) {
        let Some(path) = self.win.handle.hwnd().and_then(|h| sys::pick_file(h, &self.run_input.text())) else { return };
        // путь с пробелами — в кавычках, как это делает «Выполнить»
        let text = if path.contains(' ') { format!("\"{path}\"") } else { path };
        self.run_input.set_text(&text);
        self.run_input.set_focus();
    }

    pub fn run_command(&self) {
        if !self.ui.borrow().run {
            return;
        }
        let cmd = self.run_input.text();
        self.close_run_dialog();
        if cmd.trim().is_empty() {
            return;
        }
        if !sys::run_task(&cmd) {
            self.toast(&tf!("Не удалось запустить: {cmd}", "Could not start: {cmd}", ar: "تعذّر البدء: {cmd}", ja: "起動できませんでした: {cmd}", pt: "Não foi possível iniciar: {cmd}", zh: "无法启动：{cmd}", es: "No se pudo iniciar: {cmd}", tw: "無法啟動：{cmd}", uk: "Не вдалося запустити: {cmd}", fr: "Impossible de démarrer : {cmd}", de: "Start nicht möglich: {cmd}", tr: "Başlatılamadı: {cmd}", pl: "Nie udało się uruchomić: {cmd}"));
        }
    }

    /// Ставит поле ввода поверх нарисованной рамки (как `place_search` для панели поиска).
    pub fn place_run_input(&self) {
        let ui = self.ui.borrow();
        let Some(lay) = &ui.lay else { return };
        let show = ui.run;
        let s = self.scale;
        let r = lay.run_input;
        if self.run_rect.get() != r || self.run_input.visible() != show {
            self.run_rect.set(r);
            let lg = |v: i32| (v as f64 / s).round() as i32;
            if let Some(h) = self.run_input.handle.hwnd() {
                let pad = tok::control::TEXT_PAD;
                unsafe { SendMessageW(h, WM_SETFONT, self.fonts.borrow().get(Font::Ui) as usize, 0) };
                sys::place(h, s, (lg(r.l) + pad, lg(r.t) + tok::space::SMALL),
                    ((lg(r.w()) - 2 * pad).max(40), tok::FIELD_H - 2 * tok::space::SMALL));
                sys::cut_border(h);
            }
            self.run_input.set_visible(show);
        }
    }

    // ================= проверка попаданий =================

    pub fn refresh_system_theme(&self) {
        // Setting changes can arrive synchronously during another UI operation.
        let (Ok(data), Ok(ui)) = (self.data.try_borrow(), self.ui.try_borrow_mut()) else { return };
        let look_changed = winrust_common::style::refresh_windows_look();
        let current_style = winrust_common::style::style();
        let changed = look_changed || !ui.th.contrast && needs_theme_refresh(data.cfg.theme, ui.th.dark, ui.last_style, current_style, sys::system_dark);
        drop(ui);
        drop(data);
        if changed {
            self.apply_theme();
        }
    }

    pub fn apply_theme(&self) {
        let dark = {
            let d = self.data.borrow();
            match d.cfg.theme {
                0 => false,
                1 => true,
                _ => sys::system_dark(),
            }
        };
        let last_style = winrust_common::style::style();
        let th = crate::ui::current_theme(dark);
        {
            let mut ui = self.ui.borrow_mut();
            ui.th = th;
            ui.last_style = last_style;
        }
        if let Some(h) = self.win.handle.hwnd() {
            sys::set_titlebar(h, th);
        }
        unsafe {
            let old = self.edit_brush.replace(winapi::um::wingdi::CreateSolidBrush(th.field.c()) as isize);
            if old != 0 {
                winapi::um::wingdi::DeleteObject(old as _);
            }
        }
        // Replace the font and its glyph cache together. Keep the previous handles
        // alive until both native EDITs have selected the replacement.
        if self.fonts.borrow().face != winrust_common::style::ui_face() {
            let fonts = Fonts::new(self.scale);
            let handle = fonts.get(Font::Ui);
            let old = self.fonts.replace(fonts);
            for edit in [self.search.handle.hwnd(), self.run_input.handle.hwnd()].into_iter().flatten() {
                unsafe { SendMessageW(edit, WM_SETFONT, handle as usize, 0) };
            }
            drop(old);
        }
        set_menu_theme(th.dark);
        self.invalidate();
        for h in [self.search.handle.hwnd(), self.run_input.handle.hwnd()].into_iter().flatten() {
            unsafe { InvalidateRect(h, null(), 1) };
        }
    }

    /// Частота обновления из параметров — в таймер окна; «Приостановлено» просто останавливает его.
    #[allow(deprecated)]
    pub fn apply_speed(&self) {
        let speed = self.data.borrow().cfg.speed;
        self.timer.stop();
        if let Some(ms) = Self::speed_ms(speed) {
            self.data.borrow_mut().tick_ms = ms; // на паузе графики остаются в шаге последней частоты
            self.timer.set_interval(ms);
            self.timer.start();
        }
    }

    /// Период такта для частоты обновления; None — приостановлено.
    pub fn speed_ms(speed: u8) -> Option<u32> {
        match speed {
            0 => Some(500),
            2 => Some(4000),
            3 => None,
            _ => Some(1000),
        }
    }

    /// Keep the 100 ms timer tolerance at each speed, and the existing tray throttle.
    pub(super) fn refresh_floor_ms(speed: u8, hidden: bool) -> Option<u64> {
        Self::speed_ms(speed).map(|ms| if hidden { 4900 } else { u64::from(ms.saturating_sub(100)) })
    }

    pub fn save_settings(&self) {
        let ui = self.ui.borrow();
        let mut d = self.data.borrow_mut();
        d.cfg.view = NAV.iter().position(|n| n.0 == ui.page).unwrap_or(0);
        let (sc, sd) = ui.sort_of(Page::Processes);
        d.cfg.sort = sc;
        d.cfg.desc = sd;
        d.cfg.rules = d.rules.clone();
        let place = self.win.handle.hwnd().map(|h| sys::bounds(h, self.scale));
        if let Some((p, s)) = place.filter(|(p, s)| p.0 > -10000 && s.0 > 100) {
            d.cfg.pos = p;
            d.cfg.size = s;
        }
        store::save(&d.cfg);
    }

    pub fn show_window(&self) {
        self.refresh_system_theme();
        if self.hidden() {
            self.fresh_rows();
        }
        self.win.set_visible(true);
        if let Some(h) = self.win.handle.hwnd() {
            unsafe {
                if IsIconic(h) != 0 {
                    ShowWindow(h, SW_RESTORE); // only then: it would also shrink a maximized window
                }
                crate::single::ensure_on_screen(h);
                winrust_common::fg::force(h as _);
            }
        }
        // up to 5 s old from the tray: fresh numbers right away
        self.last_tick.set(Instant::now());
        self.tick();
    }

    /// The window is back from the taskbar: the rows are as old as the moment it was minimized (`ticked` leaves them alone
    /// while nothing shows), with programs that ended long ago. Now what is known, at once the fresh numbers.
    pub fn on_restored(&self) {
        self.fresh_rows();
        if Self::speed_ms(self.data.borrow().cfg.speed).is_some() {
            self.last_tick.set(Instant::now());
            self.tick();
        }
    }

    /// The list from the last reading, in its order of now: the one held for the pointer is over.
    fn fresh_rows(&self) {
        {
            let mut ui = self.ui.borrow_mut();
            ui.hold = None;
            ui.rows.clear();
        }
        self.rebuild();
    }

    /// Reads the startup list on a thread of its own: tasks, services and Store packages take a while, on a slow disk seconds.
    pub fn load_startup(&self) {
        let n = self.startup_asked.get().wrapping_add(1);
        self.startup_asked.set(n);
        let (tx, hwnd) = (self.startup_read.0.clone(), self.win.handle.hwnd().map_or(0, |h| h as usize));
        let started = std::thread::Builder::new().spawn(move || {
            let items = crate::startup::list();
            if sys::is_admin() {
                crate::startup::boot_log(); // the rows need it; read once, here rather than in the window
            }
            let _ = tx.send((n, items));
            unsafe { PostMessageW(hwnd as _, STARTUP_READ, 0, 0) };
        });
        if started.is_err() {
            self.startup_got.set(n);
        }
    }

    pub fn on_startup_read(&self) {
        while let Ok((n, items)) = self.startup_read.1.try_recv() {
            if n == self.startup_asked.get() { // an older one may not know yet what was just switched
                self.startup_got.set(n);
                self.data.borrow_mut().startup = Some(items);
            }
        }
        if self.ui.borrow().page == Page::Startup {
            self.rebuild();
            self.invalidate();
        }
    }

    pub fn quit(&self) {
        self.save_settings();
        if let Some(s) = self.data.borrow_mut().etw.take() {
            crate::net::stop(s);
        }
        if let Ok(mut meter) = self.tray_meter.try_borrow_mut() {
            meter.close(&self.tray);
        }
        nwg::stop_thread_dispatch();
    }
}


pub(super) fn follows_changed_theme(mode: u8, dark: bool, system_dark: impl FnOnce() -> bool) -> bool {
    mode == 2 && dark != system_dark()
}

pub(super) fn needs_theme_refresh(
    mode: u8,
    dark: bool,
    last_style: winrust_common::style::Style,
    current_style: winrust_common::style::Style,
    system_dark: impl FnOnce() -> bool,
) -> bool {
    if last_style != current_style {
        return true;
    }
    if current_style == winrust_common::style::Style::Win98 {
        return false;
    }
    follows_changed_theme(mode, dark, system_dark)
}
