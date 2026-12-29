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
                for open in [true, false] {
                    ui.search_open = open;
                    let l = a.compute_layout(g, &ui, &d, w, h);
                    if ui.page_has_search() {
                        let first = l.buttons.first().unwrap();
                        assert_eq!(l.search.r + g.dp(tok::space::TIGHT), first.0.l);
                        if page == Page::Processes { assert_eq!(first.1, Btn::RunTask); }
                        assert!(l.buttons.iter().all(|b| b.0.l > l.search.r && b.0.r <= l.band.r));
                        if !open {
                            let expanded = ui.lay.as_ref().unwrap();
                            assert!(l.buttons == expanded.buttons);
                            assert!(l.title == expanded.title);
                            assert_eq!(l.search.r, expanded.search.r);
                            assert!(expanded.search.l < l.search.l && expanded.search.l > l.title.r);
                        }
                        assert!(l.title.w() > 0);
                        assert_eq!(l.search.w() > g.dp(tok::control::ICON_SLOT), open);
                        let (x,y) = (l.search.r - 2, l.search.t + 3);
                        ui.lay = Some(l);
                        assert_eq!(a.hit_test(&ui, x, y), if open { Hit::CloseSearch } else { Hit::Search });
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
    });
    a.speed_key(VK_LEFT, false);
    assert!(a.ui.borrow().expanded.is_empty());
}
