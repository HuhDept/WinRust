use crate::{app::*, data::*, model::*, ui::*};
use tok::{diameter, space};
use super::{agg_text, draw_table_vbar, draw_vbar};
use super::graph::{WIN_BLUE_DARK, WIN_BLUE_LIGHT};

/// Подложка выбранной/наведённой строки по пиксельному замеру 24H2 (спецификация §5.4):
/// отступ 1 px от левого края области, без вертикального отступа (пилюля занимает всю полосу строки), радиус ~5.
const ROW_PILL_X: f64 = 1.0;
const ROW_PILL_Y: f64 = 0.0;
const ROW_PILL_RADIUS: f64 = 5.0;

fn has_icon(page: Page, row: &Row) -> bool {
    row.icon_path.is_some() || page == Page::Processes || (page == Page::Users && row.depth > 0)
}

/// Where the text of the first column starts, from the left edge of its cell. Processes/Users резервируют
/// колонку шеврона (x≈+15) и значок 16 px (x≈+23..39), поэтому текст начинается с x+51 (замер 24H2 §5.3);
/// каждый уровень вложенности добавляет 22 DIP. Остальные страницы: значок с x+12, текст с x+35.
pub fn name_x(g: &G, page: Page, row: &Row) -> i32 {
    let lead = g.dp(space::COMPACT) + g.dp(space::TIGHT);
    if matches!(page, Page::Processes | Page::Users) {
        return lead + row.depth as i32 * g.px(22.0) + g.px(16.0) + g.px(16.0) + g.px(7.0);
    }
    lead + row.depth as i32 * g.px(22.0) + if has_icon(page, row) { g.px(16.0) + g.px(7.0) } else { 0 }
}

// Keep the arrow on the label's line. Numeric totals retain the full width above it.
fn header_label(g: &G, mut r: R, col: &Col, font: Font, color: Rgb, sorted: Option<bool>) {
    if let Some(desc) = sorted {
        let gap = g.dp(space::TIGHT);
        let slot = g.dp(space::PANEL).min(r.w().max(0));
        let end = (r.r - slot - gap).max(r.l);
        let right = if col.align == Align::Right { end } else { (r.l + g.text_w(col.title, font)).min(end) };
        let x = (right + gap).min(r.r - slot);
        g.glyph(R::new(x, r.t, x + slot, r.b), if desc { '\u{E70D}' } else { '\u{E70E}' }, color, true);
        r.r = end;
    }
    if r.w() <= 0 { return; }
    match col.align {
        Align::Left => g.text(r, col.title, font, color),
        Align::Right => g.text_right(r, col.title, font, color),
    }
}

impl App {
    // ---------------- боковая панель ----------------
    pub fn draw_nav(&self, g: &G, ui: &Ui, lay: &Lay) {
        let th = g.th;
        if !g.shown(lay.nav) {
            return;
        }
        let dark = th.dark && !th.contrast;
        g.fill(lay.nav, th.sidebar);
        let hover = if dark { th.sidebar.lerp(th.text, 0.045) }
            else if th.contrast { th.hover }
            else { th.sidebar.lerp(th.text, tok::surface::ROW_HOVER) };
        // Кнопка-гамбургер 36×36 в верхней части панели (y52–88), подложка наведения — радиус 8.
        if ui.hit == Hit::NavToggle {
            g.round(lay.nav_toggle, g.dp(diameter::GROUP), hover, None);
        }
        g.glyph(lay.nav_toggle, '\u{E700}', th.text, false);
        // Выбранная плитка — белое ~6 % поверх `#202020` (= `#2D2D2D`), радиус 8 (спецификация §4).
        let sel_bg = if dark { th.sidebar.lerp(th.text, 0.06) } else { th.sel };
        let idle_ink = if dark { WIN11_NAV_INK } else { th.text };
        for (i, &r) in lay.nav_items.iter().enumerate() {
            let (page, icon, label) = NAV[i];
            let sel = page == ui.page;
            let bg = if sel && th.contrast { th.sel }
                else if sel { sel_bg }
                else if ui.hit == Hit::Nav(i) { hover }
                else { th.sidebar };
            if bg != th.sidebar {
                g.round(r, g.dp(diameter::GROUP), bg, None); // радиус 8 (диаметр 16)
            }
            if sel && !th.contrast {
                // Короткая синяя полоска 3×16 у левого края плитки (x12..15 при плитке с x16) — индикатор `#4CC2FF`.
                let bw = g.px(3.0).max(2);
                let bh = g.px(16.0).max(bw * 5);
                let cy = (r.t + r.b) / 2;
                let bar = R::new(r.l, cy - bh / 2, r.l + bw, cy + bh / 2);
                g.round(bar, bw, if th.dark { WIN_BLUE_DARK } else { WIN_BLUE_LIGHT }, None);
            }
            let ink = if th.contrast && sel { th.on_accent } else if sel { th.text } else { idle_ink };
            if ui.nav_open {
                // Значок 16 px по центру слота x+0..+30 (центр 31), подпись 14 Regular с x+41 (= x57).
                let ir = R::new(r.l + g.px(4.0), r.t, r.l + g.px(34.0), r.b);
                g.glyph(ir, icon, ink, false);
                g.text(R::new(r.l + g.px(45.0), r.t, r.r - g.px(4.0), r.b), label, Font::Ui, ink);
            } else {
                g.glyph(r, icon, ink, false);
            }
        }
    }

