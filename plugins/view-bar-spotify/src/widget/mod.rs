//! O widget de uma barra: estado, animacoes, desenho e mouse. As medidas sao em DIP (1 = um pixel a 100%).
use crate::{app::App, bars, design::*, gfx::*, media::{self, Do, Repeat}, settings, t, theme::Rgb};
use std::time::{Duration, Instant};
use windows::Win32::{Foundation::*, Graphics::Direct2D::ID2D1Bitmap, UI::WindowsAndMessaging::*};
use windows_numerics::Matrix3x2;
mod anim;
mod card;
mod menu;
use anim::slide;
pub use anim::Anim;
pub use card::Card;
pub use menu::{Act, Menu, SCENERIES, TITLES};

pub const WIDE: f64 = 220.0; // largura da janela; a pilula se ajusta ao titulo

#[derive(Clone, Copy, PartialEq)]
enum Level { Full, Compact, Disc } // tudo; capa e ondas; so a capa

/// Coisas marcadas para daqui a pouco; o numero descarta as que ficaram velhas.
#[derive(Clone, Copy, PartialEq)]
enum Later { Open(u32), Opened(u32), Wave(u32), Gone(u32), Left(u32), Card(u32), Toast(u32) }

#[derive(Clone, Copy, PartialEq, Debug)]
pub enum Hit { None, Body, Disc, Seek, Prev, Play, Next, Shuffle, Repeat }

pub struct Widget {
    pub index: usize, pub hwnd: HWND,
    surface: Option<Surface>, scale: f64, top: bool,
    x: i32, y: i32, w: i32, h: i32,
    pub shown: bool, visible: bool, expanded: bool, hover: bool, over: bool, controls: bool, dragging: bool,
    scene: u32, leave: u32, toasts: u32,
    later: Vec<(Instant, Later)>,
    small: f64, wide: f64, text_w: f64, level: Level, room: f64,
    offset: Option<i32>, group: Option<i32>, icons_end: i32, last_scan: Option<(i32, i32)>, steady: bool, exact: bool,
    fit: String, track: u32, next_tick: Instant, slide: Instant,
    title: Option<Text>, artist: Option<Text>, toast: Option<Text>, cover: Option<ID2D1Bitmap>,
    root: Anim, pill: Anim, info: Anim, cover_a: Anim, controls_a: Anim, eq: Anim, fill: Anim, line_h: Anim, line_a: Anim, texts: Anim, right: Anim, toast_a: Anim,
    pub hot: Hit, down: Option<(Hit, i32, i32)>,
}

impl Widget {
    pub fn new(index: usize, hwnd: HWND) -> Widget {
        let now = Instant::now();
        let a = Anim::at;
        Widget {
            index, hwnd, surface: None, scale: 1.0, top: false, x: 0, y: 0, w: 0, h: 0,
            shown: false, visible: false, expanded: false, hover: false, over: false, controls: false, dragging: false,
            scene: 0, leave: 0, toasts: 0, later: vec![], small: 30.0, wide: WIDE, text_w: 50.0, level: Level::Full, room: f64::MAX,
            offset: settings::offset(index), group: None, icons_end: i32::MIN, last_scan: None, steady: false, exact: false, fit: String::new(), track: u32::MAX, next_tick: now, slide: now,
            title: None, artist: None, toast: None, cover: None,
            root: a(0.0), pill: a(30.0), info: a(0.0), cover_a: a(0.0), controls_a: a(0.0), eq: a(1.0), fill: a(0.0), line_h: a(2.0), line_a: a(1.0), texts: a(1.0), right: a(1.0), toast_a: a(0.0),
            hot: Hit::None, down: None,
        }
    }

    fn anims(&self) -> [&Anim; 12] { [&self.root, &self.pill, &self.info, &self.cover_a, &self.controls_a, &self.eq, &self.fill, &self.line_h, &self.line_a, &self.texts, &self.right, &self.toast_a] }
    fn after(&mut self, ms: u64, l: Later) { self.later.push((Instant::now() + Duration::from_millis(ms), l)) }

    // ---------- o que esta tocando ----------

