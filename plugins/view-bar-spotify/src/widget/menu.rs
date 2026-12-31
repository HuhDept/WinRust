//! Menu do botao direito, nas cores da barra.
use crate::{app::{App, post_close}, backdrop, design::*, gfx::*, settings, t};
use windows::Win32::{Foundation::*, UI::WindowsAndMessaging::*};

/// Menu do botao direito, nas cores da barra.
#[derive(Clone, Copy, PartialEq)]
pub enum Act { Bar, Glass, Color, Preview, Compact, Others, Keys, Hide(u64), On(settings::Where), Motion(Motion), Scenery(Scenery), Title(TitleFx), Clip(bool), Custom, Reset, Quit, Credits }

pub struct Row { text: String, act: Option<Act>, sub: Vec<(String, Act, bool)>, on: bool, line: bool, dim: bool, off: bool }

pub struct Pane { pub hwnd: HWND, rows: Vec<Row>, surface: Option<Surface>, pos: (i32, i32), size: (f64, f64), hot: Option<usize>, pub parent: Option<usize> }

pub struct Menu { pub root: Pane, pub sub: Pane, pub owner: Option<usize>, scale: f64, armed: bool }

fn row(en: &str, pt: &str, act: Act, on: bool) -> Row { Row { text: t(en, pt).into(), act: Some(act), sub: vec![], on, line: false, dim: false, off: false } }
fn line() -> Row { Row { text: String::new(), act: None, sub: vec![], on: false, line: true, dim: false, off: false } }
fn group(en: &str, pt: &str, sub: Vec<(&str, &str, Act, bool)>) -> Row { Row { text: t(en, pt).into(), act: None, sub: sub.into_iter().map(|(e, p, a, o)| (t(e, p).into(), a, o)).collect(), on: false, line: false, dim: false, off: false } }

pub const SCENERIES: [(&str, &str, Scenery); 4] = [("Scenery", "Paisagem", Scenery::Land), ("Picture…", "Imagem…", Scenery::Image), ("Album art", "Capa", Scenery::Cover), ("Original", "Original", Scenery::Original)];
pub const TITLES: [(&str, &str, TitleFx); 5] = [("Off", "Desligado", TitleFx::Off), ("Neon", "Neon", TitleFx::Neon), ("Flame", "Chama", TitleFx::Flame), ("Glossy", "Cromado", TitleFx::Chrome), ("Change every track", "Trocar a cada música", TitleFx::Every)];

fn rows() -> Vec<Row> {
    use settings as s;
    let (h, p, m) = (s::hide_after(), s::place(), Motion::load());
    let (back, fx, clip, off) = (Scenery::load(), TitleFx::load(), flag("clipe"), m == Motion::Off);
    vec![
        row("Style: match the bar", "Estilo: padrão da barra", Act::Bar, !s::glass()),
        row("Style: Glass", "Estilo: Glass", Act::Glass, s::glass()),
        line(),
        row("Use album color", "Usar a cor da capa", Act::Color, s::cover_color()),
        row("Preview on hover", "Prévia ao passar o mouse", Act::Preview, s::preview()),
        row("Compact mode", "Modo compacto", Act::Compact, s::compact()),
        row("Other players", "Outros players", Act::Others, s::others()),
        row("Keyboard shortcuts", "Atalhos de teclado", Act::Keys, s::hotkeys()),
        group("Hide when idle for", "Sumir sem tocar após", vec![("10 seconds", "10 segundos", Act::Hide(10), h == 10), ("30 seconds", "30 segundos", Act::Hide(30), h == 30), ("1 minute", "1 minuto", Act::Hide(60), h == 60), ("Never", "Nunca", Act::Hide(0), h == 0)]),
        group("Show on", "Mostrar em", vec![("All monitors", "Todos os monitores", Act::On(s::Where::All), p == s::Where::All), ("Primary only", "Só no principal", Act::On(s::Where::Primary), p == s::Where::Primary), ("Others only", "Só nos outros", Act::On(s::Where::Others), p == s::Where::Others)]),
        line(),
        Row { off: backdrop::desktop().is_none(), ..group("3D backdrop", "Fundo 3D", vec![("Off", "Desligado", Act::Motion(Motion::Off), m == Motion::Off), ("Calm", "Calmo", Act::Motion(Motion::Calm), m == Motion::Calm), ("Strong", "Forte", Act::Motion(Motion::Strong), m == Motion::Strong), ("Still", "Parado", Act::Motion(Motion::Still), m == Motion::Still)]) },
        Row { off, ..group("Background", "Papel de parede", SCENERIES.iter().map(|(e, p, v)| (*e, *p, Act::Scenery(*v), *v == back)).collect()) },
        Row { off, ..group("Title effect", "Efeito do título", TITLES.iter().map(|(e, p, v)| (*e, *p, Act::Title(*v), *v == fx)).collect()) },
        Row { off, ..group("Music video", "Clipe da música", vec![("Show", "Mostrar", Act::Clip(true), clip), ("Off", "Desligado", Act::Clip(false), !clip)]) },
        row("Customize…", "Personalizar…", Act::Custom, false),
        line(),
        row("Reset position", "Voltar à posição padrão", Act::Reset, false),
        row("Close widget", "Fechar o widget", Act::Quit, false),
        line(),
        Row { dim: true, ..row("View Bar Spotify · by jefimdev", "View Bar Spotify · por jefimdev", Act::Credits, false) },
    ]
}