    // ---------------- командная строка под капшеном ----------------
    pub fn draw_band(&self, g: &G, ui: &Ui, d: &Data, lay: &Lay) {
        let th = g.th;
        if !g.shown(lay.band) {
            return;
        }
        // Верхние 48 DIP по всей ширине окна — капшен (`#202020`); ниже командная строка на фоне страницы `#191919`,
        // снизу 1 px `#2C2C2C` (спецификация §3).
        let cap_h = g.px(crate::draw::CAPTION_H).min(lay.band.b);
        g.fill(R::new(0, 0, lay.client.r, cap_h), th.sidebar);
        g.fill(R::new(lay.band.l, cap_h, lay.band.r, lay.band.b), th.bg);
        g.fill(R::new(lay.band.l, lay.band.b - DIVIDER_PX, lay.band.r, lay.band.b), th.divider);
        // Заголовок страницы — 14 Semibold, x = content + 17, по центру командной строки (y56..88).
        g.text(lay.title, page_title(ui.page), Font::Title, th.text);
        // Разделители групп команд: 1×32 `#2C2C2C` после «Запустить новую задачу» и перед «…».
        for w in lay.buttons.windows(2) {
            let (a, b) = (&w[0], &w[1]);
            if a.1 == Btn::RunTask || b.1 == Btn::More {
                let x = (a.0.r + b.0.l) / 2;
                g.vline(x, a.0.t, a.0.b, th.divider);
            }
        }
        for (r, btn, label, glyph) in &lay.buttons {
            let enabled = self.btn_enabled(ui, d, *btn);
            let hov = enabled && ui.hit == Hit::Button(*btn);
            if hov {
                // Наведение: скруглённая подложка радиуса 6, белое ~6 % поверх `#191919`.
                g.round(*r, g.dp(diameter::CONTROL), th.bg.lerp(th.text, 0.06), None);
            }
            let c = if enabled { th.text } else { th.disabled };
            if r.w() <= g.px(ICON_BTN_W) {
                g.glyph(*r, *glyph, c, false); // «…» — по центру квадратной кнопки 36×32
            } else {
                // Значок 16 px с отступом 10–12 px от левого края, подпись 12 Regular с x+36 (зазор ~4–8 px).
                let gr = R::new(r.l + g.px(6.0), r.t, r.l + g.px(30.0), r.b);
                g.glyph(gr, *glyph, if enabled && *btn == Btn::Efficiency { th.good } else { c }, false);
                g.text(R::new(r.l + g.px(36.0), r.t, r.r - g.px(8.0), r.b), label, Font::Small, c);
            }
        }
    }