    pub fn on_media(&mut self, app: &mut App) {
        if !app.m.playing && !self.shown { return }
        if self.track != app.m.track { self.show_track(app) }
        if app.m.playing && !self.shown { self.appear(app) }
    }

    fn show_track(&mut self, app: &App) {
        self.track = app.m.track;
        self.cover = None;
        self.fit.clear();
        self.fit_width(app);
        if self.expanded { self.cover_a.go(if app.m.cover.is_some() { 1.0 } else { 0.0 }, 350, 0); self.wave() }
    }

    fn appear(&mut self, app: &mut App) {
        self.scene += 1;
        self.shown = true;
        self.scan(app, true);
        self.fit_width(app);
        self.place(app);
        self.root.go(1.0, 300, 0);
        self.after(900, Later::Open(self.scene));
        self.next_tick = Instant::now() + Duration::from_millis(500);
    }

    /// Mostra as ondas por um momento e depois os botoes.
    fn wave(&mut self) {
        if self.over { return self.show_controls(true) }
        self.scene += 1;
        self.show_controls(false);
        self.after(2200, Later::Wave(self.scene));
    }

    fn show_controls(&mut self, on: bool) {
        self.controls = on;
        let on = on && self.level == Level::Full; // no compacto ficam so as ondas
        self.controls_a.go(if on { 1.0 } else { 0.0 }, 300, 0);
        self.eq.go(if on { 0.0 } else { 1.0 }, 300, 0);
    }

    fn disappear(&mut self, app: &mut App) {
        self.scene += 1;
        (self.shown, self.expanded) = (false, false);
        app.close_card(self.index);
        self.info.go(0.0, 250, 0);
        self.cover_a.go(0.0, 350, 200);
        self.pill.go(self.small, 550, 0);
        self.root.go(0.0, 350, 650);
        self.after(1050, Later::Gone(self.scene));
    }

    /// Um quadro. Devolve em quantos milissegundos quer o proximo.
    pub fn frame(&mut self, app: &mut App) -> u32 {
        let now = Instant::now();
        let mut due = vec![];
        self.later.retain(|l| if l.0 <= now { due.push(l.1); false } else { true });
        for l in due { self.run(app, l) }
        if self.shown && now >= self.next_tick {
            self.next_tick = now + Duration::from_millis(500);
            self.tick(app);
        }
        if self.visible { self.draw(app) }
        let sliding = self.hover && self.level == Level::Full && [&self.title, &self.artist].iter().any(|t| t.as_ref().is_some_and(|t| t.width > self.text_w + 1.0));
        let pace = if self.visible && self.anims().iter().any(|a| a.moving()) { 15 }
            else if self.visible && (sliding || app.m.playing && (app.glass || !self.controls || self.level != Level::Full)) { 33 }
            else if self.shown { 500 } else { u32::MAX };
        self.later.iter().map(|l| l.0.saturating_duration_since(now).as_millis() as u32 + 1).fold(pace, u32::min)
    }

    fn run(&mut self, app: &mut App, l: Later) {
        match l {
            Later::Open(s) if s == self.scene => {
                self.pill.go(self.wide, 650, 0);
                self.info.go(1.0, 350, 300);
                self.after(450, Later::Opened(s));
            }
            Later::Opened(s) if s == self.scene => {
                self.expanded = true;
                self.cover_a.go(if app.m.cover.is_some() { 1.0 } else { 0.0 }, 350, 0);
                self.wave();
            }
            Later::Wave(s) if s == self.scene => self.show_controls(true),
            Later::Gone(s) if s == self.scene => self.place(app),
            Later::Left(n) if n == self.leave => { self.over = false; app.close_card(self.index); self.fit_width(app) }
            Later::Card(n) if n == self.leave && self.expanded && !self.dragging && !app.menu_open() && settings::preview() => app.open_card(self.index),
            Later::Toast(n) if n == self.toasts => {
                self.texts.go(if self.level == Level::Full { 1.0 } else { 0.0 }, 200, 0);
                self.right.go(1.0, 200, 0);
                self.toast_a.go(0.0, 200, 0);
            }
            _ => {}
        }
    }

