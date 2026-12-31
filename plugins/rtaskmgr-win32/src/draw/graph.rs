use crate::{data::CAP, ui::*};
use std::collections::VecDeque;
use winapi::shared::windef::POINT;
use windows_sys::Win32::Graphics::GdiPlus::PointF;

/// The top of a graph that has no natural maximum (disk and network rates): 1, 2 or 5 times a power of ten, `least` or more.
/// Such a label is easy to read, and the scale stays put while the peak wanders below it.
pub(super) fn round_max(peak: f32, least: f32) -> f32 {
    let need = (peak * 1.05).max(least);
    let unit = 10f32.powf(need.log10().floor());
    [1.0, 2.0, 5.0].into_iter().map(|m| m * unit).find(|&top| top >= need).unwrap_or(10.0 * unit)
}

// One set of buffers per paint, shared by thumbnails and all graph tiles.
#[derive(Default)]
pub(super) struct GraphBuffers {
    polygons: Vec<Vec<PointF>>,
    fallback: Vec<POINT>,
}

impl GraphBuffers {
    fn polygon(&mut self, slot: usize, r: R, width: f32, data: &VecDeque<f32>, ymax: f32) -> &[PointF] {
        let n = data.len();
        if self.polygons.len() <= slot {
            self.polygons.resize_with(slot + 1, Vec::new);
        }
        let pts = &mut self.polygons[slot];
        pts.clear();
        pts.reserve(n + 2);
        // Integer coordinates put almost every thumbnail sample on the wrong
        // column. Keep both axes fractional, including the newest sample.
        let inset = (1.0 + width / 2.0).min((r.h() - 1) as f32 / 2.0);
        let bottom = (r.b - 1) as f32 - inset;
        let height = (r.h() - 1) as f32 - 2.0 * inset;
        let step = (r.w() - 3) as f32 / (CAP - 1) as f32;
        pts.extend(data.iter().enumerate().map(|(i, &v)| PointF {
            X: (r.r - 2) as f32 - (n - 1 - i) as f32 * step,
            Y: bottom - (v.max(0.0) / ymax.max(0.001)).min(1.0) * height,
        }));
        pts.push(PointF { X: (r.r - 2) as f32, Y: r.b as f32 });
        pts.push(PointF { X: pts[0].X, Y: r.b as f32 });
        pts
    }

    fn line(&self, slot: usize) -> &[PointF] {
        let pts = &self.polygons[slot];
        &pts[..pts.len() - 2] // omit the two vertices closing the fill
    }

