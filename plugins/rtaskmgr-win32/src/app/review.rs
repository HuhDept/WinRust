//! Exercise the real page painters without registering a window or starting a timer.
use super::*;
use std::ptr::null_mut;
use winapi::um::wingdi::*;

#[allow(deprecated)]
fn fixture(scale: f64) -> App {
    let cfg = store::Settings { etw: false, ..Default::default() };
    let ui = Ui::new(Page::Processes, &cfg);
    App {
        win: Default::default(),
        search: Default::default(),
        run_input: Default::default(),
        timer: Default::default(),
        tray: Default::default(),
        tray_icon: Default::default(),
        tray_meter: RefCell::new(crate::tray_icon::TrayCpuMeter::new()),
        icon_big: Default::default(),
        data: RefCell::new(Data::new(cfg)),
        ui: RefCell::new(ui),
        gdiplus: GdiPlus::start(),
        fonts: RefCell::new(Fonts::new(scale)),
        scale,
        edit_brush: Cell::new(0),
        search_rect: Cell::new(R::new(0, 0, 0, 0)),
        search_cue: Cell::new(""),
        run_rect: Cell::new(R::new(0, 0, 0, 0)),
        last_tick: Cell::new(Instant::now()),
        painted: RefCell::default(),
        dress: Cell::default(),
        gathering: Cell::new(false),
        gathered: std::sync::mpsc::channel(),
        startup_asked: Cell::new(0),
        startup_got: Cell::new(0),
        startup_read: std::sync::mpsc::channel(),
    }
}

fn render(app: &App, w: i32, h: i32, draw: impl FnOnce(&G)) -> Vec<u32> {
    unsafe {
        let screen = GetDC(null_mut());
        let dc = CreateCompatibleDC(screen);
        let bmp = CreateCompatibleBitmap(screen, w, h);
        let old = SelectObject(dc, bmp.cast());
        let g = G { dc, seen: null_mut(), s: app.scale, th: app.ui.borrow().th, gdiplus: &app.gdiplus, fonts: &app.fonts.borrow() };
        g.fill(R::new(0, 0, w, h), g.th.bg);
        winrust_common::dwrite::begin_text_frame(dc.cast(), w, h);
        draw(&g);
        winrust_common::dwrite::finish_text_frame();
        let mut info: BITMAPINFO = std::mem::zeroed();
        info.bmiHeader = BITMAPINFOHEADER { biSize: 40, biWidth: w, biHeight: -h, biPlanes: 1, biBitCount: 32, ..info.bmiHeader };
        SelectObject(dc, old);
        let mut out = vec![0u32; (w * h) as usize];
        let lines = GetDIBits(dc, bmp, 0, h as u32, out.as_mut_ptr().cast(), &mut info, DIB_RGB_COLORS);
        DeleteObject(bmp.cast());
        DeleteDC(dc);
        ReleaseDC(null_mut(), screen);
        assert_eq!(lines, h);
        out
    }
}