    /// Duas vezes por segundo, so enquanto o widget aparece: lugar, espaco livre e hora de sumir.
    fn tick(&mut self, app: &mut App) {
        if !app.m.playing {
            let mut wait = settings::hide_after();
            if wait == 0 && app.m.id.is_none() { wait = 30 } // "nunca" vale enquanto o player esta aberto
            if wait > 0 && app.m.last_play.is_none_or(|p| p.elapsed().as_secs() > wait) { return self.disappear(app) }
        }
        // barra sem novidade: uma leitura por segundo; algo mudou: confere logo no passo seguinte
        if std::mem::take(&mut self.steady) {} else if self.allowed() && !app.hidden { self.scan(app, false) }
        self.fit_width(app);
        self.place(app);
    }

    // ---------- lugar na barra ----------

    /// Mede o espaco livre ate os icones. Com `topbar` novo usa as propriedades da janela sem BitBlt; no fallback,
    /// vale depois de duas leituras iguais, para um aviso passageiro nao contar.
    pub fn scan(&mut self, app: &App, now: bool) {
        if self.dragging || app.menu_open() { return }
        let Some(bar) = bars::get(self.index).filter(|b| b.whole) else { return };
        let s = bar.scale;
        if bar.exact && let Some(icons_end) = bar.icons_end {
            self.exact = true;
            self.icons_end = icons_end;
            self.group = Some(bar.tray);
            let anchor_x = (bar.tray - self.offset.unwrap_or((6.0 * s) as i32)).clamp(bar.rect.left, bar.rect.right);
            self.room = (anchor_x - icons_end) as f64 / s - 20.0;
            self.steady = true;
            return;
        }
        if std::mem::take(&mut self.exact) && self.index == 0 { self.group = None; }
        let right = self.x + self.w;
        let left = right - (self.pill.now().max(self.small) * s) as i32 - 1;
        let (vis, off) = (self.visible, self.offset);
        let anchor = |group: i32| if vis { right } else { group - off.unwrap_or((6.0 * s) as i32) };
        let Some(mut r) = bars::scan(&bar, if vis { (left, right + 1) } else { (0, 0) }, anchor) else { return };
        // o widget pode estar tapando os ultimos icones: se eles continuam ao lado, vale o fim que ja se conhecia
        if vis && self.icons_end > left && r.1 >= left - (40.0 * s) as i32 { r.1 = self.icons_end }
        let same = self.last_scan == Some(r);
        self.last_scan = Some(r);
        self.steady = same;
        if !now && !same { return }
        self.icons_end = r.1;
        if self.index > 0 { self.group = Some(r.0) }
        // 20 px de folga: o proximo icone que abrir aparece ali e o widget encolhe antes de cobri-lo
        self.room = (anchor(r.0) - r.1) as f64 / s - 20.0;
    }

    fn allowed(&self) -> bool {
        match settings::place() {
            settings::Where::Primary => self.index == 0,
            settings::Where::Others => self.index > 0 || bars::others().is_empty(), // sem outra barra, fica na principal
            settings::Where::All => true,
        }
    }

