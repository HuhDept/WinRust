use super::shape::*;
use super::*;

const BUTTON: Area = [780.0, 4.0, 804.0, 24.0];
const PANEL: Area = [500.0, 36.0, 850.0, 736.0];

fn way(hz: f32, secs: f32) -> Motion {
    let mut m = Motion::START;
    for _ in 0..(hz * secs).round() as i32 { m.step(1.0 / hz); }
    m
}

#[test]
fn the_drop_starts_in_the_button_and_ends_on_the_panel() {
    let first = Motion::START.shape(BUTTON, PANEL).bounds();
    assert!(first.iter().zip(BUTTON).all(|(a, b)| (a - b).abs() < 0.5), "{first:?}");
    let last = Motion::WHOLE.shape(BUTTON, PANEL).bounds();
    assert!(last.iter().zip(PANEL).all(|(a, b)| (a - b).abs() < 0.01), "{last:?}");
    // the same from under the panel, and from its side
    for from in [[100.0, 900.0, 140.0, 930.0], [20.0, 300.0, 40.0, 330.0], [900.0, 300.0, 920.0, 330.0]] {
        let b = Motion::WHOLE.shape(from, PANEL).bounds();
        assert!(b.iter().zip(PANEL).all(|(a, b)| (a - b).abs() < 0.01), "{b:?}");
    }
    // on its way it hangs from the button by a narrow end
    let mid = way(100.0, 0.09).shape(BUTTON, PANEL);
    let wide = |v: f32| { let (l, r) = mid.row(v); r - l };
    assert!(wide(0.02) < 0.6 * wide(1.0), "{} {}", wide(0.02), wide(1.0));
}

#[test]
fn it_swings_past_its_place_once_and_a_little() {
    let (mut m, mut most, mut least_after, mut t) = (Motion::START, 0.0f32, 2.0f32, 0.0);
    while !m.over() {
        m.step(0.001);
        t += 0.001;
        if m.long.0 >= most { most = m.long.0 } else { least_after = least_after.min(m.long.0) }
        assert!(t < 1.0);
    }
    assert!((1.015..1.05).contains(&most), "{most}");
    assert!(least_after > 0.995, "{least_after}");
    let seen_still = way(1000.0, 0.35).long.0;
    assert!((seen_still - 1.0).abs() < 0.012, "{seen_still}");
}

#[test]
fn the_motion_is_the_same_at_every_refresh_rate() {
    for secs in [0.05, 0.1, 0.2, 0.3] {
        let a = way(60.0, secs);
        for hz in [100.0, 140.0, 240.0] {
            let b = way(hz, secs);
            assert!((a.long.0 - b.long.0).abs() < 1e-3 && (a.wide.0 - b.wide.0).abs() < 1e-3, "{hz} {secs}");
        }
    }
}

#[test]
fn closing_on_the_way_out_does_not_jump_and_ends_soon() {
    for at in [0.03, 0.08, 0.15, 0.25] {
        let mut m = way(100.0, at);
        let (before, shown) = (m.shape(BUTTON, PANEL).bounds(), m.alpha());
        m.out = false;
        let b = m.shape(BUTTON, PANEL).bounds();
        assert!(before == b && shown == m.alpha());
        let mut t = 0.0;
        while !m.over() {
            m.step(0.01);
            t += 0.01;
            assert!(t < 0.3, "{at}");
        }
    }
    let mut m = Motion { out: false, ..Motion::WHOLE };
    let mut t = 0.0;
    while !m.over() { m.step(0.001); t += 0.001; }
    assert!((0.12..0.21).contains(&t), "{t}");
}

#[test]
fn at_rest_the_picture_is_untouched() {
    let (w, h) = (61, 47);
    let px: Vec<u32> = (0..w * h).map(|i| 0xFF00_0000 | (i as u32).wrapping_mul(0x9E37_79B9) >> 8).collect();
    let mut pic = Picture::default();
    pic.set(&px, w, h, true);
    let mut out = vec![0u32; (80 * 60) as usize];
    let shape = Motion::WHOLE.shape([20.0, 0.0, 30.0, 5.0], [10.0, 8.0, 71.0, 55.0]);
    warp(&pic, &shape, 0.0, 1.0, Target { px: &mut out, w: 80, at: (0.0, 0.0) });
    for y in 0..60 {
        for x in 0..80 {
            let inside = (10..71).contains(&x) && (8..55).contains(&y);
            let want = if inside { px[((y - 8) * w + x - 10) as usize] } else { 0 };
            assert_eq!(out[(y * 80 + x) as usize], want, "{x} {y}");
        }
    }
}

unsafe fn pump(until: impl Fn() -> bool) -> bool {
    let t = Instant::now();
    let mut m: MSG = std::mem::zeroed();
    while !until() {
        if t.elapsed().as_secs() > 4 { return false; }
        while PeekMessageW(&mut m, null_mut(), 0, 0, PM_REMOVE) != 0 { DispatchMessageW(&m); }
        std::thread::sleep(Duration::from_millis(1));
    }
    true
}

