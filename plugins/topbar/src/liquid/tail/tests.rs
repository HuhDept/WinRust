use super::*;

const PANEL: [i32; 4] = [1500, 40, 1840, 540];

fn button(x: f32) -> Area { [x - 10.0, 10.0, x + 10.0, 28.0] }

#[test]
fn it_points_at_its_button_and_keeps_off_the_corners() {
    for unit in [1.0, 1.5, 2.0] {
        for x in [0.0, 1490.0, 1505.0, 1600.0, 1700.0, 1835.0, 1920.0] {
            let p = place(PANEL, button(x), 20.0 * unit, unit).unwrap();
            assert_eq!(p.side, Side::Top);
            let need = (20.0 + half()) * unit;
            assert!(p.base >= need && p.base <= 340.0 - need);
            if (1500.0 + need..=1840.0 - need).contains(&x) { assert_eq!((p.base, p.lean), (x - 1500.0, 0.0)); }
            else { assert!(p.lean.abs() > 0.0 && p.lean.abs() <= LEAN * unit && (p.lean < 0.0) == (x < 1670.0)); }
        }
    }
    let side = |from: Area| place(PANEL, from, 20.0, 1.0).map(|p| p.side);
    assert_eq!(side([1600.0, 552.0, 1620.0, 570.0]), Some(Side::Bottom));
    assert_eq!(side([1470.0, 200.0, 1490.0, 220.0]), Some(Side::Left));
    assert_eq!(side([1850.0, 200.0, 1870.0, 220.0]), Some(Side::Right));
    assert_eq!(side([1600.0, 200.0, 1620.0, 220.0]), None); // under the panel
    assert_eq!(place([0, 40, 60, 200], button(30.0), 20.0, 1.0), None); // no room between the corners
}

#[test]
fn it_has_no_seam_with_the_panel_on_any_side() {
    // a panel with a colour of its own at every pixel
    let (w, h) = (PANEL[2] - PANEL[0], PANEL[3] - PANEL[1]);
    let px: Vec<u32> = (0..w * h).map(|i| 0xFF00_0000 | (i as u32).wrapping_mul(2_654_435_761) >> 8).collect();
    for from in [button(1700.0), [1600.0, 552.0, 1620.0, 570.0], [1470.0, 200.0, 1490.0, 220.0], [1850.0, 200.0, 1870.0, 220.0], button(1840.0)] {
        let p = place(PANEL, from, 20.0, 1.0).unwrap();
        let room = p.room(PANEL);
        let (rw, rh) = (room[2] - room[0], room[3] - room[1]);
        let (mut band, mut out) = (Vec::new(), vec![0; (rw * rh) as usize]);
        p.band(&px, w, h, &mut band);
        for k in [0.0, 0.4, 1.0, 1.17] {
            p.draw(&band, k, &mut out);
            let mut beyond = 0;
            for y in 0..rh {
                for x in 0..rw {
                    let (sx, sy) = (room[0] + x - PANEL[0], room[1] + y - PANEL[1]);
                    let c = out[(y * rw + x) as usize];
                    if (0..w).contains(&sx) && (0..h).contains(&sy) {
                        assert_eq!(c >> 24, 255);
                        // the rows farthest in, and the ends beside it, are the panel's own pixels
                        let (u, v) = match p.side { Side::Top => (x, sy), Side::Bottom => (x, h - 1 - sy), Side::Left => (y, sx), Side::Right => (y, w - 1 - sx) };
                        if v == p.deep - 1 || k == 0.0 || (u == 0 || u == p.wide - 1) && p.lean == 0.0 && k <= 1.0 {
                            assert_eq!(c, px[(sy * w + sx) as usize], "{:?} {k} at {x},{y}", p.side);
                        }
                    } else if c >> 24 > 0 {
                        beyond += 1;
                        // it never touches the end of its window
                        let v = match p.side { Side::Top => -sy, Side::Bottom => sy - h + 1, Side::Left => -sx, Side::Right => sx - w + 1 };
                        assert!(v < p.out);
                    }
                }
            }
            assert!(if k == 0.0 { beyond == 0 } else { beyond > (60.0 * k * k) as i32 }, "{beyond} at {k}");
        }
    }
}

