use crate::{data::CAP, ui::*};
use std::collections::VecDeque;
use winapi::shared::windef::POINT;
use windows_sys::Win32::Graphics::GdiPlus::PointF;

/// Синий индикатора выбранного раздела навигации Windows 11 (`#4CC2FF`, замер спецификации §1.3).
pub(super) const WIN_BLUE_DARK: Rgb = Rgb(0x4C, 0xC2, 0xFF);
/// Тот же акцент в светлой теме — системный синий `#0067C0` палитры Win11Light.
pub(super) const WIN_BLUE_LIGHT: Rgb = Rgb(0x00, 0x67, 0xC0);
/// Синий линии большого графика и рамки/разделителей полосы композиции памяти: приглушённый `#5C9EFA`
/// (пиксельный замер реального Диспетчера 24H2; не путать с более циановым индикатором навигации).
pub(super) const GRAPH_BLUE_DARK: Rgb = Rgb(0x5C, 0x9E, 0xFA);
/// Светлый вариант линии графика (синий акцент Win11Light).
pub(super) const GRAPH_BLUE_LIGHT: Rgb = Rgb(0x00, 0x67, 0xC0);
/// Цвет мини-графика Wi-Fi в списке ресурсов (`#F5628E`, спецификация §1.3).
pub(super) const SPARK_WIFI: Rgb = Rgb(0xF5, 0x62, 0x8E);

/// Как рисуется график: большая диаграмма страницы ресурса или миниатюра в левом списке.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum PlotLook {
    /// Миниатюра ресурса: сохраняет свой цвет (ЦП — синий, память — индиго, диск — зелёный, сеть — янтарный, ГП — фиолетовый).
    Thumb,
    /// Большой график (включая плитки логических процессоров): все ресурсы рисуются синим Windows с градиентной заливкой.
    Main,
}

/// Цвет линии большого графика и рамки композиции памяти для темы (тёмная — `#5C9EFA`).
pub(super) fn plot_line(dark: bool) -> Rgb {
    if dark { GRAPH_BLUE_DARK } else { GRAPH_BLUE_LIGHT }
}

/// Цвет сетки: тонкие линии белого ~8.3% поверх фона графика (замер `#2C2C2C` на `#191919`).
pub(super) fn plot_grid(th: &Theme) -> Rgb {
    if th.contrast {
        th.border.lerp(th.bg, 0.78)
    } else if th.dark {
        th.bg.lerp(Rgb(255, 255, 255), 0.083)
    } else {
        th.bg.lerp(Rgb(0, 0, 0), 0.10)
    }
}

/// Рамка области графика: замер `#757575` на `#191919` — белое ~40%.
pub(super) fn plot_frame(th: &Theme) -> Rgb {
    if th.contrast {
        th.border
    } else if th.dark {
        th.bg.lerp(Rgb(255, 255, 255), 0.40)
    } else {
        th.bg.lerp(Rgb(0, 0, 0), 0.22)
    }
}

/// Остановки вертикального градиента заливки большой диаграммы: (цвет верха, альфа верха, цвет низа, альфа низа).
/// Спецификация §8.3: верх — `rgba(92,158,250,.10–.18)`, низ — глубокий `rgba(8,26,52,.85)`;
/// на пологом низком графике занятая область композитится в замеренный `#0F1D34`.
pub(super) fn plot_fill_stops(dark: bool) -> (Rgb, u8, Rgb, u8) {
    if dark {
        (GRAPH_BLUE_DARK, 36, Rgb(0x0F, 0x1D, 0x34), 235)
    } else {
        (Rgb(0x00, 0x67, 0xC0), 60, Rgb(0x00, 0x67, 0xC0), 12)
    }
}

