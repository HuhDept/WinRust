//! A live test of the scrolling layout on real windows of another process, given to the test in `TILER_LIVE` (HWNDs
//! separated by commas): every other open window is ignored. It moves windows and the focus, so it is started by hand:
//! `TILER_LIVE=... APPDATA=<empty folder> cargo test -p topbar tiler::live -- --ignored --nocapture`
use super::*;
use std::time::Duration;

unsafe fn rest() {
    std::thread::sleep(Duration::from_millis(900)); // the animation takes 320 ms, then the program draws itself again
    settle();
    std::thread::sleep(Duration::from_millis(500));
}

unsafe fn refresh() {
    sync(&open_windows());
    rest();
}

fn close_to(a: Rect, b: Rect) -> bool {
    a.iter().zip(b).all(|(x, y)| (x - y).abs() <= 2)
}

/// The windows are where the layout wants them, the one in front lies fully on the screen, and none overlap.
unsafe fn check(step: &str, front: HWND) -> Vec<(HWND, Rect)> {
    let open = open_windows();
    let places = STATE.with_borrow(|s| targets(s, &open));
    println!("{step}: offset {:?}", STATE.with_borrow(|s| s.views.iter().map(|v| v.offset()).collect::<Vec<_>>()));
    for &(w, to) in &places {
        println!("  {w:?} wanted {to:?} is {:?}{}", visible(w), if w == front { "  <- in front" } else { "" });
    }
    assert_eq!(GetForegroundWindow(), front, "{step}: focus");
    assert!(places.iter().all(|&(w, to)| close_to(visible(w), to)), "{step}: a window is not in its place");
    let (_, work, _) = monitor(front).unwrap();
    let f = visible(front);
    assert!(f[0] >= work[0] && f[2] <= work[2] && f[1] >= work[1] && f[3] <= work[3], "{step}: the active one is not in view {f:?} {work:?}");
    let shown: Vec<Rect> = places.iter().map(|p| visible(p.0)).filter(|&r| scroll::overlap(r, work)).collect();
    assert!(shown.iter().enumerate().all(|(i, &a)| shown[i + 1..].iter().all(|&b| !scroll::overlap(a, b))), "{step}: overlapping");
    places
}

