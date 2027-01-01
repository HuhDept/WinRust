//! Cartao de previa com a capa grande e os botoes de reproducao.
use super::{Anim, Hit, press};
use crate::{app::App, gfx::*, media};
use windows::Win32::{Foundation::*, Graphics::Direct2D::ID2D1Bitmap, UI::WindowsAndMessaging::*};

/// Cartao com a capa grande, acima da pilula (ou abaixo, com a barra no topo).
pub struct Card { pub hwnd: HWND, pub owner: Option<usize>, surface: Option<Surface>, pos: (i32, i32), scale: f64, a: Anim, pub hover: bool, pub hot: Hit, cover: Option<ID2D1Bitmap>, track: u32, texts: [Option<Text>; 3], down: Hit }
const CARD: (f64, f64) = (280.0, 150.0);

impl Card {
    pub fn new(hwnd: HWND) -> Card { Card { hwnd, owner: None, surface: None, pos: (0, 0), scale: 1.0, a: Anim::at(0.0), hover: false, hot: Hit::None, cover: None, track: u32::MAX, texts: [None, None, None], down: Hit::None } }

    /// Lugar do cartao, acompanhando a pilula; na primeira vez, ele aparece aos poucos.
    pub fn place(&mut self, w: usize, (pill, s, top): (RECT, f64, bool)) {
        let (cw, ch) = ((CARD.0 * s) as i32, (CARD.1 * s) as i32);
        let gap = (6.0 * s) as i32;
        self.pos = (pill.right - cw, if top { pill.bottom + gap } else { pill.top - ch - gap });
        if self.surface.as_ref().is_some_and(|f| f.w == cw) { return }
        (self.owner, self.scale, self.track) = (Some(w), s, u32::MAX);
        self.surface = Surface::new(cw, ch).ok();
        self.a = Anim::at(0.0);
        self.a.go(1.0, 150, 0);
    }

    pub fn close(&mut self) {
        if self.owner.take().is_none() { return }
        unsafe { let _ = ShowWindow(self.hwnd, SW_HIDE); }
        (self.surface, self.cover, self.hover, self.hot) = (None, None, false, Hit::None);
    }

    pub fn moving(&self) -> bool { self.owner.is_some() && self.a.moving() }

    pub fn draw(&mut self, app: &App) {
        let Some(surface) = &self.surface else { return };
        let (m, th, g) = (&app.m, &app.theme, &app.gfx);
        if self.track != m.track {
            self.track = m.track;
            self.cover = m.cover.as_ref().and_then(|c| g.bitmap(&c.small((96.0 * self.scale).round() as usize)));
            self.texts = [g.text(&m.title, &app.font, 13.0, true, Some(17.0), 150.0, 2.0), g.text(&m.artist, &app.font, 11.5, false, None, 150.0, 1.0), g.text(&m.album, &app.font, 11.0, false, None, 150.0, 1.0)];
        }
        let (now, end) = (media::clock((m.end as f64 * m.part()) as i64), media::clock(m.end));
        let (now, end) = (g.text(&now, &app.font, 10.5, false, None, 80.0, 1.0), g.text(&end, &app.font, 10.5, false, None, 80.0, 1.0));
        let _ = g.paint(surface, self.scale, |g| {
            let (all, r) = (rc(0.0, 0.0, CARD.0, CARD.1), if th.square { 0.0 } else { 10.0 });
            g.rect(all, r, th.bg, 1.0);
            g.border(all, r, th.line, 1.0);
            let big = rc(11.0, 11.0, 96.0, 96.0);
            let br = if th.square { 0.0 } else { 6.0 };
            match &self.cover { Some(b) => g.picture(b, big, br, 1.0), None => { g.rect(big, br, th.hover, 1.0); app.logo(g, 59.0, 59.0, 40.0, 0.6) } }
            let mut y = 11.0;
            g.write(&self.texts[0], 119.0, y, th.text, 1.0, false);
            y += self.texts[0].as_ref().map_or(17.0, |t| t.rows().min(2.0) * 17.0) + 3.0;
            g.write(&self.texts[1], 119.0, y, th.text, 0.85, false);
            y += self.texts[1].as_ref().map_or(0.0, |t| t.height()) + 2.0;
            g.write(&self.texts[2], 119.0, y, th.dim, 1.0, false);
            if let (Some(n), Some(e)) = (&now, &end) {
                let ty = 107.0 - n.height();
                g.write(&now, 119.0, ty, app.accent, 1.0, false);
                g.write(&end, 269.0 - e.width, ty, th.dim, 1.0, false);
            }
            for (i, hit) in BUTTONS.into_iter().enumerate() { app.button(g, hit, self.hot == hit, 11.0 + 51.6 * (i as f64 + 0.5), 128.0, 1.0) }
        });
        surface.show(self.hwnd, self.pos.0, self.pos.1, self.a.now());
        unsafe { if !IsWindowVisible(self.hwnd).as_bool() { let _ = ShowWindow(self.hwnd, SW_SHOWNOACTIVATE); let _ = SetWindowPos(self.hwnd, Some(HWND_TOPMOST), 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE); } }
    }

    pub fn hit(&self, x: i32, y: i32) -> Hit {
        let (x, y) = (x as f64 / self.scale - 11.0, y as f64 / self.scale);
        if !(114.0..142.0).contains(&y) || !(0.0..258.0).contains(&x) || (x % 51.6 - 25.8).abs() > 13.0 { return Hit::None }
        BUTTONS[(x / 51.6) as usize]
    }
    pub fn mouse_down(&mut self, x: i32, y: i32) { self.down = self.hit(x, y) }
    pub fn mouse_up(&mut self, x: i32, y: i32) { if self.down == self.hit(x, y) { press(self.down) } self.down = Hit::None }
}
const BUTTONS: [Hit; 5] = [Hit::Shuffle, Hit::Prev, Hit::Play, Hit::Next, Hit::Repeat];
