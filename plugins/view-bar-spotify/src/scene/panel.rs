//! Pintura, desenho 3D e hit-testing do painel inclinado de reproducao.
use super::{Scene, colors::*, geometry::*};
use crate::{gfx::*, gpu::*, media::{Do, Repeat, Snap}, theme::Rgb, widget::Hit};
use windows::core::Result;

// botoes: lugar no painel e tamanho
const BUTTONS: [(Hit, f64, f64); 5] = [(Hit::Shuffle, 4.0, 62.0), (Hit::Prev, 91.0, 62.0), (Hit::Play, 178.0, 84.0), (Hit::Next, 287.0, 62.0), (Hit::Repeat, 374.0, 62.0)];

/// Imagens prontas do painel.
pub(super) struct Panel { shadow: Sprite, back: Sprite, glass: Sprite, text: Sprite, seek: Sprite, bar: Sprite, cube: Target }

impl Scene {
    pub(super) fn make_panel(&self, gpu: &Gpu) -> Result<Panel> {
        let s = |w: f64, h: f64| gpu.sprite(w + 2.0 * PAD, h + 2.0 * PAD, self.p * 1.25, false);
        let side = (480.0 * self.p).ceil() as u32;
        let p = Panel { shadow: gpu.sprite(PW + 80.0, PH + 60.0, 0.25, false)?, back: s(PW, PH)?, glass: s(PW, PH)?, text: s(440.0, 134.0)?, seek: s(440.0, 62.0)?, bar: s(440.0, 88.0)?, cube: gpu.target(side, side, true)? };
        gpu.paint(&p.shadow, |g| { let (w, h) = (PW + 80.0, PH + 60.0); let c = pt(w / 2.0, h / 2.0); g.fill(rc(0.0, 0.0, w, h), 0.0, g.radial(c, w / 2.0, h / 2.0, c, &[(0.35, BLACK, 170.0 / 255.0), (1.0, BLACK, 0.0)])) });
        Ok(p)
    }

    pub(super) fn paint_glass(&self, gpu: &Gpu, p: &Panel) {
        let (c, solid) = (self.c, self.o().panel_solid as f64 / 100.0);
        let (r, a, low) = (rc(PAD, PAD, PW, PH), pt(PAD, PAD), pt(PAD, PAD + PH));
        // cantos opostos do retangulo, como no degrade de 0,0 a 1,1 de uma caixa
        let end = { let k = 2.0 * PW * PH / (PW * PW + PH * PH); pt(PAD + PH * k, PAD + PW * k) };
        gpu.paint(&p.back, |g| {
            g.fill(r, 44.0, g.linear(a, end, &[(0.0, c.m, 0.75 * solid), (1.0, c.m, 0.55 * solid)]));
            g.line(r, 44.0, g.linear(a, low, &[(0.0, c.a, 0.2), (1.0, c.a, 0.7)]), 1.5);
        });
        gpu.paint(&p.glass, |g| {
            g.fill(r, 44.0, g.linear(a, end, &[(0.0, mix(c.m, c.d, 0.35), 0.95 * solid), (0.45, c.d, 0.95 * solid), (1.0, mix(c.m, c.d, 0.7), 0.93 * solid)]));
            g.line(r, 44.0, g.linear(a, low, &[(0.0, WHITE, LINE)]), 1.5);
        });
    }

    pub(super) fn paint_text(&self, gpu: &Gpu, p: &Panel) {
        gpu.paint(&p.text, |g| {
            let state = g.words(&self.state, &self.face, 21.0, 400, None, 418.0, 1.0);
            let title = g.words(&self.m.title, &self.face, 44.0, 600, None, 440.0, 1.0);
            let artist = g.words(&self.m.artist, &self.face, 25.0, 400, None, 440.0, 1.0);
            let high = |t: &Option<Text>, n: f64| t.as_ref().map_or(n, |t| t.height());
            let y = PAD + high(&state, 28.0);
            g.rect(rc(PAD, PAD + (high(&state, 28.0) - 15.0) / 2.0 + 4.0, 11.0, 11.0), 5.5, Rgb(61, 220, 132), if self.m.playing { 1.0 } else { 0.3 });
            g.write(&state, PAD + 22.0, PAD, WHITE, SOFT, false);
            g.write(&title, PAD, y + 2.0, WHITE, 1.0, false);
            g.write(&artist, PAD, y + 2.0 + high(&title, 58.0), WHITE, SOFT, false);
        });
    }