#[test]
#[ignore = "moves real windows: see the top of the file"]
fn the_scrolling_layout_on_real_windows() {
    let wins: Vec<HWND> = std::env::var("TILER_LIVE").expect("TILER_LIVE").split(',').map(|h| h.trim().parse::<isize>().unwrap() as HWND).collect();
    assert!(wins.len() >= 4);
    unsafe {
        let _aware = Aware::new();
        ONLY.set(wins.clone());
        let before: Vec<Rect> = wins.iter().map(|&w| visible(w)).collect();
        bring(wins[0]);
        std::thread::sleep(Duration::from_millis(500));
        STATE.with_borrow_mut(|s| s.mode = Mode::Scroll);
        command(Command::Toggle as usize);
        rest();
        let front = GetForegroundWindow();
        assert!(wins.contains(&front), "Windows did not give the focus to the test window");
        let first = check("switched on", front);
        let width = |r: Rect| r[2] - r[0];
        assert!(first.iter().all(|p| (width(p.1) - width(first[0].1)).abs() <= 1), "different widths");
        let order: Vec<HWND> = first.iter().map(|p| p.0).collect();

        // the tour starts at the first column, whichever window was in front when it was switched on
        bring(order[0]);
        std::thread::sleep(Duration::from_millis(200));
        refresh();
        check("at the first", order[0]);
        for &next in &order[1..] {
            command(Command::FocusRight as usize);
            std::thread::sleep(Duration::from_millis(200));
            refresh(); // in the bar the focus event calls it
            check("focus right", next);
        }
        let last = *order.last().unwrap();
        command(Command::Wider as usize);
        rest();
        let wide = check("wider", last);
        assert!(width(wide.last().unwrap().1) > width(first[0].1) + 200);
        command(Command::MoveLeft as usize);
        rest();
        let moved = check("moved left", last);
        assert_eq!(moved[moved.len() - 2].0, last);
        // like Alt+Tab or a click on the bar: the focus goes to a column out of view
        bring(order[0]);
        std::thread::sleep(Duration::from_millis(200));
        refresh();
        check("at the first from out of view", order[0]);
        // a closed one (here: minimized) leaves no hole
        ShowWindow(order[1], SW_SHOWMINNOACTIVE);
        std::thread::sleep(Duration::from_millis(400));
        refresh();
        assert_eq!(check("one minimized", order[0]).len(), order.len() - 1);
        ShowWindow(order[1], SW_SHOWNOACTIVATE);
        std::thread::sleep(Duration::from_millis(400));
        refresh();
        check("restored", order[0]);

        // stacking: the second goes into the first column, then the third
        let stacked = |places: &[(HWND, Rect)], column: &[HWND]| {
            let at = |w: HWND| places.iter().find(|p| p.0 == w).unwrap().1;
            column.windows(2).all(|p| at(p[0])[0] == at(p[1])[0] && at(p[0])[2] == at(p[1])[2] && at(p[0])[3] < at(p[1])[1])
        };
        let (a, b, c) = (order[0], order[1], order[2]);
        for (w, column) in [(b, &[a, b][..]), (c, &[a, b, c][..])] {
            bring(w);
            std::thread::sleep(Duration::from_millis(200));
            refresh();
            command(Command::StackLeft as usize);
            rest();
            assert!(stacked(&check("stacked to the left", w), column));
        }
        command(Command::FocusUp as usize);
        std::thread::sleep(Duration::from_millis(200));
        refresh();
        check("focus up", b);
        command(Command::MoveUp as usize);
        rest();
        assert!(stacked(&check("moved up", b), &[b, a, c]));
        command(Command::Narrower as usize);
        rest();
        assert!(stacked(&check("narrower column", b), &[b, a, c]));
        command(Command::MoveRight as usize);
        rest();
        assert!(stacked(&check("whole column to the right", b), &[b, a, c]));
        // left and back: it returns to the window used last, not to the top one
        command(Command::FocusDown as usize);
        std::thread::sleep(Duration::from_millis(200));
        refresh();
        command(Command::FocusLeft as usize);
        std::thread::sleep(Duration::from_millis(200));
        refresh();
        command(Command::FocusRight as usize);
        std::thread::sleep(Duration::from_millis(200));
        refresh();
        check("back in the column", a);
        command(Command::StackRight as usize);
        rest();
        let out = check("out to the right", a);
        assert!(stacked(&out, &[b, c]) && !stacked(&out, &[b, a]));

        // with the mouse (a fake pointer): `w` dropped at the point (x, y), in hundredths, of the window `on`
        let drag = |step: &str, w: HWND, on: HWND, (x, y): (i32, i32)| {
            bring(w);
            std::thread::sleep(Duration::from_millis(200));
            refresh();
            let to = visible(on);
            let at = (to[0] + (to[2] - to[0]) * x / 100, to[1] + (to[3] - to[1]) * y / 100);
            POINTER.set(Some(at));
            grabbed(w);
            // the dragged program follows the pointer
            let size = visible(w);
            SetWindowPos(w, null_mut(), at.0 - 100, at.1 - 10, size[2] - size[0], size[3] - size[1], SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOSIZE);
            std::thread::sleep(Duration::from_millis(200));
            let shown = under_pointer(w).expect("preview");
            assert!(at.0 >= shown.left && at.0 <= shown.right && at.1 >= shown.top && at.1 <= shown.bottom, "{step}: the preview is away from the pointer");
            released();
            dropped(w, true);
            POINTER.set(None);
            rest();
            check(step, w)
        };
        // a alone, b and c stacked: all in view
        assert!(stacked(&drag("mouse: below", a, c, (50, 90)), &[b, c, a]));
        assert!(stacked(&drag("mouse: above, same column", a, b, (50, 10)), &[a, b, c]));
        let out = drag("mouse: out to the left", c, b, (10, 50));
        assert!(stacked(&out, &[a, b]) && !stacked(&out, &[a, c]));
        let left = |places: &[(HWND, Rect)], w: HWND| places.iter().find(|p| p.0 == w).unwrap().1[0];
        assert!(left(&out, c) < left(&out, a));
        let swapped = drag("mouse: swap in the middle", c, a, (50, 50));
        assert!(stacked(&swapped, &[c, b]) && !stacked(&swapped, &[a, b]));

        command(Command::Toggle as usize);
        std::thread::sleep(Duration::from_millis(900));
        for (&w, was) in wins.iter().zip(before) {
            assert!(close_to(visible(w), was), "off: {:?} instead of {was:?}", visible(w));
        }
        println!("off: all where they were");
    }
}
