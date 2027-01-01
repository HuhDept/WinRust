use std::ptr::null;
use winapi::shared::windef::HWND;
use super::{*, form::form_column};

/// Asks for the paint that found the state in use.
pub const REPAINT_TIMER: usize = 78;
pub const TOAST_TIMER: usize = 79;

/// A button of the header without its label: only the icon, the label is its tooltip.
pub const ICON_BTN_W: f64 = tok::nav::ICON_SLOT as f64;

/// The header's buttons lose their labels from the left until together they fit in `room`, so that they never reach the search.
fn fit_buttons(widths: &mut [i32], icon: i32, room: i32) {
    for i in 0..widths.len() {
        if widths.iter().sum::<i32>() <= room {
            return;
        }
        widths[i] = widths[i].min(icon);
    }
}

/// Плитка навигации (DIP×DPI): 36 px высотой с шагом 40 начиная с y94; «Параметры» прижаты к низу окна.
/// Раскрытая панель: x16..nav_w-5 (синяя полоска 3 px стоит слева в x12..15); свёрнутая: x12..48.
fn nav_item_rect(g: &G, open: bool, i: usize, h: i32) -> R {
    let dp = |v: i32| g.dp(v);
    let (l, r) = if open { (dp(4), dp(NAV_W_OPEN as i32) - dp(5)) } else { (dp(12), dp(12 + 36)) };
    if NAV[i].0 == Page::Settings {
        // «Параметры» прижаты к нижнему краю: плитка y h-40..h-4 (на эталоне 676–712 при высоте 716).
        let b = h - dp(4);
        return R::new(l, b - dp(NAV_ITEM_H), r, b);
    }
    // Верхняя группа: 7 родных страниц Windows 11, затем дополнительные страницы WinRust (Insights, Rules, Boost).
    let slot = match i { 0..=8 => i, _ => i - 1 } as i32;
    let y = dp(NAV_TOP) + slot * dp(NAV_ITEM_STEP);
    R::new(l, y, r, y + dp(NAV_ITEM_H))
}

/// Поле поиска в капшене: 353×32 DIP (y8..40), по центру между заголовком окна и кнопками капшена,
/// с небольшим сдвигом влево, как в Windows 11 (центр поля ≈ x517 при окне 1066) — спецификация §2.3.
fn caption_search_rect(g: &G, w: i32, has_search: bool) -> R {
    if !has_search {
        return R::new(0, 0, 0, 0);
    }
    let px = |v: f64| g.px(v);
    let btns_l = winrust_common::ui::chrome::buttons(w, g.dpi()).into_iter().map(|(_, r)| r.left).min().unwrap_or(w);
    let left_zone = px(142.0);
    let avail = btns_l - left_zone - px(12.0);
    // На узком окне поле поиска сжимается пропорционально (эталон 24H2: 353 px при 1066, 287 px при 860).
    let sw = px(SEARCH_BOX_W).min((w as f64 * 0.34).round() as i32).min(avail);
    if sw < px(80.0) {
        return R::new(0, 0, 0, 0);
    }
    let cx = (left_zone + btns_l) / 2 - px(16.0);
    let l = (cx - sw / 2).clamp(left_zone, (btns_l - px(12.0) - sw).max(left_zone));
    R::new(l, px(8.0), l + sw, px(40.0))
}