    pub fn place(&mut self, app: &mut App) {
        let bar = if self.shown && self.allowed() && !app.hidden { bars::get(self.index) } else { None };
        let show = if self.shown { bar.is_some_and(|b| b.usable) } else { self.visible && self.root.now() > 0.01 };
        if !show {
            app.close_card(self.index);
            if self.visible { unsafe { let _ = ShowWindow(self.hwnd, SW_HIDE); } }
            self.visible = false;
            if !self.shown { self.surface = None; self.cover = None } // escondido, nao guarda imagem
            return;
        }
        if let Some(bar) = bar {
            // a janela tem exatamente a altura da barra: nada consegue aparecer fora dela
            let s = bar.scale;
            if s != self.scale { self.cover = None; self.fit.clear() }
            (self.scale, self.top) = (s, bar.top);
            // No dock Oxid (barra curta e flutuante) o widget nao cabe dentro dela sem tapar icones: flutua por cima.
            let oxid = bars::oxid(&bar) && !bar.top;
            if oxid {
                self.h = (40.0 * s).round() as i32;
            } else {
                self.h = bar.rect.bottom - bar.rect.top;
            }
            (self.w, self.h) = ((WIDE * s) as i32, self.h);
            let small = (self.h as f64 / s - 6.0).clamp(18.0, 56.0); // 3 px livres em cima e embaixo, como os botoes da barra
            if small != self.small {
                self.small = small;
                self.cover = None;
                self.fit_width(app);
                self.pill = Anim::at(if self.expanded { self.wide } else { small });
            }
            if bar.exact {
                self.exact = true;
                self.group = Some(bar.tray);
            } else if std::mem::take(&mut self.exact) && self.index == 0 {
                self.group = None;
            }
            if !self.dragging {
                let max = (bar.rect.right - self.w).max(bar.rect.left);
                self.x = (self.group.unwrap_or(bar.tray) - self.offset.unwrap_or((6.0 * s) as i32) - self.w).clamp(bar.rect.left, max);
                if oxid {
                    self.y = bar.rect.top - self.h - (4.0 * s) as i32;
                } else {
                    self.y = bar.rect.top;
                }
            }
        }
        if self.surface.as_ref().is_none_or(|f| (f.w, f.h) != (self.w, self.h)) { self.surface = Surface::new(self.w, self.h).ok() }
        if !self.visible {
            self.visible = true;
            self.draw(app);
            unsafe { let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE); }
        }
        if let Some(bar) = bar { bars::keep_above(self.hwnd, bar.hwnd) }
    }

    /// Tamanho da pilula conforme o titulo, o modo compacto e o espaco livre na barra.
    pub fn fit_width(&mut self, app: &App) {
        // com o fundo 3D, ele aparece atraves da barra e parece um monte de icones: a medida do espaco nao vale.
        // la o player grande ja esta na tela, entao aqui fica o compacto, nunca so a capa
        let wall = self.index == 0 && Motion::load() != Motion::Off;
        let want_compact = (settings::compact() || wall) && !self.over;
        let key = format!("{}|{}|{}|{}|{}|{want_compact}|{wall}|{:.0}", app.m.track, self.small, app.glass, app.font, self.scale, self.room);
        if key == self.fit { return }
        self.fit = key;
        let g = &app.gfx;
        let end = if app.glass { 8.0 } else { 2.0 };
        let (rest, compact) = (self.small + 5.0 + 8.0 + 62.0 + end, self.small + 4.0 + 62.0 + end);
        let width = |s: &str, size, bold| g.text(s, &app.font, size, bold, None, 100.0, 1.0).map_or(0.0, |t| t.width);
        let mut want = width(&app.m.title, 11.5, true);
        if self.small >= 28.0 { want = want.max(width(&app.m.artist, 10.0, false)) }
        let mut text = (want + 1.0).clamp(50.0, WIDE - rest);
        if rest + text > self.room { text = (self.room - rest).max(50.0) } // primeiro encurta o texto
        self.level = if !want_compact && rest + text <= self.room { Level::Full } else if wall || compact <= self.room { Level::Compact } else { Level::Disc };
        self.text_w = text;
        self.title = g.text(&app.m.title, &app.font, 11.5, true, Some(13.0), text, 1.0);
        self.artist = g.text(&app.m.artist, &app.font, 10.0, false, Some(12.0), text, 1.0);
        self.wide = match self.level { Level::Full => rest + text, Level::Compact => compact, Level::Disc => self.small };
        let full = if self.level == Level::Full { 1.0 } else { 0.0 };
        self.texts.go(full, 200, 0);
        self.line_a.go(full, 200, 0);
        self.slide = Instant::now();
        if self.expanded { self.pill.go(self.wide, 300, 0); self.show_controls(self.controls) }
    }

    pub fn show_volume(&mut self, app: &App, v: Option<f32>) {
        self.toasts += 1;
        let full = self.level == Level::Full;
        let s = match v { None if full => t("No audio", "Sem áudio").into(), None => "–".into(), Some(v) => format!("{}{:.0}%", if full { "Volume " } else { "" }, v * 100.0) };
        self.toast = app.gfx.text(&s, &app.font, 11.5, true, None, 200.0, 1.0);
        self.texts.go(0.0, 80, 0);
        if !full { self.right.go(0.0, 80, 0) }
        self.toast_a.go(1.0, 80, 0);
        self.after(1300, Later::Toast(self.toasts));
    }

    pub fn restyle(&mut self, app: &App) { self.cover = None; self.fit.clear(); self.fit_width(app) }

    // ---------- desenho ----------

    fn draw(&mut self, app: &App) {
        let Some(surface) = &self.surface else { return };
        let (h, s, glass, th) = (self.small, self.scale, app.glass, &app.theme);
        let px = |v: f64| (v * s).round() / s;
        let pic = if glass { h - 7.0 } else { h - 6.0 };
        if self.cover.is_none() && let Some(c) = &app.m.cover { self.cover = app.gfx.bitmap(&c.small((pic * s).round() as usize)) }
        let (wide, y) = (px(self.pill.now()), px((self.h as f64 / s - h) / 2.0));
        let x = WIDE - wide;
        let round = if glass { h / 2.0 } else if th.square { 0.0 } else { 8.0 };
        let info = self.info.now();
        let _ = app.gfx.paint(surface, s, |g| g.clip(rc(x, y, wide, h), || {
            // quase transparente, so para o mouse contar em toda a pilula
            g.rect(rc(x, y, wide, h), 0.0, Rgb(0, 0, 0), 1.01 / 255.0);
            if glass { g.glass(rc(x, y, wide, h), round) } else { g.rect(rc(x, y, wide, h), round, th.hover, self.fill.now()) }

            let bottom = if h >= 28.0 { 3.0 } else { 2.0 } + if glass { 1.0 } else { 0.0 };
            let tx = x + h + 5.0;
            let two = h >= 28.0;
            let ty = px(y + (h - bottom - if two { 25.0 } else { 13.0 }) / 2.0);
            let ta = info * self.texts.now();
            for (text, top, line, color) in [(&self.title, ty, 13.0, th.text), (&self.artist, ty + 13.0, 12.0, th.dim)] {
                if line == 12.0 && !two { continue }
                let extra = text.as_ref().map_or(0.0, |t| t.width - self.text_w);
                let sliding = self.hover && extra > 1.0;
                let dx = if sliding { slide(self.slide.elapsed().as_secs_f64(), extra) } else { 0.0 };
                g.clip(rc(tx, top, self.text_w, line), || g.write(text, tx - dx, top, color, ta, sliding));
            }
            if let Some(t) = &self.toast { g.write(&self.toast, tx, px(y + (h - bottom - t.height()) / 2.0), th.text, info * self.toast_a.now(), false) }

            if self.level != Level::Disc {
                let end = if glass { 8.0 } else { 2.0 };
                let (rx, mid) = (x + self.wide - end - 62.0, y + (h - 2.0) / 2.0);
                let ra = info * self.right.now();
                let time = app.started.elapsed().as_secs_f64();
                if self.eq.now() > 0.0 {
                    for i in 0..11 {
                        let f = i as f64;
                        let wave = (time * (4.0 + (i % 4) as f64) + f * 1.7).sin().abs();
                        let bar = if app.m.playing { 2.0 + (h - 14.0) * (1.0 - (f - 5.0).abs() / 7.0) * wave } else { 2.0 };
                        g.rect(rc(rx + 31.0 - 24.2 + f * 4.4 + 1.2, mid - bar / 2.0, 2.0, bar), 0.0, app.accent, ra * self.eq.now() * if i % 3 == 1 { 1.0 } else { 0.7 });
                    }
                }
                for (i, hit) in [Hit::Prev, Hit::Play, Hit::Next].into_iter().enumerate() {
                    app.button(g, hit, self.hot == hit, rx + 1.0 + 20.0 * i as f64 + 10.0, mid, ra * self.controls_a.now());
                }
            }

            let (lh, lw) = (self.line_h.now(), self.wide - (h + 5.0) - if glass { h / 2.0 } else { 6.0 });
            let ly = y + h - if glass { 3.0 } else { 1.0 } - lh;
            let la = info * self.line_a.now();
            g.rect(rc(tx, ly, lw, lh), 0.0, th.text, la * 0.16);
            g.rect(rc(tx, ly, lw * app.m.part(), lh), 0.0, app.accent, la);

            if glass && let Some(r) = &app.ring {
                let c = pt(x + h / 2.0, y + h / 2.0);
                let turn = if app.m.playing { app.started.elapsed().as_secs_f32() * 60.0 % 360.0 } else { 0.0 };
                g.moved(Matrix3x2::rotation_around(turn, c), || g.picture(r, rc(x + 1.0, y + 1.0, h - 2.0, h - 2.0), 0.0, 1.0));
            }
            let ca = self.cover_a.now();
            app.logo(g, x + h / 2.0, y + h / 2.0, if glass { h * 0.5 } else { h * 0.62 }, 1.0 - ca);
            if let Some(b) = &self.cover {
                let c = px((h - pic) / 2.0);
                g.picture(b, rc(x + c, y + c, pic, pic), if glass { h } else if th.square { 0.0 } else { 4.0 }, ca);
            }
        }));
        surface.show(self.hwnd, self.x, self.y, self.root.now());
    }

    /// Lugar da pilula na tela, em pixels, para o cartao e o menu; true quando a barra fica no topo.
    pub fn pill_rect(&self) -> (RECT, f64, bool) {
        let s = self.scale;
        let (w, h) = ((self.pill.now() * s) as i32, (self.small * s) as i32);
        let top = self.y + (self.h - h) / 2;
        (RECT { left: self.x + self.w - w, top, right: self.x + self.w, bottom: top + h }, s, self.top)
    }

    // ---------- mouse ----------

    fn hit(&self, app: &App, x: i32, y: i32) -> Hit {
        let (x, y) = (x as f64 / self.scale - (WIDE - self.pill.now()), y as f64 / self.scale - (self.h as f64 / self.scale - self.small) / 2.0);
        let h = self.small;
        if x < 0.0 || y < -3.0 || y > h + 3.0 { return Hit::None }
        if self.level == Level::Full && self.expanded {
            if y >= h - if app.glass { 10.0 } else { 8.0 } && x >= h + 5.0 && x <= self.wide - if app.glass { h / 2.0 } else { 6.0 } { return Hit::Seek }
            let rx = self.wide - if app.glass { 8.0 } else { 2.0 } - 61.0;
            if self.controls && x >= rx && x < rx + 60.0 { return [Hit::Prev, Hit::Play, Hit::Next][((x - rx) / 20.0) as usize] }
        }
        if x < h { Hit::Disc } else { Hit::Body }
    }

    pub fn mouse_move(&mut self, app: &mut App, x: i32, y: i32) {
        if let Some((Hit::Body | Hit::Disc, dx, start)) = self.down {
            let to = self.x + x - dx;
            if !self.dragging && (to - start).abs() < 5 { return }
            self.dragging = true;
            app.close_card(self.index);
            self.x = to;
            return;
        }
        if !self.hover {
            self.hover = true;
            self.fill.go(1.0, 120, 0);
            self.slide = Instant::now();
            self.set_over(app, true);
        }
        let hit = self.hit(app, x, y);
        if hit != self.hot {
            self.line_h.go(if hit == Hit::Seek { 4.0 } else { 2.0 }, 120, 0);
            self.hot = hit;
        }
        unsafe { SetCursor(LoadCursorW(None, if matches!(hit, Hit::Seek | Hit::Disc) { IDC_HAND } else { IDC_ARROW }).ok()); }
    }

    pub fn mouse_leave(&mut self, app: &mut App) {
        if self.down.is_some() { return }
        self.hover = false;
        self.hot = Hit::None;
        self.fill.go(0.0, 180, 0);
        self.line_h.go(2.0, 150, 0);
        let on = app.card_hover();
        self.set_over(app, on);
    }

    /// Mouse no widget ou no cartao. A saida espera um pouco, para dar tempo de ir de um ao outro.
    pub fn set_over(&mut self, app: &mut App, on: bool) {
        self.leave += 1;
        if on == self.over && (!on || app.card_of(self.index)) { return }
        if !on { return self.after(350, Later::Left(self.leave)) }
        self.over = true;
        if !self.expanded { return }
        self.fit_width(app);
        self.show_controls(true);
        self.after(450, Later::Card(self.leave));
    }

    pub fn mouse_down(&mut self, app: &App, x: i32, y: i32) {
        let hit = self.hit(app, x, y);
        self.down = Some((hit, x, self.x));
        if hit == Hit::Seek {
            let lx = x as f64 / self.scale - (WIDE - self.pill.now()) - self.small - 5.0;
            media::send(Do::Seek(lx / (self.wide - self.small - 5.0 - if app.glass { self.small / 2.0 } else { 6.0 })));
        }
    }

    pub fn mouse_up(&mut self, app: &mut App, x: i32, y: i32) {
        let Some((hit, ..)) = self.down.take() else { return };
        if self.dragging {
            self.dragging = false;
            if let Some(b) = bars::get(self.index) { self.set_offset(Some(self.group.unwrap_or(b.tray) - self.x - self.w)) }
            return self.place(app);
        }
        if hit != self.hit(app, x, y) { return }
        match hit { Hit::Body | Hit::Disc => app.open_player(), _ => press(hit) }
    }

    pub fn set_offset(&mut self, v: Option<i32>) { self.offset = v; settings::set_offset(self.index, v) }
}