#[test]
fn shell_edges_are_continuous_and_one_physical_pixel() {
    for (scale, open, dark) in [(1.0, true, true), (1.375, false, false), (2.0, true, false)] {
        let a = fixture(scale);
        let (w, h) = ((1180.0 * scale) as i32, (610.0 * scale) as i32);
        let th = theme(dark);
        let mut ui = a.ui.borrow_mut();
        ui.nav_open = open;
        ui.th = th;
        drop(ui);
        let mut x = 0;
        let mut y = 0;
        for page in [Page::Performance, Page::Processes, Page::Settings] {
            a.ui.borrow_mut().page = page;
            let pixels = render(&a, w, h, |g| {
                let ui = a.ui.borrow();
                let d = a.data.borrow();
                let lay = a.compute_layout(g, &ui, &d, w, h);
                x = lay.nav.r;
                y = lay.band.b - 1;
                // Боковая панель и полоса страницы стыкуются без лишнего разделителя — только сменой фона (спецификация §4).
                assert_eq!(lay.band.l, x);
                assert_eq!(lay.body.l, x);
                a.draw_page(g, &ui, &d, &lay, false);
            });
            let pixel = |i, j| {
                let c = pixels[(j * w + i) as usize];
                Rgb((c >> 16) as u8, (c >> 8) as u8, c as u8)
            };
            let cap_h = (crate::draw::CAPTION_H * scale).round() as i32;
            assert_ne!(th.sidebar, th.bg);
            assert_ne!(th.divider, th.sidebar);
            // Слева от границы — сплошная панель навигации на всю высоту.
            assert!(
                (0..h).all(|j| pixel(x - 1, j) == th.sidebar),
                "col {} page {:?} scale {} open {} dark {} first bad {:?}",
                x - 1, page, scale, open, dark, (0..h).find(|&j| pixel(x - 1, j) != th.sidebar).map(|j| (j, pixel(x - 1, j)))
            );
            // Капшен 48 DIP по всей ширине окна — тот же `#202020` (строка ниже поиска и глифов свободна от элементов).
            let cap_row = cap_h - 3;
            assert!((x..w).all(|i| pixel(i, cap_row) == th.sidebar));
            assert_eq!(pixel(0, cap_row), th.sidebar);
            // Разделитель под командной строкой — ровно 1 физический пиксель по всей ширине страницы.
            assert!((x..w).all(|i| pixel(i, y) == th.divider));
            assert_eq!(pixel(x + 1, y - 1), th.bg);
            assert_eq!(pixel(x + 1, y + 1), th.bg);
        }
    }
}

#[test]
fn all_pages_fit_and_controls_match_across_dpi() {
    for scale in [1.0, 1.25, 1.375, 1.5, 1.75, 2.0] {
        let a = fixture(scale);
        render(&a, 32, 32, |g| {
            let mut ui = a.ui.borrow_mut();
            for &(page, _, _) in NAV.iter() {
                ui.page = page;
                for open in [true, false] {
                    ui.nav_open = open;
                    for w in [844, 1280, 1920] {
                        // 860×560 — минимальный размер окна (chrome::message), ниже него список навигации не помещается.
                        let lay = a.compute_layout(g, &ui, &a.data.borrow(), g.dp(w), g.dp(560));
                        // Верхние плитки навигации: 36 DIP высотой, шаг 40 (зазор 4 DIP) с y94; «Параметры» прижаты к низу.
                        let items = &lay.nav_items;
                        assert_eq!(items.len(), NAV.len());
                        for pair in items[..=8].windows(2) {
                            assert_eq!(pair[0].h(), g.dp(crate::draw::NAV_ITEM_H));
                            assert!(((pair[1].t - pair[0].b) as f64 - tok::space::TIGHT as f64 * scale).abs() <= 0.5);
                            assert!(!pair[0].contains(pair[0].l, pair[0].b));
                        }
                        // Дополнительные страницы WinRust (Boost) идут сразу после родных, «Параметры» — внизу окна.
                        assert_eq!(items[8].h(), g.dp(crate::draw::NAV_ITEM_H));
                        assert!(((items[10].t - items[8].b) as f64 - tok::space::TIGHT as f64 * scale).abs() <= 0.5);
                        assert_eq!(items[9].h(), g.dp(crate::draw::NAV_ITEM_H));
                        assert_eq!(items[9].b, lay.client.b - g.dp(4));
                        assert!(items[10].b < items[9].t - g.dp(8));
                        assert!(items.iter().all(|r| r.l >= lay.nav.l && r.r <= lay.nav.r));
                        // Заголовок страницы — в командной строке под капшеном.
                        assert!(lay.title.w() > 0 && lay.title.l >= lay.band.l && lay.title.r <= lay.band.r);
                        assert!(lay.title.t >= g.px(crate::draw::CAPTION_H) && lay.title.b <= lay.band.b);
                        // Кнопки команд — в полосе y56..88, правее заголовка, внутри ширины страницы.
                        assert!(lay.buttons.iter().all(|(r, ..)| r.l >= lay.title.r && r.r <= lay.band.r && r.t == g.px(56.0) && r.b == g.px(88.0)));
                        // Поиск — постоянное поле 353×32 DIP в капшене (y8..40), только на страницах с поиском.
                        if ui.page_has_search() {
                            assert_eq!((lay.search.t, lay.search.b), (g.px(8.0), g.px(40.0)));
                            let max_search = g.px(SEARCH_BOX_W).min((g.dp(w) as f64 * 0.34).round() as i32);
                            assert_eq!(lay.search.w(), max_search);
                            assert!(lay.search.l >= 0 && lay.search.r <= lay.client.r);
                        } else {
                            assert_eq!(lay.search.w(), 0);
                        }
                        if page == Page::Settings {
                            assert_eq!(lay.form_rows.len(), 6);
                            let row = &lay.form_rows[0];
                            for i in 0..3 {
                                let r = row.segment(i);
                                assert!(r.w() > 0 && r.h() == g.dp(tok::FIELD_H));
                                if !theme_fixed() {
                                    assert!(row.hit(r.l, r.t) && row.hit(r.r - 1, r.b - 1));
                                    assert!(!row.hit(r.l, r.b));
                                }
                            }
                            assert!(lay.form_rows.windows(2).all(|p| p[0].rect.b == p[1].rect.t));
                        }
                    }
                }
            }
        });
    }
}