    pub(super) fn paint_seek(&self, gpu: &Gpu, p: &Panel) {
        gpu.paint(&p.seek, |g| {
            let bar = |w: f64, a: f64| g.rect(rc(PAD, PAD + 18.0, w, 6.0), 3.0, WHITE, a);
            bar(440.0, LINE);
            bar(self.done, 1.0);
            g.rect(rc(PAD + (self.done - 9.0).clamp(0.0, 422.0), PAD + 12.0, 18.0, 18.0), 9.0, WHITE, 1.0);
            let [now, end] = [0, 1].map(|i| g.words(&self.time[i], &self.face, 19.0, 400, None, 200.0, 1.0));
            if let (Some(n), Some(e)) = (&now, &end) {
                let y = PAD + 61.0 - n.height();
                let w = e.width;
                g.write(&now, PAD, y, WHITE, SOFT, true);
                g.write(&end, PAD + 440.0 - w, y, WHITE, SOFT, true);
            }
        });
    }

    pub(super) fn paint_bar(&self, gpu: &Gpu, p: &Panel) {
        let (m, a) = (&self.m, self.c.a);
        gpu.paint(&p.bar, |g| for (hit, x, size) in BUTTONS {
            let i = &self.shapes.icons;
            let (on, can) = state(m, hit);
            let (hot, o) = (self.hot == hit, if can { 1.0 } else { 0.35 });
            let grow = if hot { 1.1 } else { 1.0 };
            let (cx, cy, s) = (PAD + x + size / 2.0, PAD + 44.0, size * grow);
            let r = rc(cx - s / 2.0, cy - s / 2.0, s, s);
            if hit == Hit::Play {
                g.fill(r, s / 2.0, g.linear(pt(0.0, cy - s / 2.0), pt(0.0, cy + s / 2.0), &[(0.0, a, 0.4 * o), (1.0, a, 0.3 * o)]));
                g.line(r, s / 2.0, g.linear(pt(0.0, 0.0), pt(1.0, 0.0), &[(0.0, a, o)]), 2.5 * grow);
            } else {
                g.rect(r, 19.0 * grow, WHITE, o * if hot { 62.0 / 255.0 } else { FAINT });
                g.line(r, 19.0 * grow, g.linear(pt(0.0, 0.0), pt(1.0, 0.0), &[(0.0, WHITE, LINE * o)]), 1.0);
            }
            let icon = |n: usize, size: f64, fill: bool| {
                let (k, c) = (size * grow / 24.0, if on { a } else { WHITE });
                let (x, y) = (cx - size * grow / 2.0, cy - size * grow / 2.0);
                if fill { g.shape(&i[n], x, y, k, WHITE, o, None) }
                g.shape(&i[n], x, y, k, c, o, Some(2.0));
            };
            match hit {
                Hit::Shuffle => icon(0, 28.0, false),
                Hit::Prev => icon(1, 28.0, true),
                Hit::Play => icon(if m.playing { 2 } else { 3 }, 34.0, true),
                Hit::Next => icon(4, 28.0, true),
                _ => { icon(5, 28.0, false); if m.repeat == Repeat::One { icon(6, 28.0, false) } }
            }
        });
    }

    pub(super) fn rect(&self, x: f64, y: f64, w: f64, h: f64, uv: [f32; 2]) -> [V; 6] {
        let p = |x: f64, y: f64| [(x / self.w * 2.0 - 1.0) as f32, (1.0 - y / self.h * 2.0) as f32, 0.0, 1.0];
        quad([p(x, y), p(x + w, y), p(x + w, y + h), p(x, y + h)], uv)
    }

    /// Ponto do espaco do painel (origem no centro dele) depois da inclinacao.
    fn lean(&self, p: P3) -> P3 { let p = rot_y(rot_x(p, self.tilt.0), self.tilt.1); [p[0], p[1] + self.float, p[2]] }