pub fn press(hit: Hit) {
    media::send(match hit { Hit::Prev => Do::Prev, Hit::Play => Do::Toggle, Hit::Next => Do::Next, Hit::Shuffle => Do::Shuffle, Hit::Repeat => Do::Repeat, _ => return });
}

/// Icones dos botoes: aceso = ligado; apagado = o player nao deixa agora.
impl App {
    pub fn button(&self, g: &Gfx, hit: Hit, hot: bool, x: f64, y: f64, a: f64) {
        if a <= 0.0 { return }
        let (m, i) = (&self.m, &self.icons);
        let (on, can) = match hit { Hit::Shuffle => (m.shuffle, m.can_shuffle), Hit::Repeat => (m.repeat != Repeat::Off, m.can_repeat), Hit::Prev => (false, m.can_prev), Hit::Next => (false, m.can_next), _ => (false, true) };
        let color = if on || hot && can { self.accent } else { self.theme.text };
        let a = a * if !can { 0.3 } else if on || hot { 1.0 } else { 0.75 };
        match hit {
            Hit::Prev => g.shape(&i.prev, x - 4.5, y - 4.5, 1.0, color, a, None),
            Hit::Next => g.shape(&i.next, x - 4.5, y - 4.5, 1.0, color, a, None),
            Hit::Play if m.playing => g.shape(&i.pause, x - 4.5, y - 5.5, 1.0, color, a, None),
            Hit::Play => g.shape(&i.play, x - 4.75, y - 5.5, 1.0, color, a, None),
            _ => {
                let t = if hit == Hit::Shuffle { &i.shuffle } else if m.repeat == Repeat::One { &i.once } else { &i.repeat };
                if let Some(s) = t { g.write(t, x - s.width / 2.0, y - s.height() / 2.0, color, a, true) }
            }
        }
    }

    /// Simbolo do player no lugar da capa, enquanto ela nao chega.
    pub fn logo(&self, g: &Gfx, x: f64, y: f64, size: f64, a: f64) {
        if a <= 0.0 { return }
        let (k, x, y) = (size / 20.0, x - size / 2.0, y - size / 2.0);
        if !self.m.spotify() { return g.shape(&self.icons.note, x, y, k, self.theme.text, a, None) }
        g.rect(rc(x, y, size, size), size, self.theme.text, a);
        for (p, w) in self.icons.logo.iter().zip([2.0, 1.7, 1.4]) { g.shape(p, x, y, k, self.theme.bg, a, Some(w)) }
    }
}