impl Pane {
    fn new(hwnd: HWND) -> Pane { Pane { hwnd, rows: vec![], surface: None, pos: (0, 0), size: (0.0, 0.0), hot: None, parent: None } }
    fn fill(&mut self, app: &App, rows: Vec<Row>) {
        let wide = rows.iter().filter(|r| !r.line).filter_map(|r| app.gfx.text(&r.text, &app.font, 12.0, false, None, 500.0, 1.0).map(|t| t.width + if r.sub.is_empty() { 0.0 } else { 16.0 })).fold(0.0, f64::max);
        self.size = (wide + 38.0 + 10.0, rows.iter().map(|r| if r.line { 9.0 } else { 28.0 }).sum::<f64>() + 10.0);
        (self.rows, self.hot) = (rows, None);
    }
    fn show(&mut self, app: &App, s: f64, x: i32, y: i32) {
        self.pos = (x, y);
        self.surface = Surface::new((self.size.0 * s).ceil() as i32, (self.size.1 * s).ceil() as i32).ok();
        self.draw(app, s);
        unsafe { let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW); }
    }
    fn hide(&mut self) { unsafe { let _ = ShowWindow(self.hwnd, SW_HIDE); } self.surface = None; self.parent = None }
    fn draw(&self, app: &App, s: f64) {
        let Some(surface) = &self.surface else { return };
        let th = &app.theme;
        let _ = app.gfx.paint(surface, s, |g| {
            let all = rc(0.0, 0.0, self.size.0, self.size.1);
            g.rect(all, 0.0, th.bg, 1.0);
            g.border(all, 0.0, th.line, 1.0);
            let (mut y, w) = (5.0, self.size.0 - 10.0);
            for (i, r) in self.rows.iter().enumerate() {
                if r.line { g.rect(rc(9.0, y + 4.0, w - 8.0, 1.0), 0.0, th.line, 1.0); y += 9.0; continue }
                if self.hot == Some(i) || self.parent == Some(i) { g.rect(rc(5.0, y, w, 28.0), 0.0, th.hover, 1.0) }
                if r.on { g.rect(rc(13.0, y + 11.0, 6.0, 6.0), 3.0, app.accent, 1.0) }
                let text = g.text(&r.text, &app.font, 12.0, false, None, 500.0, 1.0);
                g.write(&text, 27.0, y + 14.0 - text.as_ref().map_or(16.0, |t| t.height()) / 2.0, th.text, if r.off { 0.4 } else if r.dim { 0.7 } else { 1.0 }, false);
                if !r.sub.is_empty() { g.shape(&app.icons.arrow, 5.0 + w - 19.5, y + 10.5, 1.0, th.dim, 1.0, Some(1.2)) }
                y += 28.0;
            }
        });
        surface.show(self.hwnd, self.pos.0, self.pos.1, 1.0);
    }
    fn at(&self, y: f64) -> Option<usize> {
        let mut top = 5.0;
        for (i, r) in self.rows.iter().enumerate() {
            let h = if r.line { 9.0 } else { 28.0 };
            if y >= top && y < top + h { return (!r.line && !r.off).then_some(i) }
            top += h;
        }
        None
    }
    fn top(&self, n: usize) -> f64 { 5.0 + self.rows[..n].iter().map(|r| if r.line { 9.0 } else { 28.0 }).sum::<f64>() }
}

