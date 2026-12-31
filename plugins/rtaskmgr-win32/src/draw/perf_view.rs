use crate::{app::*, data::*, ui::*};
use std::collections::VecDeque;
use tok::{space, diameter, panel};
use super::{PerfItem, device_width, graph::{GraphBuffers, PlotLook, plot_line}, draw_vbar, graph_span, perf_layout::item_lines, perf_items::for_theme, perf_layout, split_header, tile_cols};

impl App {
    pub fn draw_performance(&self, g: &G, ui: &Ui, d: &Data, lay: &Lay) {
        let th = g.th;
        let items = for_theme(d, Some(ui.perf_sel), th.dark); // the other items need only what the list draws
        let mut buffers = GraphBuffers::default();
        let sel_idx = items.iter().position(|i| i.kind == ui.perf_sel).unwrap_or(0);
        // «Сводка графиков»: только графики, без списка слева и без чисел под ними
        let summary = d.cfg.summary;
        g.fill(lay.perf_list, th.bg);
        for (i, r) in lay.perf_items.iter().enumerate() {
            let it = &items[i];
            let sel = sel_idx == i;
            let hov = ui.hit == Hit::PerfItem(i);
            let dx = if it.indent > 0 { g.px(18.0) * it.indent as i32 } else { 0 };
            if it.indent > 0 {
                g.vline(r.l + g.dp(panel::PART_GAP), r.t, r.b, th.border);
            }
            // Карточка ресурса — ровно прямоугольник из раскладки (204 px), радиус 8, выбранная — `#272727`.
            let box_r = R::new(r.l + dx, r.t, r.r, r.b);
            if sel || hov {
                g.round(box_r, g.dp(diameter::GROUP), if sel { th.sel } else { th.hover }, None);
            }
            let ink = if sel && th.contrast { th.on_accent } else { th.text };
            let dim = if sel && th.contrast { th.on_accent } else { th.dim };
            // Имя ресурса в карточке — 15 Semibold и белое даже у выбранной (спецификация §8.1; синей бывает только линия графика).
            // Миниатюра 60×40 (2 строки) или 60×46 (3 строки) с отступом 10 px от краёв карточки.
            let inset = g.px(10.0);
            let tw = if it.indent > 0 { g.px(52.0) } else { g.px(60.0) };
            let thumb = R::new(box_r.l + inset, r.t + inset, box_r.l + inset + tw, r.b - inset);
            buffers.draw(g, thumb, it.thumb.as_deref().unwrap_or(&it.graphs[0].series), None, it.graphs[0].ymax, false, PlotLook::Thumb, None);
            let tx = thumb.r + g.px(11.0);
            let details: Vec<&str> = [it.line1.as_str(), &it.line2].into_iter().filter(|s| !s.is_empty()).collect();
            let lines = item_lines(r.h(), g.s, details.len());
            let line = |(t, h): (i32, i32)| R::new(tx, r.t + t, r.r - g.px(8.0), r.t + t + h);
            g.text(line(lines[0]), &it.title, Font::Tile, ink);
            // when only one detail fits, it is the last one: the load, not the model
            let dropped = details.len() + 1 - lines.len();
            for (&at, s) in lines[1..].iter().zip(&details[dropped..]) {
                g.text(line(at), s, Font::Small, dim);
            }
        }
        // В Windows 11 между списком ресурсов и правой частью нет вертикальной линии — только фон страницы.

        let m = lay.perf_main;
        let it = &items[sel_idx];
        let pl = perf_layout(m, g.s, it.metrics());
        let hx = if summary { 0 } else { ui.hscroll.round() as i32 };
        let gap = g.dp(space::PANEL);
        // Вторая строка ёмкости (доступный объём под установленной планкой) рисуется подписью графика справа.
        let cap_sub = it.composition.as_ref().map(|_| it.graphs[0].right.as_str());
        let device_w = g.text_w(&it.device, Font::Tile).max(cap_sub.map_or(0, |s| g.text_w(s, Font::Small)));
        let head_r = if summary { m.r } else { pl.head_r };
        let name_w = device_width(head_r - m.l, g.text_w(&it.big_title, Font::Section), device_w, gap);
        let split = head_r - name_w;
        // text_w (GetTextExtentPoint32W) меряет на несколько px шире, чем нужно DrawTextW, так что запас не нужен
        let title_r = if name_w > 0 { split - gap } else { head_r }; // нет подписи — нет и зазора
        // Заголовок ресурса (Display 28 Regular) и блок ёмкости справа: 15 Semibold белым и 12 Regular `#CDCDCD` под ним.
        let heading = |dy: i32| {
            let sh = |r: R| R::new(r.l - hx, r.t - dy, r.r - hx, r.b - dy);
            g.text(sh(R::new(m.l, m.t - g.px(2.0), title_r, m.t + g.px(46.0))), &it.big_title, Font::Section, th.text);
            if name_w > 0 {
                g.text_right(sh(R::new(split, m.t + g.px(16.0), head_r, m.t + g.px(36.0))), &it.device, Font::Tile, th.text);
            }
        };

        if summary {
            heading(0);
            let block_h = (m.h() - g.px(64.0)).max(g.px(60.0));
            let block = R::new(m.l, m.t + g.px(42.0), m.r, m.t + g.px(42.0) + block_h);
            self.draw_graph_block(g, it, block, &mut buffers);
            g.text(R::new(m.l, block.b + g.px(2.0), m.l + g.px(200.0), block.b + g.px(18.0)), &graph_span(d.tick_ms), Font::Axis, th.dim);
            g.text_right(R::new(m.r - g.px(100.0), block.b + g.px(2.0), m.r, block.b + g.px(18.0)), "0", Font::Axis, th.dim);
            return;
        }

        let sy = ui.scroll.round() as i32;
        let strip = if pl.hmax > 0 { g.px(perf_layout::PERF_HSTRIP) } else { 0 };
        let clip = R::new(lay.perf_list.r + g.px(1.0), lay.perf_main.t, lay.body.r, lay.perf_main.b - strip);
        let content_r = m.l + pl.content_w;
        g.with_clip(clip, || {
            heading(sy);

            let block = R::new(pl.graph.l - hx, pl.graph.t - sy, pl.graph.r - hx, pl.graph.b - sy);
            self.draw_graph_block(g, it, block, &mut buffers);
            // Подписи под графиком — 11 px `#CDCDCD`: «60 seconds» слева, «0» справа.
            g.text(R::new(m.l - hx, block.b, m.l - hx + g.px(200.0), block.b + g.px(16.0)), &graph_span(d.tick_ms), Font::Axis, th.dim);
            g.text_right(R::new(content_r - hx - g.px(100.0), block.b, content_r - hx, block.b + g.px(16.0)), "0", Font::Axis, th.dim);
            if let Some((cap, segs)) = &it.composition {
                let cy = pl.comp_y - sy;
                g.text(R::new(m.l - hx, cy, content_r - hx, cy + g.px(18.0)), cap, Font::Small, th.dim);
                let bar_top = cy + g.px(22.0);
                let br = R::new(m.l - hx, bar_top, content_r - hx, bar_top + g.dp(perf_layout::COMP_BAR_H));
                // Синяя подложка остаётся видна в пиксельном кольце и зазорах между сегментами:
                // так получаются синяя рамка и синие разделители как в Windows 11. Пустые standby/free
                // сегменты заливаются цветом фона страницы (спецификация §8.4).
                g.fill(br, plot_line(th.dark));
                composition_spans(br.inset(1), segs, th.bg, |r, color| g.fill(r, color));
            }
            // крупные показатели слева (подпись 12 px `#CDCDCD`, значение 20 Regular, шаг 51 px)
            // и перечень характеристик справа (12 px, шаг 18 px, значения выровнены в колонку)
            let (mut bx, mut by) = (m.l - hx, pl.stats_y - sy);
            for (i, (label, value)) in it.stats.iter().enumerate() {
                let col_i = i % pl.stat_cols;
                if i > 0 && col_i == 0 {
                    bx = m.l - hx;
                    by += g.px(perf_layout::STAT_PITCH);
                }
                let lbl_r = (bx + pl.col_w).min(pl.stats_r - hx);
                let val_r = if col_i + 1 < pl.stat_cols { (bx + pl.col_w + pl.col_gap - g.dp(space::SMALL)).min(pl.stats_r - hx) } else { pl.stats_r - hx };
                g.text(R::new(bx, by, lbl_r, by + g.px(18.0)), label, Font::Small, th.dim);
                g.text(R::new(bx, by + g.px(perf_layout::STAT_VALUE_DY), val_r, by + g.px(perf_layout::STAT_VALUE_DY + perf_layout::STAT_VALUE_H)), value, Font::Big, th.text);
                bx += pl.col_w + pl.col_gap;
            }
            let mut ry = pl.facts_y - sy;
            for (k, v) in &it.facts {
                let fx = pl.facts_x - hx;
                g.text(R::new(fx, ry, fx + pl.key_w - g.dp(space::SMALL), ry + g.px(18.0)), k, Font::Small, th.dim);
                g.text(R::new(fx + pl.key_w, ry, content_r - hx, ry + g.px(18.0)), v, Font::Small, th.text);
                ry += g.px(perf_layout::FACT_PITCH);
            }
        });

        draw_vbar(g, lay.vbar, pl.content_h as f64, ui.scroll, ui.drag.is_some() || ui.hit == Hit::VBar);
        crate::app::draw_bar(g, lay, ui.hscroll, ui.hdrag.is_some() || ui.hit == Hit::HBar);
    }