unsafe fn panel() -> HWND {
    let class = crate::wide("BUTTON"); // takes clicks, as a panel does (a STATIC lets them through)
    CreateWindowExW(WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_LAYERED, class.as_ptr(), std::ptr::null(), WS_POPUP, -32000, -32000, 60, 80, null_mut(), null_mut(), null_mut(), std::ptr::null())
}

fn left() -> usize { POPS.with_borrow(|p| p.iter().filter(|p| p.way.is_some() || p.owner == 0).count()) }

#[test]
fn nothing_stays_on_screen_after_quick_opening_and_closing() {
    if !winrust_common::motion::enabled() { return; }
    let from = [-31990.0, -32020.0, -31970.0, -32010.0];
    let px = vec![0xFF20_4060u32; 60 * 80];
    unsafe {
        for i in 0..50 {
            let hw = panel();
            enter(hw, 1, from, 1.0);
            ShowWindow(hw, SW_SHOWNOACTIVATE);
            assert_eq!(frame(hw, &px, 60, 80), 1, "only the drop is seen first");
            assert!(holds(hw), "a paint waits");
            if i % 3 == 0 { pump(|| POPS.with_borrow(|p| p.last().unwrap().motion.long.0 > 0.3)); }
            leave(hw);
            DestroyWindow(hw);
        }
        assert!(pump(|| left() == 0), "{} left", left());
        // opened and left open: the panel itself is shown, the window over it is gone
        let hw = panel();
        enter(hw, 1, from, 1.0);
        ShowWindow(hw, SW_SHOWNOACTIVATE);
        frame(hw, &px, 60, 80);
        assert!(holds(hw) && pump(|| left() == 0));
        assert!(!holds(hw) && POPS.with_borrow(|p| p.iter().all(|p| !p.held)), "and is asked for again");
        assert_eq!(frame(hw, &px, 60, 80), 255);
        // another height: it stretches
        let tall = vec![0xFF20_4060u32; 60 * 160];
        SetWindowPos(hw, null_mut(), 0, 0, 60, 160, SWP_NOMOVE | SWP_NOZORDER | SWP_NOACTIVATE);
        assert_eq!(frame(hw, &tall, 60, 160), 1);
        assert!(pump(|| left() == 0));
        // everything stops at once for a game
        leave(hw);
        assert_eq!(left(), 1);
        stop();
        assert_eq!(left(), 0);
        DestroyWindow(hw);
    }
}

#[test]
#[ignore = "counts the GDI objects of the whole process: run it alone"]
fn many_pops_leave_no_gdi_objects() {
    use windows_sys::Win32::System::Threading::{GetCurrentProcess, GetGuiResources};
    let round = || unsafe {
        let hw = panel();
        enter(hw, 1, [-31990.0, -32020.0, -31970.0, -32010.0], 1.0);
        ShowWindow(hw, SW_SHOWNOACTIVATE);
        frame(hw, &vec![0xFF20_4060u32; 60 * 80], 60, 80);
        leave(hw);
        DestroyWindow(hw);
        assert!(pump(|| left() == 0));
    };
    round();
    let count = || unsafe { GetGuiResources(GetCurrentProcess(), 0) + GetGuiResources(GetCurrentProcess(), 1) };
    let before = count();
    for _ in 0..30 { round(); }
    assert!(count() <= before + 2, "{before} -> {}", count());
}

/// Clicks reach a panel that is all but unseen: `WindowFromPoint` finds it under its drop.
#[test]
#[ignore = "shows two unseen 40 px windows for a moment"]
fn a_panel_under_its_drop_takes_the_clicks() {
    unsafe {
        let hw = panel();
        SetWindowPos(hw, HWND_TOPMOST, 0, 300, 40, 40, SWP_NOACTIVATE);
        enter(hw, 1, [0.0, 280.0, 10.0, 290.0], 1.0);
        ShowWindow(hw, SW_SHOWNOACTIVATE);
        let px = vec![0x0100_0000u32 | 0xFF00_0000; 40 * 40];
        let seen = frame(hw, &px, 40, 40);
        let d = Dib::new([0, 300, 40, 340]).map(|mut d| { d.px().copy_from_slice(&px); d }).unwrap();
        let blend = BLENDFUNCTION { BlendOp: 0, BlendFlags: 0, SourceConstantAlpha: seen, AlphaFormat: 1 };
        UpdateLayeredWindow(hw, null_mut(), &POINT { x: 0, y: 300 }, &SIZE { cx: 40, cy: 40 }, d.dc, &POINT { x: 0, y: 0 }, 0, &blend, ULW_ALPHA);
        let hit = WindowFromPoint(POINT { x: 20, y: 320 });
        POPS.with_borrow_mut(Vec::clear);
        DestroyWindow(hw);
        assert_eq!((seen, hit), (1, hw));
    }
}