    // ---------------- таблица ----------------
    pub fn draw_table(&self, g: &G, ui: &Ui, d: &Data, lay: &Lay) {
        let th = g.th;
        let page = ui.page;
        let cols = columns(page);
        let xs = &lay.col_x;
        let area = lay.rows_area;
        // Двухстрочная шапка с агрегатами — у «Процессов» и «Пользователей»; у «Подробностей» своя плотная сетка.
        let totals = matches!(page, Page::Processes | Page::Users);
        let details = page == Page::Details;

        // шапка
        let sort = ui.sort_of(page);
        // the first column last and over the others: they slide under it (see `app::hscroll`)
        g.clip(R::new(lay.pin, lay.header.t, lay.header.r, lay.header.b));
        for (i, &n) in lay.cols.iter().enumerate().skip(1).chain(lay.cols.iter().enumerate().take(1)) {
            if i == 0 {
                g.clip(lay.header);
            }
            let c = &cols[n];
            let cell = R::new(xs[i], lay.header.t, if i == 0 { lay.pin } else { xs[i + 1] }, lay.header.b);
            if !g.shown(cell) {
                continue;
            }
            // Шапка в Windows 11 однотонная `#191919`: тепловой заливки нет, при наведении — лёгкая подложка.
            let hov = ui.hit == Hit::Header(i);
            let back = if hov && !th.contrast { th.hover } else { th.bg };
            g.fill(cell, back);
            let dim = th.dim.readable_on(back);
            let ink = th.text.readable_on(back);
            let pad = g.dp(space::COMPACT);
            let label = if totals {
                // Агрегат занимает верхние 28 px (y103–117 на эталоне), подпись 12 Regular — нижние (y128–139).
                R::new(cell.l + pad + if i == 0 { g.px(8.0) } else { 0 }, cell.t + g.px(32.0), cell.r - pad, cell.b - g.px(2.0))
            } else {
                R::new(cell.l + pad + if i == 0 { g.px(4.0) } else { 0 }, cell.t + g.px(1.0), cell.r - pad, cell.b - g.px(1.0))
            };
            if totals && let Some(m) = c.metric {
                let val = R::new(label.l, cell.t + g.px(5.0), label.r, cell.t + g.px(25.0));
                if sort.0 == n {
                    // Шеврон направления сортировки стоит слева от числа агрегата (как в 24H2).
                    let cw = g.px(14.0);
                    g.glyph(R::new(val.l, val.t, val.l + cw, val.b), if sort.1 { '\u{E70D}' } else { '\u{E70E}' }, th.dim, true);
                    g.text_right(R::new(val.l + cw, val.t, val.r, val.b), &agg_text(d, m), Font::Agg, ink);
                } else {
                    g.text_right(val, &agg_text(d, m), Font::Agg, ink);
                }
                header_label(g, label, c, Font::Small, dim, None);
            } else {
                // Подписи колонок — 12 Regular `#CDCDCD`; шеврон сортировки — рядом с подписью.
                header_label(g, label, c, Font::Small, dim, (sort.0 == n).then_some(sort.1));
            }
            if i > 0 && !details {
                // Вертикальные линии шапки `#2D2D2D`: у двухстрочной шапки с отступом 4 DIP сверху до низа.
                g.vline(cell.l, lay.header.t + if totals { g.px(4.0) } else { 0 }, lay.header.b, th.border);
            }
        }
        g.unclip();
        if !details {
            g.hline(lay.header.l, lay.header.r, lay.header.b - 1, th.border);
        }
        // граница, под которой курсор (или которую тянут): тонкая линия акцентом
        if let Some(x) = match ui.hit { Hit::ColResize(i) => lay.border(i), _ => None } {
            g.vline(x - 1, lay.header.t, lay.header.b, th.accent);
        }
        // where the dragged column would land
        if let Some(x) = self.drop_line(ui, lay) {
            g.fill(R::new(x - g.px(2.0), lay.header.t, x + g.px(1.0), lay.header.b), th.accent);
        }

        // строки
        let row_h = lay.row_h.max(1);
        // Сетка «Подробностей»: вертикали `#3B3B3B` на границах всех колонок от первой строки до низа области (спецификация §6).
        if details {
            g.with_clip(area, || {
                for i in 1..lay.cols.len() {
                    let x = xs[i];
                    if x > lay.pin && x < area.r {
                        g.vline(x, area.t, area.b, WIN11_GRID);
                    }
                }
            });
        }
        let body_font = if details { Font::Small } else { Font::Compact };
        // three times over the rows: what is behind the cells, the columns that slide, then the first column over them
        for (pass, i) in (0..3).flat_map(|p| looks::rows_shown(ui, area, row_h).map(move |i| (p, i))) {
            g.clip(match pass { 0 => area, 1 => R::new(lay.pin, area.t, area.r, area.b), _ => R::new(area.l, area.t, lay.pin.min(area.r), area.b) });
            let (row, y) = (&ui.rows[i], area.t + i as i32 * row_h - ui.scroll as i32);
            if !g.shown(R::new(area.l, y, area.r, y + row_h)) {
                continue;
            }
            if row.header && pass > 0 {
                continue;
            }
            if row.header {
                // a section heading: the name over the whole row, no cells. In Windows 11 it is primary-text semibold, not accent blue.
                g.fill(R::new(area.l, y, area.r, y + row_h), th.bg);
                g.text(R::new(xs[0] + g.px(12.0), y, area.r, y + row_h), row.cells.first().map_or("", String::as_str), Font::Group, th.text);
                continue;
            }
            let selected = ui.sel.as_deref() == Some(row.key.as_str());
            let hovered = matches!(ui.hit, Hit::Row(j) | Hit::Chevron(j) if j == i);
            let base = if selected { th.sel } else if hovered { th.hover } else { th.bg };
            // Общая для проходов геометрия «пилюли»: фон строки, рамка фокуса и тепловые ячейки держатся её границ.
            let row_right = xs[lay.cols.len()].min(area.r);
            let (pill_x, pill_y) = (g.px(ROW_PILL_X), g.px(ROW_PILL_Y));
            let pill = R::new(area.l + pill_x, y + pill_y, row_right - pill_x, y + row_h - pill_y);
            if pass == 0 {
                // Обычные строки уже лежат на заливке фона страницы; подложка нужна только выбранной/наведённой строке.
                if selected || hovered {
                    g.round(pill, g.px(ROW_PILL_RADIUS * 2.0), base, None);
                }
                continue;
            }
            if pass == 2 && selected && ui.row_focus {
                g.unclip();
                let focus_ink = if th.dark { WIN_BLUE_DARK } else { WIN_BLUE_LIGHT };
                g.with_clip(area, || g.round_frame(pill, g.px(ROW_PILL_RADIUS * 2.0), focus_ink, g.px(1.0).max(1)));
                g.clip(R::new(area.l, area.t, lay.pin.min(area.r), area.b));
            }
            for (i, &ci) in lay.cols.iter().enumerate().filter(|x| (x.0 == 0) == (pass == 2)) {
                let c = &cols[ci];
                let cell = R::new(xs[i], y, if i == 0 { lay.pin } else { xs[i + 1] }, y + row_h);
                if !g.shown(cell) {
                    continue;
                }
                let mut tc = th.text.readable_on(base);
                if let Some(Some((v, scale))) = row.heat.get(ci).filter(|_| !th.contrast) {
                    let h = heat(&th, *v, *scale);
                    // Замер спецификации: тепловая ячейка в выбранной строке `#1B2E48` — белое ~4.5% поверх `#11243E`.
                    let back = if selected { h.lerp(th.text, 0.045) } else if hovered { h.lerp(th.text, 0.03) } else { h };
                    // Внутри пилюли тепловая ячейка не должна вылезать за её верх/низ и скруглённые края.
                    let heat_r = if selected || hovered {
                        R::new(cell.l.max(pill.l), cell.t.max(pill.t), cell.r.min(pill.r), cell.b.min(pill.b))
                    } else {
                        cell
                    };
                    g.fill(heat_r, back);
                    tc = if *v < 0.05 { th.dim } else { th.text }.readable_on(back);
                }
                let text = row.cells.get(ci).map(String::as_str).unwrap_or("");
                let inner = R::new(cell.l + g.dp(space::COMPACT), cell.t, cell.r - g.dp(space::COMPACT), cell.b);
                if ci == 0 {
                    let sz = if page == Page::Users { g.px(24.0) } else { g.px(16.0) };
                    let ico = row.icon_path.as_deref().map_or(0, |p| d.res.icon(p));
                    let ico = if ico != 0 { ico } else { d.res.generic_icon };
                    if matches!(page, Page::Processes | Page::Users) {
                        // Шеврон раскрытия 9–10 px по центру x+15 (x258–270 на эталоне), значок 16 px в x+23..39.
                        if row.expandable {
                            let cx = cell.l + g.px(15.0);
                            g.glyph(R::new(cx - g.px(8.0), y, cx + g.px(8.0), y + row_h), if row.expanded { '\u{E70D}' } else { '\u{E76C}' }, th.dim.readable_on(base), true);
                        }
                        if has_icon(page, row) {
                            g.icon(ico, cell.l + g.px(23.0), y + (row_h - sz) / 2, sz);
                        }
                    } else if has_icon(page, row) {
                        g.icon(ico, cell.l + g.px(12.0), y + (row_h - sz) / 2, sz);
                    }
                    g.text(R::new(cell.l + name_x(g, page, row), y, inner.r, y + row_h), text, body_font, tc);
                } else if page == Page::Processes && ci == cols.len() - 1 && row.sev > 0 {
                    let col = match row.sev {
                        3 => th.bad,
                        2 => th.warn,
                        _ => th.dim,
                    };
                    g.text(inner, text, body_font, col.readable_on(base));
                } else if c.align == Align::Right {
                    g.text_right(inner, text, body_font, tc);
                } else {
                    g.text(inner, text, body_font, tc);
                }
            }
            if !details {
                for i in (1..lay.cols.len()).filter(|_| pass == 1) {
                    if cols[lay.cols[i]].metric.is_some() || cols[lay.cols[i - 1]].metric.is_some() {
                        // Линии между метриками прячем внутри пилюли по вертикали, чтобы они не пересекали её отступы.
                        let (vy0, vy1) = if selected || hovered { (pill.t, pill.b) } else { (y, y + row_h) };
                        g.vline(xs[i], vy0, vy1, th.border);
                    }
                }
            }
        }
        g.unclip();

        if ui.rows.is_empty() {
            let ticks = if page == Page::Startup { u32::from(d.startup.is_some()) } else { d.ticks }; // it has a reading of its own
            let msg = empty_table_msg(page, ticks, &ui.search);
            g.text_center(R::new(area.l, area.t + g.px(30.0), area.r, area.t + g.px(70.0)), msg, Font::Ui, th.dim);
        }

        // полоса прокрутки: жёлоб 17 DIP `#171717` с тонким бегунком `#959595` (спецификация §5.6)
        let content = ui.rows.len() as f64 * row_h as f64;
        let gutter = lay.body.r - lay.rows_area.r;
        if gutter > 0 && !th.contrast {
            g.fill(R::new(lay.rows_area.r, lay.rows_area.t, lay.body.r, lay.rows_area.b), WIN11_GUTTER);
            draw_table_vbar(g, lay.vbar, gutter, content, ui.scroll, ui.drag.is_some() || ui.hit == Hit::VBar);
        } else {
            draw_vbar(g, lay.vbar, content, ui.scroll, ui.drag.is_some() || ui.hit == Hit::VBar);
        }
        crate::app::draw_bar(g, lay, ui.hscroll, ui.hdrag.is_some() || ui.hit == Hit::HBar);
    }
}