    /// Графики страницы: один большой, два друг под другом или сетка 2×N.
    fn draw_graph_block(&self, g: &G, it: &PerfItem, r: R, buffers: &mut GraphBuffers) {
        let gap = g.dp(panel::PART_GAP);
        let mut one = |gs: &GraphSpec, rr: R| {
            let lab = g.px(18.0);
            let (lbl_r, rhs_l) = split_header(rr.l, rr.r, g.text_w(&gs.label, Font::Small) + g.dp(space::COMPACT), g.text_w(&gs.right, Font::Small) + g.dp(space::COMPACT), g.dp(space::PANEL));
            g.text(R::new(rr.l, rr.t, lbl_r, rr.t + lab), &gs.label, Font::Small, g.th.dim);
            g.text_right(R::new(rhs_l, rr.t, rr.r, rr.t + lab), &gs.right, Font::Small, g.th.dim);
            buffers.draw(g, R::new(rr.l, rr.t + lab + g.px(2.0), rr.r, rr.b), &gs.series, gs.shade, gs.ymax, true, PlotLook::Main, gs.tag);
        };
        match it.layout {
            GLayout::Single => one(&it.graphs[0], r),
            GLayout::Stack => {
                let h1 = (r.h() as f32 * 0.62) as i32;
                one(&it.graphs[0], R::new(r.l, r.t, r.r, r.t + h1 - gap / 2));
                if let Some(g2) = it.graphs.get(1) {
                    one(g2, R::new(r.l, r.t + h1 + gap / 2, r.r, r.b));
                }
            }
            GLayout::Grid => {
                let n = it.graphs.len() as i32;
                let rows = (n + 1) / 2;
                let (cw, ch) = ((r.w() - gap) / 2, (r.h() - gap * (rows - 1)) / rows);
                for (i, gs) in it.graphs.iter().enumerate() {
                    let (cx, cy) = (r.l + (i as i32 % 2) * (cw + gap), r.t + (i as i32 / 2) * (ch + gap));
                    one(gs, R::new(cx, cy, cx + cw, cy + ch));
                }
            }
            GLayout::Tiles => {
                // подпись одна на всю сетку, у плиток её нет: иначе на 32 процессорах от графика ничего не останется
                let lab = g.px(18.0);
                let head = it.graphs.first();
                let left_s = head.map_or("", |h| h.label.as_str());
                let right_s = head.map_or("", |h| h.right.as_str());
                let left_w = g.text_w(left_s, Font::Small) + g.dp(space::TIGHT);
                let right_w = g.text_w(right_s, Font::Small) + g.dp(space::TIGHT);
                let (lbl_r, rhs_l) = split_header(r.l, r.r, left_w, right_w, g.dp(space::COMPACT));
                g.text(R::new(r.l, r.t, lbl_r, r.t + lab), left_s, Font::Small, g.th.dim);
                g.text_right(R::new(rhs_l, r.t, r.r, r.t + lab), right_s, Font::Small, g.th.dim);
                if !it.legend.is_empty() {
                    let mut x = r.l + left_w + g.dp(space::CONTROL);
                    let max_x = rhs_l - g.dp(space::COMPACT);
                    let sw = g.dp(space::COMPACT).max(4);
                    let sw_y = r.t + (lab - sw) / 2;
                    // Линии плиток ядер на большой диаграмме все синие (как в Windows 11), поэтому образцы легенды
                    // тоже синие; различие P/E/LP несут метки на плитках и текст легенды, а не цвет.
                    let legend_ink = plot_line(g.th.dark);
                    for &(_, text) in &it.legend {
                        if x + sw + g.dp(space::TIGHT) + g.px(18.0) > max_x {
                            break;
                        }
                        g.fill(R::new(x, sw_y, x + sw, sw_y + sw), legend_ink);
                        let tx = x + sw + g.dp(space::TIGHT);
                        let tr = (tx + g.text_w(text, Font::Small) + g.px(2.0)).min(max_x);
                        g.text(R::new(tx, r.t, tr, r.t + lab), text, Font::Small, g.th.dim);
                        x = tr + g.dp(space::CONTROL);
                    }
                }
                let area = R::new(r.l, r.t + lab + g.px(2.0), r.r, r.b);
                let n = it.graphs.len() as i32;
                let tgap = g.dp(space::TIGHT);
                let cols = tile_cols(n, area.w(), area.h());
                let rows = (n + cols - 1) / cols;
                let (cw, ch) = ((area.w() - tgap * (cols - 1)) / cols, (area.h() - tgap * (rows - 1)) / rows);
                for (i, gs) in it.graphs.iter().enumerate() {
                    let (cx, cy) = (area.l + (i as i32 % cols) * (cw + tgap), area.t + (i as i32 / cols) * (ch + tgap));
                    buffers.draw(g, R::new(cx, cy, cx + cw, cy + ch), &gs.series, gs.shade, gs.ymax, false, PlotLook::Main, gs.tag);
                }
            }
        }
    }

}