    /// Ponto do painel, contado do canto de cima, na tela.
    fn spot(&self, x: f64, y: f64, z: f64) -> (f64, f64) {
        let p = self.lean([x - PW / 2.0, PH / 2.0 - y, z]);
        let k = self.p / (1.0 - p[2] / NEAR);
        (self.centre.0 + p[0] * k, self.centre.1 - p[1] * k)
    }

    fn piece(&self, x: f64, y: f64, w: f64, h: f64, z: f64) -> [V; 6] {
        let p = |x: f64, y: f64| project(self.lean([x - PW / 2.0, PH / 2.0 - y, z]), self.centre, self.p, (self.w, self.h));
        quad([p(x, y), p(x + w, y), p(x + w, y + h), p(x, y + h)], [1.0, 1.0])
    }

    pub(super) fn draw_panel(&self, gpu: &Gpu, p: &Panel, all: &Const) {
        // o bloco da capa primeiro, a parte, para as bordas sairem lisas
        let m = |q: P3| { let q = rot_y(rot_x(q, 3.0), self.turn); self.lean([q[0] * 0.86 - 244.0, q[1] * 0.86 + self.lift.0, q[2] * 0.86 + 60.0 + self.lift.1]) };
        let side = p.cube.tex.w as f64;
        let c = m([0.0; 3]);
        let z = self.p / (1.0 - c[2] / NEAR);
        let corner = ((self.centre.0 + c[0] * z - side / 2.0).round(), (self.centre.1 - c[1] * z - side / 2.0).round());
        let v = |q: P3, uv: [f64; 2]| V { p: project(m(q), (self.centre.0 - corner.0, self.centre.1 - corner.1), self.p, (side, side)), uv: uv.map(|v| v as f32), e: 0.0 };
        let rim: Vec<(f64, f64)> = [(1.0, 1.0, 0), (-1.0, 1.0, 90), (-1.0, -1.0, 180), (1.0, -1.0, 270)].into_iter().flat_map(|(x, y, from)| (0..=10).map(move |i| { let a = ((from + i * 9) as f64).to_radians(); (x * 124.0 + 28.0 * a.cos(), y * 124.0 + 28.0 * a.sin()) })).collect();
        let n = rim.len();
        // so o que esta de frente para a camera; num bloco convexo isso basta
        let front = |t: &[V; 3]| { let q = t.map(|v| (v.p[0] / v.p[3], v.p[1] / v.p[3])); (q[1].0 - q[0].0) * (q[2].1 - q[0].1) - (q[2].0 - q[0].0) * (q[1].1 - q[0].1) > 0.0 };
        gpu.begin(Some(&p.cube), Some([0.0; 4]), None);
        let mut tri = vec![];
        for i in 0..n {
            let (a, b) = (rim[i], rim[(i + 1) % n]);
            let q = [[a.0, a.1, 27.0], [a.0, a.1, -27.0], [b.0, b.1, -27.0], [b.0, b.1, 27.0]].map(|q| v(q, [0.0, 0.0]));
            for t in [[q[0], q[1], q[2]], [q[0], q[2], q[3]]] { if front(&t) { tri.extend(t) } }
        }
        gpu.draw(Fx::Flat, None, &tri, &Const { cold: f4(self.c.edge), ..*all }, true);
        for (f, dir) in [(0, 1.0), (1, -1.0)] {
            tri.clear();
            let q = |p: (f64, f64)| v([p.0 * dir, p.1, 27.0 * dir], [0.5 + p.0 / 304.0, 0.5 - p.1 / 304.0]);
            for i in 0..n { let t = [q((0.0, 0.0)), q(rim[i]), q(rim[(i + 1) % n])]; if front(&t) { tri.extend(t) } }
            let img = self.faces[f].as_ref();
            let cut = img.map_or([1.0, 1.0], |t| { let s = t.w.min(t.h) as f32; [s / t.w as f32, s / t.h as f32] });
            gpu.draw(Fx::Face, img.map(|t| &t.srv), &tri, &Const { mid: f4(self.c.d), k: [1.0, if img.is_some() { 1.0 } else { 0.0 }, cut[0], cut[1]], ..*all }, true);
        }
        gpu.end(&p.cube);
        gpu.begin(None, None, None);

        // de tras para a frente
        let put = |s: &Sprite, x: f64, y: f64, w: f64, h: f64, z: f64| gpu.draw(Fx::Image, Some(&s.tex.srv), &self.piece(x - PAD, y - PAD, w + 2.0 * PAD, h + 2.0 * PAD, z), all, true);
        gpu.draw(Fx::Image, Some(&p.shadow.tex.srv), &self.piece(-40.0, 40.0, PW + 80.0, PH + 60.0, -70.0), all, true);
        put(&p.back, 0.0, 0.0, PW, PH, -34.0);
        put(&p.glass, 0.0, 0.0, PW, PH, 0.0);
        // margem de 56 dos lados e 44 em cima e embaixo; capa e controles com o mesmo respiro
        put(&p.text, X, 44.0, 440.0, 134.0, 52.0);
        gpu.draw(Fx::Wave, None, &self.piece(X - PAD, 180.0 - PAD, 440.0 + 2.0 * PAD, 60.0 + 2.0 * PAD, 44.0), &Const { k: [1.0, self.amp as f32, 0.0, 0.0], ..*all }, true);
        put(&p.seek, X, 246.0, 440.0, 62.0, 40.0);
        put(&p.bar, X, 316.0, 440.0, 88.0, 50.0);
        gpu.draw(Fx::Image, Some(&p.cube.tex.srv), &self.rect(corner.0, corner.1, side, side, [1.0, 1.0]), all, true);
    }

