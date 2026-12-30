use super::*;

/// The Oxid dock with a start button and `n` apps, and the top bar on or off, on this test's own thread.
fn oxid(n: usize, on: bool) {
    i18n::style::set_own_style(i18n::style::OwnStyle::Fixed(i18n::style::Style::Mac));
    let b = || Btn { pin: None, wins: vec![], icon: null_mut(), mon: 0, title: String::new() };
    BTNS.set((0..=n).map(|_| b()).collect());
    PRIMARY_N.set(n + 1);
    TEST_ON.set(on);
}

#[test]
fn only_the_oxid_dock_has_a_top_bar() {
    oxid(3, true);
    if !mac_dock() { return; } // this PC's own bar is not at the bottom
    assert_eq!((on(), part(), height()), (true, Part::Dock, sc(H)));
    unsafe { as_group(|| assert_eq!(part(), Part::Group)) };
    assert_eq!(part(), Part::Dock); // the loan is over
    TEST_ON.set(false);
    assert_eq!((on(), part(), height()), (false, Part::Whole, 0));
    let work = RECT { left: 0, top: 0, right: 1920, bottom: 1032 };
    assert_eq!(below(work, 0).top, 0); // off: the windows keep the whole height
}

#[test]
fn windows_start_below_the_top_bar() {
    oxid(3, true);
    if !mac_dock() { return; }
    let work = below(RECT { left: 0, top: -1080, right: 1920, bottom: -48 }, -1080);
    assert_eq!((work.top, work.bottom), (-1080 + sc(H), -48));
    assert_eq!(below(RECT { top: 90, ..work }, 0).top, 90); // more is taken there already
}

#[test]
fn the_dock_ends_with_its_apps() {
    oxid(5, false);
    if !mac_dock() { return; }
    unsafe {
        let whole = mac::fitted_w(1920);
        TEST_ON.set(true);
        let w = mac::fitted_w(1920);
        assert!(w < whole, "{w} {whole}");
        let l = layout(w);
        let end = l.btn_pos(5) + l.btn_width(5);
        assert_eq!(end, w - mac::pad()); // the same air as before Start
        assert_eq!(l.bw, mac::cell()); // nothing is squeezed
        assert!(l.clock.0 >= w - mac::pad() && l.apps.0 >= end);
        assert_eq!(mac::bell_w(), 0);
        as_group(|| assert!(i18n::style::glass_cfg().bell == (mac::bell_w() > 0)));
    }
}

#[test]
fn a_click_finds_what_is_drawn_there() {
    oxid(5, true);
    if !mac_dock() { return; }
    unsafe {
        let class = wide("STATIC");
        let w = CreateWindowExW(0, class.as_ptr(), null(), WS_POPUP, 0, 0, 1920, sc(H), null_mut(), null_mut(), null_mut(), null());
        assert!(!w.is_null());
        let logo = left::logo();
        assert_eq!((mouse::hit(w, 0), mouse::hit(w, logo.1 - 1)), (LOGO, LOGO)); // from the corner on
        assert_eq!(mouse::hit(w, logo.1 + sc(60)), NONE); // the app's name
        assert_eq!(mouse::hit(w, 960), NONE);
        let mut seen = 0;
        for h in [LANG, WIFI_I, VOL_I, BELL, CLOCK] {
            let c = mouse::cell(w, h).unwrap();
            if c.right <= c.left { continue; } // switched off on this PC
            seen += 1;
            assert_eq!(mouse::hit(w, (c.left + c.right) / 2), h);
            assert!(c.left > 960 && c.right <= 1920);
        }
        assert!(seen > 0);
        if clock_w_of_group() > 0 { assert_eq!(mouse::hit(w, 1919), CLOCK); } // the other corner
        DestroyWindow(w);
    }
}

unsafe fn clock_w_of_group() -> i32 {
    as_group(|| { let l = layout(1920); l.clock.1 - l.clock.0 })
}