/// Free memory is the unassigned fraction. Reserve physical pixels for gaps
/// before rounding the cumulative widths so even a thin segment stays visible.
fn composition_spans(bar: R, segs: &[(f32, Rgb)], free: Rgb, mut paint: impl FnMut(R, Rgb)) {
    let gap = DIVIDER_PX;
    let rest = 1.0 - segs.iter().map(|s| s.0).sum::<f32>();
    let parts = segs.iter().copied().filter(|s| s.0 > 0.0)
        .chain((rest > f32::EPSILON).then_some((rest, free)));
    let count = parts.clone().count() as i32;
    let width = bar.w() - (count - 1) * gap;
    if width < count { return; }
    let (mut used, mut fraction) = (0, 0.0);
    for (i, (share, color)) in parts.enumerate() {
        let i = i as i32;
        fraction += share;
        let remaining = count - i - 1;
        let end = if remaining == 0 { width } else {
            ((width as f32 * fraction).round() as i32).clamp(used + 1, width - remaining)
        };
        let x = bar.l + i * gap;
        paint(R::new(x + used, bar.t, x + end, bar.b), color);
        used = end;
    }
}

#[test]
fn composition_keeps_one_pixel_between_visible_parts() {
    let ink = Rgb(20, 30, 40);
    let free = Rgb(60, 70, 80);
    for width in [100, 125, 150, 200] {
        let bar = R::new(5, 0, 5 + width, 20);
        let mut spans = vec![];
        let parts = [(0.2, ink), (0.0, ink), (0.001, ink), (0.3, ink)];
        composition_spans(bar, &parts, free, |r, color| spans.push((r, color)));
        assert_eq!(spans.len(), 4);
        assert_eq!(spans[0].0.l, bar.l);
        assert_eq!(spans[1].0.w(), 1);
        assert_eq!((spans[3].0.r, spans[3].1), (bar.r, free));
        assert!(spans.windows(2).all(|s| s[1].0.l - s[0].0.r == 1));
        spans.clear();
        composition_spans(bar, &[(1.0, ink)], free, |r, color| spans.push((r, color)));
        assert!(spans == [(bar, ink)]);
    }
}

pub struct GraphSpec<'a> {
    pub label: String,
    pub right: String,
    pub series: Vec<(&'a VecDeque<f32>, Rgb)>,
    /// Слой одной заливкой под линиями: время ядра у ЦП («Показать время ядра»).
    pub shade: Option<(&'a VecDeque<f32>, Rgb)>,
    pub ymax: f32,
    /// Необязательная метка типа ядра в левом верхнем углу плитки («P», «E», «LP»).
    pub tag: Option<&'static str>,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum GLayout {
    Single,
    Stack,
    Grid,
    /// Плитки одного размера под общей подписью: по графику на логический процессор.
    Tiles,
}