#[test]
fn form_focus_follows_scrolled_controls_and_skips_disabled_rows() {
    let a = fixture(1.25);
    a.data.borrow_mut().is_admin = false;
    render(&a, 32, 32, |g| {
        let mut ui = a.ui.borrow_mut();
        ui.page = Page::Settings;
        let mut lay = a.compute_layout(g, &ui, &a.data.borrow(), g.dp(840), g.dp(340));
        let scroll = (lay.content_h - lay.body.h() as f64).max(0.0);
        lay.offset_form(scroll as i32);
        let last = lay.form_rows.last().unwrap().rect;
        assert!(last.b < lay.body.b);
        assert!(!lay.form_rows[3].hit(last.l, lay.form_rows[3].rect.t));
        ui.scroll = scroll;
        ui.lay = Some(lay);
        assert_eq!(a.hit_test(&ui, last.l, last.t), Hit::Setting(5));
    });
    for (key, i) in [(VK_END, 5), (VK_UP, 4), (VK_UP, 2)] {
        assert!(a.form_key(key, false));
        assert_eq!(a.ui.borrow().form_focus, Some(i));
    }
}

#[test]
fn scroll_strips_do_not_cover_or_activate_rows() {
    let a = fixture(1.375);
    render(&a, 32, 32, |g| {
        let mut ui = a.ui.borrow_mut();
        ui.rows = vec![Row::default(); 50];
        ui.nav_open = true;
        ui.lay = Some(a.compute_layout(g, &ui, &a.data.borrow(), g.dp(850), g.dp(520)));
        let lay = ui.lay.as_ref().unwrap();
        let r = lay.rows_area;
        assert!(r.b < lay.body.b && r.r < lay.body.r);
        assert_eq!(a.hit_test(&ui, r.r - 1, r.b), Hit::HBar);
        assert_eq!(a.hit_test(&ui, r.r, r.t), Hit::VBar);
        assert_eq!(a.hit_test(&ui, r.r - 1, r.t), Hit::Row(0));
    });
}