#[test]
fn a_menu_inside_a_panel_comes_out_of_the_click_and_goes_back() {
    if !winrust_common::motion::enabled() { return; }
    let (w, h) = (200, 160);
    let pane = Pane { at: RECT { left: 40, top: 30, right: 140, bottom: 130 }, from: RECT { left: 40, top: 30, right: 46, bottom: 36 }, corner: 0 };
    let ground = 0xFF10_2030u32;
    let mut px = vec![ground; (w * h) as usize];
    let frame = |px: &mut Vec<u32>, open: bool| -> Option<bool> {
        px.fill(ground);
        let p = px.as_mut_ptr();
        step_inner(9, open.then_some(pane))?;
        Some(unsafe {
            draw_inner(9, p, (w, h), || {
                let px = std::slice::from_raw_parts_mut(p, (w * h) as usize);
                for y in pane.at.top..pane.at.bottom { px[(y * w + pane.at.left) as usize..(y * w + pane.at.right) as usize].fill(0x00EE_DDCC); }
            })
        })
    };
    let lit = |px: &[u32]| px.iter().filter(|&&p| p != ground).count();
    assert_eq!(frame(&mut px, true), Some(true));
    assert!(lit(&px) < 1000, "{}", lit(&px));
    let t = Instant::now();
    let mut most = 0;
    while frame(&mut px, true) == Some(true) {
        assert!(t.elapsed().as_secs() < 3);
        most = most.max(lit(&px));
        std::thread::sleep(Duration::from_millis(8));
    }
    assert!((10_050..11_000).contains(&most), "it swings past its place: {most}");
    assert_eq!(lit(&px), 100 * 100);
    assert_eq!(frame(&mut px, false), Some(true));
    let mut before = lit(&px);
    while frame(&mut px, false).is_some() {
        assert!(lit(&px) <= before + 40 && t.elapsed().as_secs() < 5);
        before = lit(&px);
        std::thread::sleep(Duration::from_millis(8));
    }
    assert_eq!(lit(&px), 0);
}

/// A menu that is moved to another bar before it is seen begins there: its drop never plays at the old place.
#[test]
fn a_panel_moved_away_begins_again_where_it_is() {
    if !winrust_common::motion::enabled() { return; }
    let px = vec![0xFF20_4060u32; 60 * 80];
    unsafe {
        let hw = panel();
        enter(hw, 9, [-31990.0, -32020.0, -31970.0, -32010.0], 1.0);
        ShowWindow(hw, SW_SHOWNOACTIVATE);
        assert_eq!(frame(hw, &px, 60, 80), 1);
        SetWindowPos(hw, null_mut(), -32000, -31000, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        aim(hw, [-31990.0, -31020.0, -31970.0, -31010.0]);
        assert!(POPS.with_borrow(|p| p.iter().all(|p| p.owner != hw as isize || p.way.is_none())));
        assert_eq!(frame(hw, &px, 60, 80), 1);
        let room = POPS.with_borrow(|p| p.iter().find(|p| p.owner == hw as isize).unwrap().way.as_ref().unwrap().dib.room);
        assert!(room[1] > -31200 && room[3] >= -30920, "{room:?}");
        leave(hw);
        DestroyWindow(hw);
        assert!(pump(|| left() == 0));
    }
}

/// The real window comes up exactly once, however its picture's way ends, and each flight is reported as over.
#[test]
fn a_genie_always_brings_its_window_up_once() {
    use std::{cell::Cell, rc::Rc};
    if !winrust_common::motion::enabled() { return; }
    let shot = || genie::Shot { px: Rc::new(vec![0xFF20_4060; 200 * 120]), w: 200, h: 120, at: [-32000, -32000, -31800, -31880], round: true };
    let icon = [-31920.0, -31800.0, -31880.0, -31760.0];
    let ups = Rc::new(Cell::new(0));
    unsafe {
        let up = || { let n = ups.clone(); Box::new(move || n.set(n.get() + 1)) as Box<dyn FnOnce()> };
        // down, and back before it is there
        assert!(genie::away(5, shot(), icon));
        assert_eq!(genie::leaving(), Some(5));
        genie::back(5, shot(), icon, up());
        assert_eq!((genie::leaving(), genie::flying()), (None, Some(5)));
        assert!(pump(|| genie::flying().is_none()));
        assert_eq!((ups.get(), genie::ended()), (1, vec![5]));
        // another one starts while it is under way
        genie::back(6, shot(), icon, up());
        assert!(genie::away(7, shot(), icon));
        assert_eq!((ups.get(), genie::ended()), (2, vec![6]));
        assert!(pump(|| genie::flying().is_none()));
        assert_eq!((ups.get(), genie::ended()), (2, vec![7]));
    }
}

#[test]
fn the_tail_is_there_a_fifth_of_a_second_after_the_click() {
    let k = |secs| tail::grown(way(100.0, secs).wide.0);
    assert!(k(0.1) == 0.0 && k(0.15) > 0.4 && k(0.2) > 0.95, "{} {} {}", k(0.1), k(0.15), k(0.2));
    let mut m = Motion::START;
    let mut t = 0.0;
    while !m.over() { m.step(0.01); t += 0.01; }
    assert!(t > 0.4); // it used to come only then
    assert_eq!(tail::grown(m.wide.0), 1.0);
}