#[test]
fn its_panels_hang_from_it_and_start_stays_at_the_dock() {
    use fly::Kind::*;
    oxid(3, true);
    if !mac_dock() { return; }
    assert!([Quick, Volume, Mixer, Wifi, Bt, Net, Cal].into_iter().all(holds));
    assert!(![Start, Menu, Tools].into_iter().any(holds));
    let (screen, bar) = ([0, 0, 1920, 1080], [0, 0, 1920, 28]);
    let top = workarea::Edge::Top;
    assert_eq!(second::panel_pos(false, Some(screen), bar, 400, 500, true, None, 8, top), (1512, 36));
    assert_eq!(second::menu_pos(20, Some(screen), bar, 200, 300, 8, top), (8, 36)); // the logo's menu
    assert_eq!(second::menu_pos(1900, Some(screen), bar, 200, 300, 8, top), (1712, 36));
    TEST_ON.set(false);
    assert!(![Quick, Volume, Mixer, Wifi, Bt, Net, Cal].into_iter().any(holds));
}

#[test]
fn the_speed_has_a_room_of_its_own_in_every_place() {
    use speed::Place::*;
    oxid(3, true);
    if !mac_dock() { return; }
    unsafe {
        let class = wide("STATIC");
        let w = CreateWindowExW(0, class.as_ptr(), null(), WS_POPUP, 0, 0, 1920, sc(H), null_mut(), null_mut(), null_mut(), null());
        let cells = || [LANG, WIFI_I, VOL_I, BELL, CLOCK].map(|h| mouse::cell(w, h).unwrap());
        let bare = as_group(|| layout(1920));
        assert_eq!(bare.wid.0, bare.apps.1);
        for place in [Tray, Network, Clock, Name] {
            speed::TEST_PLACE.set(place);
            speed::name_ends(sc(200));
            let l = as_group(|| layout(1920));
            let (a, b) = as_group(|| speed::at(&l)).unwrap();
            for x in a..b { assert_eq!(mouse::hit(w, x), SPEED, "{place:?}"); }
            for c in cells().iter().filter(|c| c.right > c.left) {
                assert!(c.right <= a || c.left >= b, "{place:?}: {a}..{b} over {}..{}", c.left, c.right);
                assert_ne!(mouse::hit(w, (c.left + c.right) / 2), SPEED);
            }
            assert!(b <= l.apps.0 || a >= l.apps.1, "{place:?}: over the tray icons");
            assert!(b <= l.wid.0 || a >= l.wid.1, "{place:?}: over the widgets");
            if place == Tray { assert_eq!((b, a), (l.wid.0, l.apps.1 + sc(widgets::GAP))); } // the first chip of the widgets' row
            assert!(speed::name_limit(&l) + if place == Name { b - a } else { 0 } <= l.apps.0);
            assert_eq!(l.clock, bare.clock); // the clock stays in its corner
            // the dock below has no room for it
            assert_eq!(speed::room(place), 0);
        }
        speed::TEST_PLACE.set(Off);
        assert!(as_group(|| speed::at(&layout(1920))).is_none());
        DestroyWindow(w);
    }
}

#[test]
fn the_logo_menu_has_its_groups() {
    use left::Pick::*;
    let v = left::picks(true);
    assert_eq!(v[..2], [vec![About], vec![Settings, Oxid, Tasks]]);
    assert_eq!(v[2].len(), 5);
    assert!(!left::picks(false).concat().contains(&Oxid));
    // each way to leave is what it says
    let to = |i: u8| v[2].iter().find_map(|p| if let Power(k, to) = *p { (k == i).then_some(to) } else { None });
    assert_eq!([0, 1, 2, 3, 5].map(to), ["!lock", "!sleep", "!restart", "!shutdown", "!signout"].map(Some));
}

#[test]
fn the_speed_meter_stands_for_the_network_speed_widget() {
    use speed::Place::*;
    assert_eq!([0, 1, 2, 3, 4].map(|own| speed::place_of(own, 0)), [Off, Tray, Network, Clock, Name]);
    assert_eq!([0, 1, 2, 3, 4].map(|own| speed::place_of(own, 3)), [Tray, Tray, Network, Clock, Name]);
    oxid(3, true);
    if !mac_dock() { return; }
    speed::TEST_PLACE.set(Clock);
    let short = as_group_room(Clock);
    speed::TEST_UNIT.set(widgets::NetUnit::MegaBits); // "999Mb/s" needs more
    assert!(as_group_room(Clock) > short);
}