#[test]
fn performance_edges_blend_and_obey_the_scroll_clip() {
    let a = fixture(1.25);
    let mut ui = a.ui.borrow_mut();
    ui.th = theme(true);
    ui.page = Page::Performance;
    drop(ui);
    let mut d = a.data.borrow_mut();
    d.series.cpu = (0..CAP).map(|i| 5.0 + 90.0 * i as f32 / (CAP - 1) as f32).collect();
    let (w, h) = (1100, 690);
    let mut plots = vec![];
    let pixels = render(&a, w, h, |g| {
        let ui = a.ui.borrow();
        let l = a.compute_layout(g, &ui, &d, w, h);
        let item = l.perf_items[0];
        let graph = perf_layout(l.perf_main, g.s, perf_metrics(&d, PerfKind::Cpu)).graph;
        plots.push(R::new(item.l + g.dp(14), item.t + g.dp(14), item.l + g.dp(82), item.b - g.dp(14)));
        plots.push(R::new(graph.l + 2, graph.t + g.dp(24), graph.r - 2, graph.b - 2));
        // Deliberately cut through the graph. GDI+ must respect the outer clip.
        g.with_clip(R::new(0, 0, w - 100, h), || a.draw_performance(g, &ui, &d, &l));
    });
    let pixel = |x: i32, y: i32| pixels[(y * w + x) as usize] & 0xffffff;
    for r in plots {
        let mut inks = HashSet::new();
        for y in r.t..r.b {
            for x in r.l..r.r.min(w - 100) { inks.insert(pixel(x, y)); }
            assert_eq!(pixel(w - 99, y), pixel(w - 1, y));
        }
        // A plain GDI stroke only has the background, grid, fill and pen colors.
        assert!(inks.len() > 12, "only {} colors on the diagonal", inks.len());
    }
}

#[test]
#[ignore = "offscreen review images in target/taskmgr-review"]
fn render_pages() {
    let dir = std::path::Path::new("../../target/taskmgr-review");
    std::fs::create_dir_all(dir).unwrap();
    let a = fixture(1.0);
    let mut d = a.data.borrow_mut();
    d.series.cpu = (0..CAP).map(|i| 35.0 + 23.0 * (i as f32 / 5.0).sin() + (i * 31 % 17) as f32).collect();
    d.series.kernel = d.series.cpu.iter().map(|v| v * 0.54).collect();
    d.series.cores = vec![d.series.cpu.clone(); 12];
    d.series.core_kernel = vec![d.series.kernel.clone(); 12];
    d.series.mem = (0..CAP).map(|i| 52.0 + i as f32 / 5.0).collect();
    d.cfg.kernel_times = true;
    d.cpu_brand = "Example Processor".into();
    d.mem_total = 16 << 30;
    d.mem_used = 10 << 30;
    d.cpu_total = 47.0;
    d.mem_pct = 64.0;
    for &(page, _, _) in NAV.iter() {
        for (w, h, open, dark) in [(1280, 740, true, true), (860, 540, false, false)] {
            d.cfg.cpu_graph = u8::from(!dark);
            let mut ui = Ui::new(page, &d.cfg);
            ui.nav_open = open;
            ui.th = theme(dark);
            a.ui.borrow_mut().th = ui.th;
            if ui.has_rows() {
                let ctx = BuildCtx { page, search: "", expanded: &ui.expanded, sort: default_sort(page) };
                ui.rows = build_rows(&d, &ctx);
            }
            if page == Page::Processes {
                for i in 0..16 {
                    let cpu = 4 * i;
                    ui.rows.push(Row { key: i.to_string(), cells: vec![format!("Example {i}"), "".into(), format!("{cpu}%"), "128 MB".into()],
                        heat: vec![None, None, Some((cpu as f64, 100.0)), Some((12.0, 100.0))], ..Default::default() });
                }
                ui.sel = Some("2".into());
                ui.row_focus = !dark;
            }
            ui.run = page == Page::Details && !dark;
            let out = render(&a, w, h, |g| {
                let lay = a.compute_layout(g, &ui, &d, w, h);
                a.draw_page(g, &ui, &d, &lay, false);
            });
            let bytes: Vec<u8> = out.into_iter().flat_map(u32::to_le_bytes).collect();
            std::fs::write(dir.join(format!("{page:?}-{w}-{h}.bgra")), bytes).unwrap();
        }
    }
}

mod interaction;
