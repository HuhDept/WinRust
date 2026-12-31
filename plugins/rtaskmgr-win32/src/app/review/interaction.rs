use super::*;

#[test]
fn search_anchor_and_card_spacing_follow_the_shared_tokens() {
    for s in [1.0, 1.25, 1.375, 1.5, 1.75, 2.0] {
        let a = fixture(s);
        render(&a, 8, 8, |g| {
            let mut ui = a.ui.borrow_mut();
            let d = a.data.borrow();
            let gap = g.dp(tok::panel::CARD_GAP);
            let (w, h) = (g.dp(860), g.dp(560));
            for &(page, ..) in NAV.iter() {
                ui.page = page;
                ui.nav_open = true;
                // Открытое поле ввода не сдвигает ни кнопки, ни заголовок, ни само поле поиска: поиск живёт в капшене.
                ui.search_open = true;
                let expanded = a.compute_layout(g, &ui, &d, w, h);
                for open in [true, false] {
                    ui.search_open = open;
                    let l = a.compute_layout(g, &ui, &d, w, h);
                    if ui.page_has_search() {
                        assert!(l.buttons == expanded.buttons);
                        assert!(l.title == expanded.title);
                        assert!(l.search == expanded.search);
                        if page == Page::Processes { assert_eq!(l.buttons.first().unwrap().1, Btn::RunTask); }
                        assert!(l.buttons.iter().all(|b| b.0.l >= l.band.l && b.0.r <= l.band.r));
                        assert!(l.title.w() > 0 && l.title.l >= l.band.l);
                        assert!(l.title.r <= l.buttons.first().map_or(l.band.r, |b| b.0.l));
                        assert_eq!((l.search.t, l.search.h()), (g.px(8.0), g.dp(32)));
                        assert!(l.search.w() > 0 && l.search.w() <= g.px(SEARCH_BOX_W));
                        // Крестик очистки — правые 32 DIP поля; остальная часть поля открывает поиск.
                        let (x, y) = (l.search.r - g.px(8.0), l.search.t + g.px(4.0));
                        ui.lay = Some(l);
                        assert_eq!(a.hit_test(&ui, x, y), if open { Hit::CloseSearch } else { Hit::Search });
                        assert_eq!(a.hit_test(&ui, ui.lay.as_ref().unwrap().search.l + g.px(4.0), y), Hit::Search);
                    } else if matches!(page, Page::Settings | Page::Insights) {
                        let edge = if page == Page::Settings { g.dp(tok::GROUP_EDGE) } else { 0 };
                        assert_eq!(l.form_rows[0].rect.t - edge - l.body.t, gap);
                    }
                }
            }
        });
    }
}

#[test]
fn speed_cards_expand_without_running_an_action_and_scroll_into_view() {
    let a = fixture(1.25);
    let mut ui = a.ui.borrow_mut();
    ui.page = Page::Boost;
    ui.rows = crate::boost::ALL.iter().map(|id| Row {
        key: id.key().into(), cells: vec![id.title().into(), String::new(), id.desc().into()],
        boost_state: Some(crate::boost::State::Off), ..Default::default()
    }).collect();
    drop(ui);
    a.speed_key(VK_END, false);
    a.speed_key(VK_RIGHT, false);
    render(&a, 12, 12, |g| {
        let mut ui = a.ui.borrow_mut();
        let mut lay = a.compute_layout(g, &ui, &a.data.borrow(), 1080, 700);
        assert!(lay.cols.is_empty() && lay.buttons.is_empty());
        let gap = g.dp(tok::panel::CARD_GAP);
        assert_eq!(lay.speed[0].rect.t - lay.body.t, gap);
        assert!(lay.speed.windows(2).all(|pair| pair[1].rect.t - pair[0].rect.b == gap));
        lay.reveal_speed_card(g, &mut ui);
        assert!(ui.scroll > 0.);
        lay.offset_form(ui.scroll as i32);
        let i = lay.speed.len() - 1;
        let r = lay.speed[i].rect;
        assert!(r.b <= lay.body.b && r.h() > lay.speed[0].rect.h());
        ui.lay = Some(lay);
        assert_eq!(a.hit_test(&ui, r.l+1, r.t+1), Hit::Speed(i));
        assert_eq!(a.hit_test(&ui, r.l+1, r.t-1), Hit::None);
        let pad = g.dp(tok::FORM_PAD);
        assert_eq!(a.hit_test(&ui, r.l + pad + g.dp(tok::nav::ICON_SLOT), r.t + g.dp(tok::ROW_H) + 1), Hit::SpeedDetail(i));
        assert_eq!(a.hit_test(&ui, r.r - pad - 1, r.b - pad - 1), Hit::SpeedAction(i));
    });
    a.speed_key(VK_LEFT, false);
    assert!(a.ui.borrow().expanded.is_empty());
}

#[test]
fn opening_and_closing_search_places_the_edit_and_clears_the_filter() {
    let mut a = fixture(1.0);
    unsafe {
        let parent = CreateWindowExW(0, wide("STATIC").as_ptr(), std::ptr::null(), 0,
            0, 0, 1200, 800, HWND_MESSAGE, null_mut(), null_mut(), null_mut());
        assert!(!parent.is_null());
        a.search = new_search_edit(parent, "", None);
        let edit = a.search.handle.hwnd().unwrap();
        let layout = || {
            render(&a, 8, 8, |g| {
                let mut ui = a.ui.borrow_mut();
                ui.lay = Some(a.compute_layout(g, &ui, &a.data.borrow(), 1200, 800));
            });
            a.place_search();
            GetWindowLongW(edit, GWL_STYLE) as u32 & WS_VISIBLE != 0
        };
        a.open_search();
        assert!(a.ui.borrow().search_open);
        assert!(layout());
        let r = a.search_rect.get();
        let mut rc = std::mem::zeroed();
        assert_ne!(GetWindowRect(edit, &mut rc), 0);
        MapWindowPoints(null_mut(), parent, (&raw mut rc).cast(), 2);
        // Текст начинается с x+43 (после значка лупы 10..32), справа остаётся слот 32 DIP под крестик очистки.
        assert_eq!((rc.left, rc.right), (r.l + 43, r.r - 32));
        assert!(rc.top > r.t && rc.bottom < r.b);
        a.search.set_text("winrust");
        a.on_search_changed();
        assert_eq!(a.ui.borrow().search, "winrust");
        a.close_search();
        assert!(!a.ui.borrow().search_open);
        assert!(!layout());
        assert!(a.search.text().is_empty() && a.ui.borrow().search.is_empty());
        drop(a);
        DestroyWindow(parent);
    }
}

#[test]
fn complex_clips_fall_back_to_gdi_and_preserve_the_excluded_pixels() {
    let a = fixture(1.0);
    render(&a, 40, 40, |g| unsafe {
        let bg = GetPixel(g.dc, 20, 20);
        assert_eq!(ExcludeClipRect(g.dc, 16, 16, 24, 24), COMPLEXREGION);
        assert!(!g.smooth(|_| panic!("GDI+ cannot represent this clip")));
        g.round(R::new(0, 0, 40, 40), 8, g.th.text, None);
        SelectClipRgn(g.dc, null_mut());
        assert_eq!(GetPixel(g.dc, 20, 20), bg);
        assert_ne!(GetPixel(g.dc, 10, 20), bg);
    });
}