impl App {
    // ================= раскладка =================
    pub fn compute_layout(&self, g: &G, ui: &Ui, d: &Data, w: i32, h: i32) -> Lay {
        let s = g.s;
        let px = |v: f64| (v * s).round() as i32;
        let dp = |v| g.dp(v);
        use tok::space;
        let nav_w = px(if ui.nav_open { NAV_W_OPEN } else { NAV_W });
        let nav = R::new(0, 0, nav_w, h);
        let nav_toggle = frame::toggle(g.dpi());
        let nav_items = (0..NAV.len()).map(|i| nav_item_rect(g, ui.nav_open, i, h)).collect();
        // Панель навигации занимает всю левую полосу (фон `#202020`), полоса страницы начинается с x = nav_w без
        // дополнительного разделителя — граница только по смене фона (спецификация §4).
        let band = R::new(nav_w, 0, w, px(BAND_H));
        let body = R::new(band.l, band.b, w, h);
        let inset = dp(space::PAGE);
        let left = if matches!(ui.page, Page::Insights | Page::Settings | Page::Boost) { form_column(g, body).l } else { band.l + px(17.0) };
        // Командная строка под капшеном 48 px: кнопки 32 px в полосе y56–88 (спецификация §3).
        let top = px(CAPTION_H + 8.0);
        let bottom = top + dp(tok::FIELD_H);
        let gap = dp(space::CONTROL);
        let btn_gap = dp(space::COMPACT);
        // кнопки справа налево
        let mut buttons = vec![];
        let mut right = band.r - px(8.0);
        // like Windows' own: with Explorer selected on "Processes" the button restarts it instead of taking the desktop away
        let restart = ui.page == Page::Processes && ui.sel.as_ref().and_then(|k| ui.rows.iter().find(|r| &r.key == k)).is_some_and(crate::restart::offered);
        let mut all = if ui.page == Page::Boost { vec![] } else { page_buttons(ui.page) };
        // На узком окне Win11 убирает кнопку «Экономичный режим» (эталон 860: Run new task, End task, …).
        if w < px(960.0) {
            all.retain(|b| b.0 != Btn::Efficiency);
        }
        if let Some(b) = all.iter_mut().find(|b| restart && b.0 == Btn::EndTask) {
            *b = (Btn::Restart, crate::restart::label(), '\u{E72C}');
        }
        let icon_w = px(ICON_BTN_W);
        let mut widths: Vec<i32> = all.iter().map(|b| if b.1.is_empty() { icon_w } else { g.text_w(b.1, Font::Small) + px(46.0) }).collect();
        let title_w = g.text_w(page_title(ui.page), Font::Title) + dp(space::TIGHT);
        let room = right - (left + title_w) - gap - btn_gap * all.len() as i32;
        fit_buttons(&mut widths, icon_w, room);
        for ((btn, label, glyph), bw) in all.into_iter().zip(widths).rev() {
            let r = R::new(right - bw, top, right, bottom);
            buttons.push((r, btn, label, glyph));
            right -= bw + btn_gap;
        }
        buttons.reverse();
        let title_end = (left + title_w + dp(space::CONTROL)).min(buttons.first().map_or(band.r, |b| b.0.l - gap));
        let title = R::new(left, top, title_end, bottom);
        // Поиск — постоянное скруглённое поле 353×32 в центре капшена (спецификация §2.3), а не растущая кнопка в командной строке.
        let cue_w = g.text_w(search_placeholder(), Font::Ui);
        let search = caption_search_rect(g, w, ui.page_has_search());
        let search_cue = search_cue_for_width(search.w(), cue_w, s, lang!());
        let mut lay = Lay {
            client: R::new(0, 0, w, h),
            nav,
            nav_toggle,
            nav_items,
            band,
            title,
            search,
            search_cue,
            buttons,
            body,
            header: R::new(0, 0, 0, 0),
            rows_area: R::new(0, 0, 0, 0),
            row_h: px(ROW_H),
            cols: vec![],
            col_x: vec![],
            col_w: vec![],
            hmax: 0,
            pin: 0,
            vbar: R::new(0, 0, 0, 0),
            perf_list: R::new(0, 0, 0, 0),
            perf_items: vec![],
            perf_main: R::new(0, 0, 0, 0),
            content_h: 0.0,
            perf_last_bottom: 0,
            perf_hmax: 0,
            form_rows: vec![],
            speed: vec![],
            run_panel: R::new(0, 0, 0, 0),
            run_label: R::new(0, 0, 0, 0),
            run_input: R::new(0, 0, 0, 0),
            run_ok: R::new(0, 0, 0, 0),
            run_cancel: R::new(0, 0, 0, 0),
            run_browse: R::new(0, 0, 0, 0),
        };
        if ui.has_table() {
            let cols = columns(ui.page);
            let hh = px(header_h_for(ui.page));
            lay.header = R::new(body.l, body.t, body.r, body.t + hh);
            lay.rows_area = R::new(body.l, body.t + hh, body.r, body.b);
            lay.cols = order::shown(&order::whole(d.cfg.cols.get(&(ui.page as usize)), cols.len()));
            let rh = px(row_h_for(ui.page));
            lay.row_h = rh;
            // Keep the scrollbar strip out of the last cell and the last row.
            // Resolve both directions together, since one bar can require the other.
            let strip = dp(tok::scrollbar::HIT_WIDTH);
            let height = ui.rows.len() as i32 * rh;
            let fixed: i32 = lay.cols.iter().map(|&i| px(col_width(&d.cfg, ui.page, i, cols[i].w))).sum();
            let min_flex = px(140.0);
            let min_w = fixed + if lay.cols.iter().any(|&i| cols[i].w == 0.0) { min_flex } else { 0 };
            let needs_v = height > lay.rows_area.h() - if min_w > body.w() { strip } else { 0 };
            // Жёлоб вертикальной полосы прокрутки — 17 DIP (`#171717`, спецификация §5.6); в контрастной теме — прежняя узкая полоса.
            let vstrip = if !needs_v { 0 } else if g.th.contrast { strip } else { px(SCROLL_GUTTER_W).max(strip) };
            let right = body.r - vstrip;
            let rest = (right - body.l - fixed).max(min_flex);
            lay.col_w = lay.cols.iter().map(|&i| if cols[i].w == 0.0 { rest } else { px(col_width(&d.cfg, ui.page, i, cols[i].w)) }).collect();
            (lay.col_x, lay.hmax) = hscroll::borders(body.l, right, &lay.col_w, ui.hscroll as i32);
            lay.pin = body.l + lay.col_w.first().copied().unwrap_or(0);
            lay.header.r = right;
            lay.rows_area.r = right;
            if lay.hmax > 0 { lay.rows_area.b -= strip; }
            lay.vbar = lay.rows_area;
            lay.content_h = height as f64;
        }
        match ui.page {
            Page::Performance => {
                // «Сводка графиков»: список ресурсов убран, график занимает всю страницу
                if d.cfg.summary {
                    lay.perf_list = R::new(body.l, body.t, body.l, body.b);
                    lay.perf_main = R::new(body.l + inset, body.t + px(8.0), body.r - inset, body.b - px(8.0));
                } else {
                    let list_w = dp(PERF_LIST_W);
                    lay.perf_list = R::new(body.l, body.t, body.l + list_w, body.b);
                    // Карточки: 204 px шириной (x253–456 при content x249), 60 DIP для двух строк и 66 для трёх,
                    // без зазора между соседними — шаг 60/66 px (спецификация §8.1). При нехватке места сжимаются.
                    let kinds = perf_kinds(d);
                    let mut heights: Vec<i32> = kinds.iter().map(|k| px(if matches!(k, PerfKind::Cpu | PerfKind::Mem) { PERF_ITEM_2L } else { PERF_ITEM_3L })).collect();
                    if heights.is_empty() { heights.push(px(PERF_ITEM_3L)); }
                    let top0 = body.t + px(8.0);
                    let avail = (body.b - top0 - px(4.0)).max(px(40.0));
                    let sum: i32 = heights.iter().sum();
                    if sum > avail {
                        let k = avail as f64 / sum as f64;
                        for h in &mut heights { *h = ((*h as f64 * k).floor() as i32).max(px(24.0)); }
                    }
                    let (cl, cr) = (lay.perf_list.l + px(4.0), lay.perf_list.r - px(14.0));
                    let mut y = top0;
                    lay.perf_items = heights.into_iter().map(|h| { let r = R::new(cl, y, cr, y + h); y += h; r }).collect();
                    lay.perf_main = R::new(lay.perf_list.r + px(17.0), body.t + px(8.0), body.r - inset, body.b - px(8.0));
                    lay.vbar = R::new(lay.perf_list.r + px(1.0), lay.perf_main.t, body.r, lay.perf_main.b);
                    let pl = perf_layout(lay.perf_main, s, perf_metrics(d, ui.perf_sel));
                    lay.content_h = pl.content_h as f64;
                    lay.perf_last_bottom = pl.last_bottom;
                    lay.perf_hmax = pl.hmax;
                }
            }
            Page::Settings | Page::Insights => lay.form(g, ui.page, d),
            Page::Boost => lay.speed_cards(g, ui),
            _ => {}
        }
        // окно «Запустить новую задачу» — по центру рабочей области
        if ui.run {
            let w = dp(tok::dialog::WIDTH).min(body.w() - 2 * inset);
            let h = dp(196);
            let x = body.l + (body.w() - w) / 2;
            let y = body.t + (body.h() - h) / 2;
            let right = x + w - inset;
            let top = y + dp(tok::ROW_H + space::TIGHT);
            let field = dp(tok::FIELD_H);
            lay.run_panel = R::new(x, y, x + w, y + h);
            lay.run_label = R::new(x + inset, top, x + inset + dp(72), top + field);
            lay.run_input = R::new(lay.run_label.r + gap, top, right, top + field);
            let bw = dp(tok::dialog::BUTTON);
            let bb = y + h - inset;
            let button = |r| R::new(r - bw, bb - field, r, bb);
            lay.run_browse = button(right);
            lay.run_cancel = button(lay.run_browse.l - gap);
            lay.run_ok = button(lay.run_cancel.l - gap);
        }
        lay
    }