/// Цвета сегментов полосы композиции памяти: (используется, изменено, ожидание/свободно).
/// По спецификации §8.4 used и modified заливаются одним тёмно-синим `#0F1D34`, а standby/free
/// остаются цветом фона страницы — их разделяют только синие линии рамки/разделителей.
pub(super) fn memory_bar_colors(dark: bool) -> (Rgb, Rgb, Rgb) {
    if dark {
        (Rgb(0x0F, 0x1D, 0x34), Rgb(0x0F, 0x1D, 0x34), crate::ui::WIN11_PAGE)
    } else {
        (Rgb(0x2B, 0x7C, 0xD3), Rgb(0x7F, 0xBE, 0xF2), Rgb(0xF3, 0xF3, 0xF3))
    }
}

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
    /// `look` — большая диаграмма страницы (синий Windows и градиент) либо миниатюра ресурса (её собственный цвет).
    #[allow(clippy::too_many_arguments)]
    pub(super) fn draw(&mut self, g: &G, r: R, series: &[(&VecDeque<f32>, Rgb)], shade: Option<(&VecDeque<f32>, Rgb)>, ymax: f32, grid: bool, look: PlotLook, tag: Option<&str>) {
        if r.w() < 4 || r.h() < 4 || !g.shown(r) { return; }
        let th = g.th;
        let main = look == PlotLook::Main;
        // Миниатюра в списке ресурсов лежит на собственной подложке `#292929` (спецификация §1.1/§8.1), а не на фоне страницы.
        let thumb_bg = if th.dark && !th.contrast { crate::ui::WIN11_THUMB_BG } else { th.bg };
        g.fill(r, if main { th.bg } else { thumb_bg });
        if grid {
            // Горизонтали — 10 равных рядов (шаг 27 px на эталоне). Вертикали заякорены по правому краю
            // с фиксированным шагом 37 DIP (спецификация §8.3): слева остаётся неполная ячейка, как в Windows 11.
            let rows = 10;
            let gc = plot_grid(&th);
            for i in 1..rows {
                g.hline(r.l, r.r, r.t + r.h() * i / rows, gc);
            }
            let pitch_x = g.px(37.0).max(1);
            let mut gx = r.r - pitch_x;
            while gx > r.l + 1 {
                g.vline(gx, r.t, r.b, gc);
                gx -= pitch_x;
            }
        }
        // Линия большой диаграммы — 1 physical px при 96 DPI (спецификация §8.3); миниатюры — той же толщины.
        let width = ((if main { 1.0 } else { 1.1 }) * g.s) as f32;
        let lines = series.iter().filter(|(data, _)| data.len() >= 2).enumerate();
        let shade = shade.filter(|(data, _)| data.len() >= 2);
        for (i, &(data, _)) in lines.clone() {
            self.polygon(i, r, width, data, ymax);
        }
        if let Some((data, _)) = shade {
            self.polygon(series.len(), r, width, data, ymax);
        }
        // На большой диаграмме все ресурсы перекрашиваются в синий Windows; второй ряд (приём/передача) — светлее.
        let line_col = |i: usize, c: Rgb| -> Rgb {
            if !main {
                return c;
            }
            let b = plot_line(th.dark);
            if i == 0 { b } else { b.lerp(Rgb(255, 255, 255), if th.dark { 0.42 } else { 0.30 }) }
        };
        // Плоский цвет заливки для GDI-запаса: глубокий синий у низа градиента (для светлой темы — мягкий голубой тон);
        // у миниатюр — прежняя лёгкая тонировка цветом ряда.
        let flat_area = |c: Rgb| -> Rgb {
            if main {
                if th.dark { plot_fill_stops(true).2 } else { th.bg.lerp(plot_line(false), 0.14) }
            } else {
                thumb_bg.lerp(c, 0.24)
            }
        };
        // Время ядра на большой диаграмме тоже держим в синей гамме, а не в зелёной/янтарной гамме гибридных ядер.
        let shade_col = |c: Rgb| -> Rgb {
            let base = if main {
                plot_line(th.dark).lerp(Rgb(0, 0, 0), if th.dark { 0.45 } else { 0.30 })
            } else {
                c
            };
            th.bg.lerp(base, 0.55)
        };
        // Контрастная чернила нужна только цветным миниатюрам; синий большой график уже подобран по теме.
        let ink = |c: Rgb, area: Rgb| -> Rgb {
            if main {
                c
            } else {
                Rgb::from_color(winrust_common::ui::legible(c.c(), area.c(), tok::surface::CONTROL_TARGET))
            }
        };
        let stops = plot_fill_stops(th.dark);
        g.with_clip(r.inset(1), || {
            let smooth_ok = g.smooth(|canvas| {
                let mut ok = true;
                for (i, &(_, c)) in lines.clone() {
                    if main {
                        ok &= canvas.area_gradient(&self.polygons[i], r, stops.0, stops.1, stops.2, stops.3);
                    } else {
                        ok &= canvas.area(&self.polygons[i], flat_area(c));
                    }
                }
                if let Some((_, c)) = shade {
                    ok &= canvas.area(&self.polygons[series.len()], shade_col(c));
                }
                for (i, &(_, c)) in lines.clone() {
                    let col = line_col(i, c);
                    ok &= canvas.stroke(self.line(i), ink(col, flat_area(c)), width);
                }
                ok
            });
            if smooth_ok { return; }
            for (i, &(_, c)) in lines.clone() {
                let color = flat_area(c);
                self.fallback.clear();
                self.fallback.extend(self.polygons[i].iter().map(|p| POINT { x: p.X.round() as i32, y: p.Y.round() as i32 }));
                g.polygon(&self.fallback, color);
            }
            if let Some((_, c)) = shade {
                let color = shade_col(c);
                self.fallback.clear();
                self.fallback.extend(self.polygons[series.len()].iter().map(|p| POINT { x: p.X.round() as i32, y: p.Y.round() as i32 }));
                g.polygon(&self.fallback, color);
            }
            for (i, &(_, c)) in lines {
                let col = line_col(i, c);
                let color = ink(col, flat_area(c));
                self.fallback.clear();
                self.fallback.extend(self.polygons[i].iter().take(self.polygons[i].len() - 2)
                    .map(|p| POINT { x: p.X.round() as i32, y: p.Y.round() as i32 }));
                g.polyline(&self.fallback, color, width.round().max(1.0) as i32);
            }
        });
        let first = series.first().map_or(plot_frame(&th), |s| {
            let c = line_col(0, s.1);
            ink(c, flat_area(s.1))
        });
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
        // У большой диаграммы и у миниатюры рамка `#757575` (1 px, белое 40 % поверх фона) — спецификация §1.1/§8.3.
        g.frame(r, if main || (th.dark && !th.contrast) { plot_frame(&th) } else { th.border });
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

    #[test]
    fn main_plot_palette_is_windows_blue_in_both_themes() {
        // Линия графика и рамка композиции — приглушённый #5C9EFA (замер 24H2); индикатор навигации — #4CC2FF.
        assert_eq!(plot_line(true), Rgb(0x5C, 0x9E, 0xFA));
        assert_eq!(WIN_BLUE_DARK, Rgb(0x4C, 0xC2, 0xFF));
        assert_eq!(plot_line(false), Rgb(0x00, 0x67, 0xC0));
        for dark in [true, false] {
            let (top, ta, bottom, ba) = plot_fill_stops(dark);
            assert!(ta > 0 && ba > 0);
            // нижний цвет градиента не ярче верхнего по красному каналу: заливка уходит в глубину
            assert!(bottom.0 <= top.0);
            let _ = (plot_grid(&theme(dark)), plot_frame(&theme(dark)));
        }
        // тёмные цвета композиции памяти — синей, а не фиолетовой гаммы (синий канал доминирует)
        let (used, modified, standby) = memory_bar_colors(true);
        for c in [used, modified, standby] {
            assert!(c.2 >= c.0, "ожидался синий оттенок, получен {c:?}");
        }
        // used-сегмент — глубокий тёмно-синий, а не яркий (как замеренный #0F1D34)
        assert!(used.0 < 40 && used.2 > used.0 + 20);
        // светлая рампа тоже остаётся синей
        let (lu, lm, ls) = memory_bar_colors(false);
        assert!(lu.2 > lu.0 && lm.2 > lm.0 && ls.2 >= ls.0);
    }
}