    /// График: сетка, заливка под линией и сама линия; самое новое значение — справа.
    /// `shade` — слой одной заливкой, без линии (время ядра): рисуется поверх заливок рядов, но под их линиями.
    /// `tag` — метка типа ядра («P», «E», «LP») в левом верхнем углу плитки и тонкая акцентная полоска сверху.
    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw(&mut self, g: &G, r: R, series: &[(&VecDeque<f32>, Rgb)], shade: Option<(&VecDeque<f32>, Rgb)>, ymax: f32, grid: bool, tag: Option<&str>) {
        if r.w() < 4 || r.h() < 4 || !g.shown(r) { return; }
        let th = g.th;
        g.fill(r, th.bg);
        if grid {
            let (cols, rows) = (20, 10);
            let gc = th.border.lerp(th.bg, if th.contrast { 0.78 } else { 0.25 });
            for i in 1..cols {
                g.vline(r.l + r.w() * i / cols, r.t, r.b, gc);
            }
            for i in 1..rows {
                g.hline(r.l, r.r, r.t + r.h() * i / rows, gc);
            }
        }
        let width = ((if grid { 1.65 } else { 1.25 }) * g.s) as f32;
        let lines = series.iter().filter(|(data, _)| data.len() >= 2).enumerate();
        let shade = shade.filter(|(data, _)| data.len() >= 2);
        for (i, &(data, _)) in lines.clone() {
            self.polygon(i, r, width, data, ymax);
        }
        if let Some((data, _)) = shade {
            self.polygon(series.len(), r, width, data, ymax);
        }
        // Keep both fills below the strokes, including kernel time.
        let areas = lines.clone().map(|(i, &(_, c))| (i, th.bg.lerp(c, 0.20)))
            .chain(shade.map(|(_, c)| (series.len(), th.bg.lerp(c, 0.55))));
        // Account for the tinted area too, especially for light-theme greens.
        let ink = |c: Rgb| Rgb::from_color(winrust_common::ui::legible(c.c(), th.bg.lerp(c, 0.20).c(), tok::surface::CONTROL_TARGET));
        g.with_clip(r.inset(1), || {
            if g.smooth(|canvas| {
                areas.clone().all(|(i, c)| canvas.area(&self.polygons[i], c))
                    && lines.clone().all(|(i, &(_, c))| canvas.stroke(self.line(i), ink(c), width))
            }) { return; }
            for (i, color) in areas {
                self.fallback.clear();
                self.fallback.extend(self.polygons[i].iter().map(|p| POINT { x: p.X.round() as i32, y: p.Y.round() as i32 }));
                g.polygon(&self.fallback, color);
            }
            for (i, &(_, c)) in lines {
                self.fallback.clear();
                self.fallback.extend(self.polygons[i].iter().take(self.polygons[i].len() - 2)
                    .map(|p| POINT { x: p.X.round() as i32, y: p.Y.round() as i32 }));
                g.polyline(&self.fallback, ink(c), width.round().max(1.0) as i32);
            }
        });
        let first = series.first().map_or(th.border, |s| ink(s.1));
        if let Some(tag) = tag {
            let bar = g.px(2.0).max(2);
            if r.w() > 4 && r.h() > bar + 2 {
                g.fill(R::new(r.l + 1, r.t + 1, r.r - 1, r.t + 1 + bar), first);
            }
            if r.w() >= g.px(32.0) && r.h() >= g.px(26.0) {
                let pad_x = g.px(4.0);
                let pad_y = g.px(3.0) + bar;
                let bw = g.text_w(tag, Font::Small) + g.px(6.0);
                let bh = g.dp(tok::space::GROUP);
                let badge = R::new(r.l + pad_x, r.t + pad_y, (r.l + pad_x + bw).min(r.r - g.px(2.0)), (r.t + pad_y + bh).min(r.b - g.px(2.0)));
                let bg = th.bg.lerp(first, if th.dark { 0.22 } else { 0.14 });
                g.fill(badge, bg);
                g.text_center(badge, tag, Font::Small, first.readable_on(bg));
            }
        }
        g.frame(r, th.border);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn narrow_plots_keep_samples_distinct_and_preserve_peaks() {
        let mut buf = GraphBuffers::default();
        let mut samples = VecDeque::from(vec![0.; CAP]);
        samples[CAP / 2] = 100.;
        let r = R::new(10, 10, 54, 44);
        buf.polygon(0, r, 1.5, &samples, 100.);
        let line = buf.line(0);
        assert!(line.windows(2).all(|p| p[0].X < p[1].X));
        assert_eq!(line[CAP - 1].X, 52.);
        assert_eq!(line[CAP / 2].Y, 11.75);
        assert_eq!(line[0].Y, 41.25);
    }

    #[test]
    fn graph_tops_are_round_and_hold_the_peak() {
        assert_eq!([0.0, 0.9, 1.0, 37.0, 413.0, 3100.0].map(|v| round_max(v, 1.0)), [1.0, 1.0, 2.0, 50.0, 500.0, 5000.0]);
        assert_eq!([0.0, 900.0, 301_000.0, 960_000.0].map(|v| round_max(v, 1000.0)), [1000.0, 1000.0, 500_000.0, 2_000_000.0]);
        for i in 1..5000 {
            let peak = i as f32 * 0.73;
            let top = round_max(peak, 1.0);
            assert!(top >= peak * 1.04 && top <= (peak * 2.7).max(1.0), "{peak} -> {top}");
        }
        // a peak that drifts by a tenth does not move the scale
        assert_eq!(round_max(300.0, 1.0), round_max(330.0, 1.0));
    }

    #[test]
    fn graph_buffers_keep_shade_separate_and_reuse_shorter_lines() {
        let mut buffers = GraphBuffers::default();
        let r = R::new(0, 0, CAP as i32 + 2, 103);
        let full = VecDeque::from(vec![50.0; CAP]);
        let short = VecDeque::from([-1.0, 120.0]);
        let ptr = buffers.polygon(0, r, 2.0, &full, 100.0).as_ptr();
        buffers.polygon(1, r, 2.0, &short, 100.0);
        assert_eq!(buffers.line(0).len(), CAP);
        assert_eq!(buffers.line(0)[0].Y, 51.0);

        let pts = buffers.polygon(0, r, 2.0, &short, 100.0);
        assert_eq!(pts.as_ptr(), ptr);
        let xy: Vec<_> = pts.iter().map(|p| (p.X, p.Y)).collect();
        assert_eq!(buffers.line(0).len(), short.len());
        let end = (r.r - 2) as f32;
        assert_eq!(xy, [(end - 1., 100.), (end, 2.), (end, 103.), (end - 1., 103.)]);
    }
}