    pub(super) fn draw_page(&self, g: &G, ui: &Ui, d: &Data, lay: &Lay, zoomed: bool) {
        match ui.page {
            Page::Performance => self.draw_performance(g, ui, d, lay),
            Page::Insights | Page::Settings => lay.draw_form(g, ui, d),
            Page::Boost => lay.draw_speed(g, ui),
            _ => self.draw_table(g, ui, d, lay),
        }
        // Хром окна (заголовок страницы, кнопки команд, навигация, капшен и поиск) в WinUI рисуется без субпиксельного
        // сглаживания — grayscale, тогда как таблицы и графики — обычным ClearType (замер по эталонным снимкам 24H2).
        {
            let _gray = winrust_common::dwrite::grayscale_scope(true);
            self.draw_band(g, ui, d, lay);
            self.draw_nav(g, ui, lay);
            // Значок приложения — из ресурса окна (`icon_big`), как у настоящего Диспетчера задач в капшене.
            frame::caption(g, ui, lay, zoomed, self.win.handle.hwnd().unwrap_or(std::ptr::null_mut()).cast(), self.icon_big.handle as isize);
        }
        self.draw_overlay(g, ui, lay.client);
        self.draw_run_dialog(g, ui, lay);
    }

    // ================= рисование =================
    pub fn paint(&self, hwnd: HWND) {
        let (Ok(d), Ok(mut ui)) = (self.data.try_borrow(), self.ui.try_borrow_mut()) else {
            // the state is in use further up the stack: left invalid, the window would get WM_PAINT again at once, in a loop
            unsafe {
                ValidateRect(hwnd, null());
                SetTimer(hwnd, REPAINT_TIMER, 15, None);
            }
            return;
        };
        unsafe {
            let mut ps: PAINTSTRUCT = std::mem::zeroed();
            let hdc = BeginPaint(hwnd, &mut ps);
            let mut rc = std::mem::zeroed();
            GetClientRect(hwnd, &mut rc);
            let (w, h) = (rc.right, rc.bottom);
            if w > 0 && h > 0 {
                let mem = winapi::um::wingdi::CreateCompatibleDC(hdc);
                let bmp = winapi::um::wingdi::CreateCompatibleBitmap(hdc, w, h);
                let old = winapi::um::wingdi::SelectObject(mem, bmp as *mut _);
                let g = G { dc: mem, seen: hdc, s: self.scale, th: ui.th, gdiplus: &self.gdiplus, fonts: &self.fonts.borrow() };
                let mut lay = self.compute_layout(&g, &ui, &d, w, h);
                // прокрутка не должна выходить за содержимое
                let area_h = lay.vbar.h() as f64;
                let max_scroll = (lay.content_h - area_h).max(0.0);
                if ui.reveal_speed {
                    lay.reveal_speed_card(&g, &mut ui);
                    ui.reveal_speed = false;
                }
                ui.scroll = ui.scroll.clamp(0.0, max_scroll);
                ui.hscroll = ui.hscroll.clamp(0.0, lay.hmax.max(lay.perf_hmax) as f64);
                lay.offset_form(ui.scroll as i32);
                ui.lay = Some(lay);
                // the wheel and the refresh move rows under a pointer that stands still
                if (ui.hover_list || matches!(ui.page, Page::Settings | Page::Boost)) && ui.drag.is_none() && ui.hdrag.is_none() && ui.col_drag.is_none() && ui.head_drag.is_none() {
                    ui.hit = self.hit_test(&ui, ui.mouse.0, ui.mouse.1);
                }
                let ui = &*ui;
                let Some(lay) = &ui.lay else { unreachable!() };
                g.fill(R::new(ps.rcPaint.left, ps.rcPaint.top, ps.rcPaint.right, ps.rcPaint.bottom), ui.th.bg);
                // Весь текст кадра копится и рисуется DirectWrite одним проходом Direct2D в конце (см. common::dwrite).
                winrust_common::dwrite::begin_text_frame(mem.cast(), w, h);
                self.draw_page(&g, ui, &d, lay, IsZoomed(hwnd) != 0);
                self.keep_looks(&g, ui, &d);
                winrust_common::dwrite::finish_text_frame();
                winapi::um::wingdi::BitBlt(hdc, 0, 0, w, h, mem, 0, 0, winapi::um::wingdi::SRCCOPY);
                winapi::um::wingdi::SelectObject(mem, old);
                winapi::um::wingdi::DeleteObject(bmp as *mut _);
                winapi::um::wingdi::DeleteDC(mem);
                if let Some(path) = layout_log_path() {
                    // только для автотестов: где лежат кнопки, шапка и первая строка (физические пиксели клиентской области)
                    let mut t = format!("scale={}\nrow0={:?}\nheader={:?}\n", self.scale, (lay.rows_area.l, lay.rows_area.t, lay.rows_area.r, lay.rows_area.b), (lay.header.l, lay.header.t, lay.header.r, lay.header.b));
                    for (r, b, _, _) in &lay.buttons {
                        t += &format!("{:?}={},{},{},{}\n", b, r.l, r.t, r.r, r.b);
                    }
                    for (i, r) in lay.nav_items.iter().enumerate() {
                        t += &format!("nav{i}={},{},{},{}\n", r.l, r.t, r.r, r.b);
                    }
                    t += &format!("toggle={},{},{},{}\ncols={:?}\n", lay.nav_toggle.l, lay.nav_toggle.t, lay.nav_toggle.r, lay.nav_toggle.b, lay.col_x);
                    t += &format!("run={},{},{},{}\nrunok={},{},{},{}\n", lay.run_panel.l, lay.run_panel.t, lay.run_panel.r, lay.run_panel.b, lay.run_ok.l, lay.run_ok.t, lay.run_ok.r, lay.run_ok.b);
                    if ui.page == Page::Performance {
                        t += &format!(
                            "perf_main={},{},{},{}\nperf_vbar={},{},{},{}\nperf_content_h={:.0}\nperf_scroll={:.0}\nperf_max_scroll={:.0}\nperf_last_bottom={}\n",
                            lay.perf_main.l, lay.perf_main.t, lay.perf_main.r, lay.perf_main.b,
                            lay.vbar.l, lay.vbar.t, lay.vbar.r, lay.vbar.b,
                            lay.content_h, ui.scroll, max_scroll, lay.perf_last_bottom
                        );
                        for (i, r) in lay.perf_items.iter().enumerate() {
                            t += &format!("perfitem{i}={},{},{},{}\n", r.l, r.t, r.r, r.b);
                        }
                    }
                    let _ = std::fs::write(path, t);
                }
            }
            EndPaint(hwnd, &ps);
        }
        drop(ui);
        self.place_search();
        self.place_run_input();
    }