fn empty_table_msg(page: Page, ticks: u32, search: &str) -> &'static str {
    if !search.is_empty() {
        tr!("rtaskmgr.nothing_found")
    } else if ticks == 0 && matches!(page, Page::Processes | Page::Users | Page::Details | Page::Services | Page::Startup) {
        tr!("rtaskmgr.loading")
    } else {
        tr!("rtaskmgr.no_data")
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::draw::{ROW_H, header_h_for, row_h_for};

    #[test]
    fn page_row_density_matches_windows_11() {
        // Замеры 24H2: Processes 28 px строки / 50 px шапка, Details 19 / 26, Users и Startup 40.
        assert_eq!(row_h_for(Page::Processes), 28.0);
        assert_eq!(row_h_for(Page::Details), 19.0);
        assert_eq!(row_h_for(Page::Users), 40.0);
        assert_eq!(header_h_for(Page::Processes), 50.0);
        assert_eq!(header_h_for(Page::Details), 26.0);
        assert_eq!(row_h_for(Page::Services), ROW_H);
        assert!(row_h_for(Page::Processes) < header_h_for(Page::Processes));
    }

    #[test]
    fn empty_table_msg_shows_loading_only_before_first_tick_on_live_pages() {
        for page in [Page::Processes, Page::Users, Page::Details, Page::Services, Page::Startup] {
            assert_eq!(empty_table_msg(page, 0, ""), "Загрузка…");
            assert_eq!(empty_table_msg(page, 1, ""), "Нет данных");
            assert_eq!(empty_table_msg(page, 0, "abc"), "Ничего не найдено");
            assert_eq!(empty_table_msg(page, 1, "abc"), "Ничего не найдено");
        }
        for page in [Page::History, Page::Rules, Page::Boost] {
            assert_eq!(empty_table_msg(page, 0, ""), "Нет данных");
            assert_eq!(empty_table_msg(page, 1, ""), "Нет данных");
            assert_eq!(empty_table_msg(page, 0, "abc"), "Ничего не найдено");
            assert_eq!(empty_table_msg(page, 1, "abc"), "Ничего не найдено");
        }
    }

    #[test]
    fn initial_frame_before_first_tick_builds_every_page_safely() {
        let d = Data::new(crate::store::Settings::default());
        assert_eq!(d.ticks, 0);
        let expanded = std::collections::HashSet::new();
        for page in [Page::Processes, Page::Users, Page::Details, Page::Services] {
            let ctx = BuildCtx { page, search: "", expanded: &expanded, sort: default_sort(page) };
            assert!(build_rows(&d, &ctx).is_empty(), "{page:?}");
        }
        let boost = BuildCtx { page: Page::Boost, search: "", expanded: &expanded, sort: default_sort(Page::Boost) };
        assert!(!build_rows(&d, &boost).is_empty());
        for page in [Page::Startup, Page::History, Page::Rules] {
            let ctx = BuildCtx { page, search: "", expanded: &expanded, sort: default_sort(page) };
            let _ = build_rows(&d, &ctx);
        }
        let items = crate::draw::perf_items(&d);
        assert!(items.len() >= 2);
        assert!(!d.hints().is_empty());
    }
}