    // ---------- mouse ----------

    fn button(&self, x: f64, y: f64) -> Hit {
        for (hit, bx, size) in BUTTONS {
            let (y0, y1) = (316.0 + 44.0 - size / 2.0, 316.0 + 44.0 + size / 2.0);
            let (a, b) = (self.spot(X + bx, y0, 50.0), self.spot(X + bx + size, y1, 50.0));
            if x >= a.0 && x <= b.0 && y >= a.1 && y <= b.1 && state(&self.m, hit).1 { return hit }
        }
        Hit::None
    }

    /// true quando ha algo para clicar embaixo do ponteiro.
    pub fn hover(&mut self, p: Option<(f64, f64)>) -> bool {
        let hit = p.map_or(Hit::None, |(x, y)| if self.has_panel() { self.button(x, y) } else { Hit::None });
        if hit != self.hot { (self.hot, self.dirty.bar) = (hit, true) }
        hit != Hit::None || p.is_some_and(|p| self.target(p).is_some())
    }

    /// O que esta embaixo do ponteiro: um botao, a linha do tempo ou nada (arrastar o painel).
    pub fn target(&self, (x, y): (f64, f64)) -> Option<Do> {
        match self.button(x, y) { Hit::Shuffle => return Some(Do::Shuffle), Hit::Prev => return Some(Do::Prev), Hit::Play => return Some(Do::Toggle), Hit::Next => return Some(Do::Next), Hit::Repeat => return Some(Do::Repeat), _ => {} }
        let (a, b) = (self.spot(X, 247.0, 40.0), self.spot(X + 440.0, 307.0, 40.0));
        (self.has_panel() && x >= a.0 && x <= b.0 && y >= a.1 && y <= b.1).then_some(Do::Seek((x - a.0) / (b.0 - a.0)))
    }

    /// Onde cada controle aparece na tela, para o teste clicar no lugar certo.
    pub fn spots(&self) -> String {
        let mut s: Vec<String> = BUTTONS.iter().map(|(h, x, z)| { let p = self.spot(X + x + z / 2.0, 360.0, 50.0); format!("{h:?}={:.0},{:.0}", p.0, p.1) }).collect();
        let p = self.spot(X + 330.0, 267.0, 40.0);
        s.push(format!("Seek={:.0},{:.0}", p.0, p.1));
        s.join(";")
    }
}

/// Aceso e disponivel agora.
fn state(m: &Snap, hit: Hit) -> (bool, bool) {
    match hit { Hit::Shuffle => (m.shuffle, m.can_shuffle), Hit::Repeat => (m.repeat != Repeat::Off, m.can_repeat), Hit::Prev => (false, m.can_prev), Hit::Next => (false, m.can_next), _ => (false, true) }
}