impl Menu {
    pub fn new(a: HWND, b: HWND) -> Menu { Menu { root: Pane::new(a), sub: Pane::new(b), owner: None, scale: 1.0, armed: false } }

    pub fn open(&mut self, app: &App, w: usize, (pill, s, top): (RECT, f64, bool), screen: RECT) {
        (self.owner, self.scale) = (Some(w), s);
        self.root.fill(app, rows());
        let (mw, mh) = ((self.root.size.0 * s) as i32, (self.root.size.1 * s) as i32);
        let y = if top { pill.bottom } else { pill.top - mh };
        self.root.show(app, s, pill.left.min(screen.right - mw).max(screen.left), y.max(screen.top));
        unsafe { let _ = SetForegroundWindow(self.root.hwnd); } // para o menu fechar ao clicar fora
    }
    pub fn close(&mut self) { if self.owner.take().is_some() { self.sub.hide(); self.root.hide() } }

    fn open_sub(&mut self, app: &App, i: usize, screen: RECT) {
        if self.root.parent == Some(i) { return }
        self.sub.hide();
        self.root.parent = None;
        if self.root.rows[i].sub.is_empty() { return }
        self.root.parent = Some(i);
        let list = self.root.rows[i].sub.iter().map(|(n, a, on)| Row { text: n.clone(), act: Some(*a), sub: vec![], on: *on, line: false, dim: false, off: false }).collect();
        self.sub.fill(app, list);
        let s = self.scale;
        let (w, h) = ((self.sub.size.0 * s) as i32, (self.sub.size.1 * s) as i32);
        let mut x = self.root.pos.0 + ((self.root.size.0 - 3.0) * s) as i32;
        if x + w > screen.right { x = self.root.pos.0 - w + (3.0 * s) as i32 }
        let y = (self.root.pos.1 + ((self.root.top(i) - 5.0) * s) as i32).min(screen.bottom - h);
        self.sub.show(app, s, x, y);
    }

    pub fn mouse_move(&mut self, app: &App, sub: bool, y: i32, screen: RECT) {
        let i = (if sub { &self.sub } else { &self.root }).at(y as f64 / self.scale);
        self.set_hot(app, sub, i, screen);
    }
    fn set_hot(&mut self, app: &App, sub: bool, i: Option<usize>, screen: RECT) {
        let s = self.scale;
        let p = if sub { &mut self.sub } else { &mut self.root };
        if p.hot == i { return }
        p.hot = i;
        if let (false, Some(i)) = (sub, i) { self.open_sub(app, i, screen) }
        (if sub { &self.sub } else { &self.root }).draw(app, s);
    }
    pub fn mouse_down(&mut self) { self.armed = true }
    pub fn click(&mut self, sub: bool, y: i32) -> Option<Act> {
        if !std::mem::take(&mut self.armed) { return None }
        let p = if sub { &self.sub } else { &self.root };
        p.rows.get(p.at(y as f64 / self.scale)?)?.act
    }
    /// Setas, Enter e Esc.
    pub fn key(&mut self, app: &App, k: u32, screen: RECT) -> Option<Act> {
        let sub = self.sub.hot.is_some();
        let p = if sub { &self.sub } else { &self.root };
        let n = p.rows.len() as i32;
        match k {
            0x1B => post_close(self.root.hwnd),
            0x26 | 0x28 if n > 0 => {
                let d = if k == 0x28 { 1 } else { -1 };
                let mut i = p.hot.map_or(if d > 0 { -1 } else { n }, |i| i as i32);
                loop { i = (i + d).rem_euclid(n); if !p.rows[i as usize].line && !p.rows[i as usize].off { break } }
                self.set_hot(app, sub, Some(i as usize), screen);
            }
            0x27 if !sub && self.root.parent.is_some() => self.set_hot(app, true, Some(0), screen),
            0x25 if sub => self.set_hot(app, true, None, screen),
            0x0D => return p.hot.and_then(|i| p.rows[i].act),
            _ => {}
        }
        None
    }
}