    /// Ставит поле поиска в шапку (оно настоящее, а рамка вокруг нарисована).
    pub fn place_search(&self) {
        let ui = self.ui.borrow();
        let Some(lay) = &ui.lay else { return };
        let show = ui.page_has_search() && ui.search_open && !ui.run && lay.search.w() > 0;
        let s = self.scale;
        let r = lay.search;
        // Геометрия поля теперь постоянная (353×32 в капшене), поэтому видимость проверяем по стилю, а не по rect.
        if self.search_rect.get() != r || super::search_edit::is_visible(&self.search) != show {
            self.search_rect.set(r);
            let lg = |v: i32| (v as f64 / s).round() as i32;
            if let Some(h) = self.search.handle.hwnd() {
                // Текст начинается с отступом 43 DIP от края поля (после значка лупы в x+10..32), правый слот 32 DIP — под крестик.
                sys::place(h, s, (lg(r.l) + 43, lg(r.t) + 6), ((lg(r.w()) - 43 - 32).max(40), 20));
            }
            self.search.set_visible(show);
        }
        if self.search_cue.get() != lay.search_cue {
            self.search_cue.set(lay.search_cue);
            self.search.set_placeholder_text(Some(lay.search_cue));
        }
    }

    pub fn invalidate(&self) {
        if let Some(h) = self.win.handle.hwnd() {
            unsafe { InvalidateRect(h, null(), 0) };
        }
    }

}

#[cfg(test)]
mod tests {
    use super::fit_buttons;

    #[test]
    fn labels_go_from_the_left_until_the_buttons_fit() {
        let fit = |room| {
            let mut w = [200, 130, 190, 36];
            fit_buttons(&mut w, 36, room);
            w
        };
        assert_eq!(fit(556), [200, 130, 190, 36], "all fit");
        assert_eq!(fit(555), [36, 130, 190, 36]);
        assert_eq!(fit(300), [36, 36, 190, 36]);
        assert_eq!(fit(0), [36; 4], "never narrower than the icons");
    }
}