#[test]
fn it_comes_with_the_panel_at_rest_and_goes_with_it() {
    unsafe {
        let class = crate::wide("STATIC");
        let make = || CreateWindowExW(WS_EX_LAYERED, class.as_ptr(), std::ptr::null(), WS_POPUP, 100, 100, 300, 200, null_mut(), null_mut(), null_mut(), std::ptr::null());
        let shown = |w: HWND| TAILS.with_borrow(|t| t.iter().find(|t| t.owner == w as isize).and_then(|t| t.shown.as_ref().map(|s| s.hwnd)));
        crate::SCALE.set(1.0);
        let (w, px) = (make(), vec![0xFF20_3040; 300 * 200]);
        painted(w, &px, 300, 200);
        assert_eq!(shown(w), None); // it was not asked for
        point(w, Some([240.0, 70.0, 260.0, 88.0]), 20);
        painted(w, &px, 300, 200);
        let t = shown(w).unwrap();
        assert_eq!(GetWindow(t, GW_OWNER), w);
        let ex = GetWindowLongPtrW(t, GWL_EXSTYLE) as u32;
        assert!(ex & WS_EX_TRANSPARENT != 0 && ex & WS_EX_NOACTIVATE != 0);
        painted(w, &px, 300, 200);
        assert_eq!(shown(w), Some(t)); // the same one
        SetWindowPos(w, null_mut(), 120, 100, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        painted(w, &px, 300, 200);
        assert_eq!(shown(w), Some(t)); // it only moves
        hide(w);
        assert!(IsWindow(t) == 0 && shown(w).is_none());
        painted(w, &px, 300, 200);
        let t = shown(w).unwrap();
        DestroyWindow(w);
        assert_eq!(IsWindow(t), 0);
        let w = make();
        point(w, None, 20);
        painted(w, &px, 300, 200);
        assert_eq!(shown(w), None);
        gone(w);
        DestroyWindow(w);
    }
}

#[test]
fn it_grows_with_the_panel_and_changes_nothing_when_that_stops() {
    let (w, h) = (PANEL[2] - PANEL[0], PANEL[3] - PANEL[1]);
    let px: Vec<u32> = (0..w * h).map(|i| 0xFF00_0000 | (i as u32).wrapping_mul(2_654_435_761) >> 8).collect();
    let screen = [1400, 0, 1900, 600];
    let sw = screen[2] - screen[0];
    for from in [button(1700.0), [1600.0, 552.0, 1620.0, 570.0], [1470.0, 200.0, 1490.0, 220.0], [1850.0, 200.0, 1870.0, 220.0]] {
        let p = place(PANEL, from, 20.0, 1.0).unwrap();
        let mut band = Vec::new();
        p.band(&px, w, h, &mut band);
        let mut all = vec![0u32; (sw * 600) as usize];
        for y in 0..h { for x in 0..w { all[((y + PANEL[1]) * sw + x + PANEL[0] - screen[0]) as usize] = px[(y * w + x) as usize]; } }
        let bare = all.clone();
        p.over(&band, PANEL, (3.0, 0.0), &mut all, screen);
        assert!(all == bare); // not grown yet
        // at rest: the pixels its own window will show
        p.over(&band, PANEL, (0.0, 1.0), &mut all, screen);
        let room = p.room(PANEL);
        let rw = room[2] - room[0];
        let mut own = vec![0; (rw * (room[3] - room[1])) as usize];
        p.draw(&band, 1.0, &mut own);
        for y in room[1]..room[3] {
            for x in room[0]..room[2] {
                let (a, b) = (all[(y * sw + x - screen[0]) as usize], own[((y - room[1]) * rw + x - room[0]) as usize]);
                assert!([0, 8, 16, 24].iter().all(|s| (a >> s & 255).abs_diff(b >> s & 255) <= 6), "{:?} {x},{y}: {a:x} {b:x}", p.side);
            }
        }
        // an edge far out, far in, or a picture that ends early: no pixel beyond what there is
        for off in [-40.0, -7.3, 6.5, 30.0] { p.over(&band, PANEL, (off, 1.0), &mut all, screen); }
        p.over(&band, PANEL, (0.0, 1.0), &mut [0; 100], [1695, 30, 1705, 40]);
    }
    assert_eq!((grown(0.3), grown(1.0)), (0.0, 1.0));
}