fn as_group_room(at: speed::Place) -> i32 { unsafe { as_group(|| speed::room(at)) } }

#[test]
fn the_clock_stands_where_it_was_put_and_the_bell_stays() {
    use clock_place::{ClockPlace::*, TEST_CLOCK};
    oxid(3, true);
    if !mac_dock() { return; }
    unsafe {
        let class = wide("STATIC");
        let w = CreateWindowExW(0, class.as_ptr(), null(), WS_POPUP, 0, 0, 1920, sc(H), null_mut(), null_mut(), null_mut(), null());
        if clock_w_of_group() == 0 || mouse::cell(w, BELL).is_none_or(|c| c.right <= c.left) { return; } // switched off on this PC
        for speed in [speed::Place::Tray, speed::Place::Clock, speed::Place::Name] {
            speed::TEST_PLACE.set(speed);
            speed::name_ends(sc(300));
            for at in [Right, Center, Left] {
                TEST_CLOCK.set(at);
                let (clock, bell) = (mouse::cell(w, CLOCK).unwrap(), mouse::cell(w, BELL).unwrap());
                assert_eq!(mouse::hit(w, (clock.left + clock.right) / 2), CLOCK, "{at:?}");
                assert_eq!(mouse::hit(w, (bell.left + bell.right) / 2), BELL, "{at:?}");
                assert_eq!(mouse::hit(w, 1919), if at == Right { CLOCK } else { BELL }); // the corner is the last one's
                assert!(bell.left > 1920 / 2);
                match at {
                    Right => assert!(clock.left >= bell.right),
                    Center => assert!(((clock.left + clock.right) / 2 - 960).abs() <= 1),
                    Left => assert!(clock.left < sc(60) && clock_place::left_end() >= clock.right),
                }
                let l = as_group(|| layout(1920));
                let (a, b) = as_group(|| speed::at(&l)).unwrap();
                assert!(b <= clock.left || a >= clock.right, "{at:?} {speed:?}");
                if at == Center { assert!(as_group(|| speed::name_limit(&l)) < clock.left); }
                assert_eq!(mouse::hit(w, (a + b) / 2), SPEED);
            }
        }
        // a small screen: the middle gives way to the right group
        TEST_CLOCK.set(Center);
        let l = as_group(|| layout(700));
        assert!(l.clock.1 <= l.apps.0 || l.clock.0 == left::logo().1 + sc(4));
        TEST_CLOCK.set(Right);
        speed::TEST_PLACE.set(speed::Place::Off);
        DestroyWindow(w);
    }
}

#[test]
fn a_panel_hangs_under_its_button_and_stays_on_the_screen() {
    use fly::Kind::*;
    oxid(3, true);
    if !mac_dock() { return; }
    unsafe {
        let class = wide("STATIC");
        let w = CreateWindowExW(0, class.as_ptr(), null(), WS_POPUP, 0, 0, 1920, sc(H), null_mut(), null_mut(), null_mut(), null());
        let was = WND.replace(w);
        speed::TEST_PLACE.set(speed::Place::Tray);
        let mon = [0, 0, 1920, 1080];
        let far = POINT { x: -5000, y: -5000 };
        let net = button(Net, far).unwrap().0 - barmon::left();
        let c = mouse::cell(w, SPEED).unwrap();
        assert_eq!(net, (c.left + c.right) / 2);
        for k in [Net, Mixer, Quick, Cal] {
            let x = panel_x(k, 340, mon, mon, 8);
            if let Some(x) = x { assert!((8..=1920 - 348).contains(&x), "{k:?}"); }
        }
        clock_place::TEST_CLOCK.set(clock_place::ClockPlace::Center);
        if clock_w_of_group() > 0 && barmon::left() == 0 { assert!((panel_x(Cal, 340, mon, mon, 8).unwrap() - 790).abs() <= 1); }
        clock_place::TEST_CLOCK.set(clock_place::ClockPlace::Right);
        speed::TEST_PLACE.set(speed::Place::Off);
        WND.set(was);
        DestroyWindow(w);
    }
}
