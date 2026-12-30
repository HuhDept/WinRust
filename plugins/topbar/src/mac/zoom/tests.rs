use super::over::columns;
use super::*;
use crate::paint::{FrameBuf, frame_buffer};

/// Start and eight apps of `cell` px after a divider, the pointer at `at`.
fn wave(up: f32, at: f32, cell: f32) -> Wave {
    let apps = cell + 41.0;
    Wave { still: true, at, reach: cell * REACH, add: (MOST - 1.0) * up, grows: [(12.0, 12.0 + cell), (apps, apps + 8.0 * cell), (0.0, 0.0)] }
}

const CELLS: [f32; 5] = [16.0, 24.0, 46.0, 56.0, 112.0];

#[test]
fn the_icon_under_the_pointer_grows_most_and_far_ones_rest() {
    let w = wave(1.0, 97.0 + 23.0 + 3.0 * 46.0, 46.0);
    let k: Vec<f32> = (0..8).map(|i| w.cell(87.0 + 46.0 * i as f32, 87.0 + 46.0 * (i + 1) as f32).1).collect();
    assert!(k[3] > 1.6 && k[3] > k[2] && k[2] > k[1] && k[3] > k[4] && k[4] > k[5], "{k:?}");
    assert!((k[7] - 1.0).abs() < 0.01, "{k:?}");
    assert_eq!(wave(0.0, 200.0, 46.0).x(123.0), 123.0); // the pointer is away
}

#[test]
fn what_is_under_the_pointer_stays_there() {
    // so a click lands on the icon that is drawn where the pointer is
    for cell in CELLS {
        let end = cell + 41.0 + 8.0 * cell;
        for at in (0..end as i32).step_by(3) {
            for up in [0.3, 1.0] {
                assert!((wave(up, at as f32, cell).x(at as f32) - at as f32).abs() < 0.01, "cell {cell}, pointer {at}");
            }
        }
    }
}

#[test]
fn grown_icons_never_overlap_wherever_the_pointer_is() {
    for cell in CELLS {
        let (icon, apps) = (cell * 0.8, cell + 41.0);
        for at in 0..(apps + 8.0 * cell) as i32 {
            let w = wave(1.0, at as f32, cell);
            let mut last = f32::MIN;
            for i in 0..8 {
                let (cx, k) = w.cell(apps + i as f32 * cell, apps + (i + 1) as f32 * cell);
                assert!(k >= 0.999 && cx - icon * k / 2.0 >= last, "cell {cell}, pointer {at}, icon {i}");
                last = cx + icon * k / 2.0;
            }
        }
    }
}

#[test]
fn the_glass_gets_wider_by_no_more_than_its_window_has_room_for() {
    let w = 46.0 + 41.0 + 8.0 * 46.0 + 12.0;
    let room = 46.0 * REACH * (MOST - 1.0) / 2.0;
    for at in 0..w as i32 {
        let v = wave(1.0, at as f32, 46.0);
        assert!(v.x(0.0) <= 0.01 && v.x(0.0) >= -room - 0.01 && v.x(w) >= w - 0.01 && v.x(w) <= w + room + 0.01, "pointer {at}");
        let cols = columns(&v, w as i32, room.ceil() as i32 + 2);
        let shown: Vec<i32> = cols.iter().flatten().copied().collect();
        assert!(shown.windows(2).all(|p| p[0] <= p[1]) && shown.first() == Some(&0) && shown.last() == Some(&(w as i32 - 1)));
        let (a, b) = (cols.iter().position(|c| c.is_some()).unwrap(), cols.iter().rposition(|c| c.is_some()).unwrap());
        assert!(a > 0 && b < cols.len() - 1 && cols[a..=b].iter().all(|c| c.is_some()), "a hole in the glass, pointer {at}");
    }
    assert_eq!(most(10_000.0, 120.0), MOST - 1.0);
    assert_eq!(most(12.0, 120.0), 0.1); // a dock as wide as the screen hardly spreads
    assert_eq!(most(-5.0, 120.0), 0.0);
}

#[test]
fn the_wave_moves_the_same_at_any_frame_rate() {
    let run = |hz: f32| {
        let (dt, mut s, mut at) = (1000.0 / hz, (0.0, 0.0), 0.0);
        for _ in 0..(120.0 * hz / 1000.0).round() as i32 {
            (s, at) = (spring(s, 1.0, dt), follow(at, 100.0, dt));
        }
        (s.0, at)
    };
    let (slow, fast) = (run(50.0), run(150.0));
    assert!((slow.0 - fast.0).abs() < 0.01 && (slow.1 - fast.1).abs() < 1.0, "{slow:?} {fast:?}");
}

#[test]
fn the_wave_comes_up_softly_and_stops() {
    let (mut s, mut n, mut step) = ((0.0f32, 0.0f32), 0, 0.0f32);
    while s != (1.0, 0.0) {
        let next = spring(s, 1.0, 16.0);
        assert!(next.0 >= s.0 && next.0 <= 1.0);
        step = step.max(next.0 - s.0);
        (s, n) = (next, n + 1);
        assert!(n < 40);
    }
    assert!(spring((0.0, 0.0), 1.0, 16.0).0 < step, "it starts slower than it goes on");
    assert_eq!(follow(99.9, 100.0, 16.0), 100.0);
}

#[test]
fn a_label_clears_the_grown_icon() {
    crate::SCALE.set(1.0);
    assert_eq!(over(37.0, 28.0, 28.0), 0.0); // at rest nothing sticks out
    assert!((over(37.0, 28.0, 28.0 * 1.6) - 13.3).abs() < 0.01);
}

/// The real drawing path, with a system icon: the pixels are premultiplied, the icon stands where it was asked to.
#[test]
fn grown_icons_keep_their_alpha() {
    // GDI+ switched on changes how the other tests' shapes are drawn: a process of its own
    const CHILD: &str = "WINRUST_ZOOM_ALPHA_TEST_CHILD";
    if std::env::var_os(CHILD).is_none() {
        let r = std::process::Command::new(std::env::current_exe().unwrap())
            .args(["--exact", "mac::zoom::tests::grown_icons_keep_their_alpha", "--nocapture"]).env(CHILD, "1").output().unwrap();
        assert!(r.status.success() && String::from_utf8_lossy(&r.stdout).contains("1 passed"), "{}", String::from_utf8_lossy(&r.stderr));
        return;
    }
    unsafe {
        let (mut tok, mut inp): (usize, GdiplusStartupInput) = (0, zeroed());
        inp.GdiplusVersion = 1;
        assert_eq!(GdiplusStartup(&mut tok, &inp, null_mut()), 0);
        crate::SCALE.set(1.0);
        let ic = LoadIconW(null_mut(), IDI_APPLICATION);
        let (w, h) = (120, 38);
        let (side, up) = over::margins(h);
        let (ow, oh) = (w + 2 * side, h + up);
        let mut px = vec![0xFFFF_FFFFu32; (ow * oh) as usize];
        let flat = Wave { still: true, reach: 1.0, ..Wave::default() };
        over::compose(&vec![0u32; (w * h) as usize], (w, h), &flat, &[over::Item::Icon(ic, [50.0, -10.0, 40.0], 0.0)], px.as_mut_ptr());
        assert!(px.iter().any(|p| p >> 24 == 255), "the icon is there");
        for (i, p) in px.iter().enumerate() {
            let (x, y) = (i as i32 % ow - side, i as i32 / ow - up);
            let a = p >> 24;
            assert!((p >> 16 & 255) <= a && (p >> 8 & 255) <= a && (p & 255) <= a, "premultiplied at {x},{y}: {p:08x}");
            assert!(a == 0 || (49..=91).contains(&x) && (-11..=31).contains(&y), "outside its place at {x},{y}");
            assert!(a > 0 || !((51..89).contains(&x) && (-9..0).contains(&y)), "a click falls through the icon at {x},{y}");
        }
        forget_icons();
    }
}

/// The dock with the pointer on it, painted by its own code into `ZOOM_PICTURE` (a 32-bit BMP), nothing on screen:
/// `cargo test -p topbar --bin topbar dock_picture -- --ignored`
#[test]
#[ignore]
fn dock_picture() {
    let Ok(file) = std::env::var("ZOOM_PICTURE") else { return };
    let _ = liquid::PICTURE.set(file.clone().into());
    i18n::style::set_own_style(i18n::style::OwnStyle::Fixed(i18n::style::Style::Mac));
    unsafe {
        SetProcessDPIAware();
        winrust_common::style::load_private_fonts();
        crate::barmon::apply();
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED);
        let (mut tok, mut inp): (usize, GdiplusStartupInput) = (0, zeroed());
        inp.GdiplusVersion = 1;
        GdiplusStartup(&mut tok, &inp, null_mut());
        let apps = ["notepad.exe", "mspaint.exe", "cmd.exe", "charmap.exe", "taskmgr.exe", "mmc.exe", "osk.exe", "magnify.exe"];
        let start = Btn { pin: None, wins: vec![], icon: null_mut(), mon: 0, title: String::new() };
        let mut btns = vec![start];
        for (i, a) in apps.iter().enumerate() {
            let icon = dock_icon(&format!(r"C:\Windows\System32\{a}"));
            btns.push(Btn { pin: None, wins: if i % 2 == 0 { vec![(i + 1) as HWND] } else { vec![] }, icon, mon: 0, title: String::new() });
        }
        crate::PRIMARY_N.set(btns.len());
        BTNS.set(btns);
        crate::SCALE.set(1.0); // the text too
        assert!(mac_dock());
        crate::menubar::TEST_ON.set(std::env::var_os("ZOOM_TOP_BAR").is_some()); // the dock beside a top bar
        if std::env::var_os("ZOOM_BIN").is_some() { crate::mac::bin::sample(); }
        BAR_P.set(1.0);
        let (w, h) = (fitted_w(1920), bar_height());
        let (side, up) = over::margins(h);
        let (ow, oh) = (w + 2 * side, h + up);
        let mut rows: Vec<u32> = Vec::new();
        let l = layout(w);
        // at rest, on the fourth app, between two, at the last one, on Start, on the bin
        let mut spots = vec![None, Some(l.btn_pos(4) + l.bw / 2), Some(l.btn_pos(5)), Some(l.btn_pos(8) + l.bw / 2), Some(l.start_x + l.bw / 2)];
        spots.extend(crate::mac::bin::at(&l).map(|(a, b)| Some((a + b) / 2)));
        for &spot in &spots {
            HOT.set(spot.map_or(NONE, |_| 1));
            ST.with_borrow_mut(|s| (s.on, s.to, s.at, s.up, s.last, s.moved) = (spot.is_some(), spot.unwrap_or(0) as f32, spot.unwrap_or(0) as f32, (spot.is_some() as i32 as f32, 0.0), now_ms(), 0));
            let slot = Cell::new(FrameBuf::EMPTY);
            let screen = GetDC(null_mut());
            let (dc, bits) = frame_buffer(&slot, screen, w, h, true);
            ReleaseDC(null_mut(), screen);
            let frame = std::slice::from_raw_parts_mut(bits, (w * h) as usize);
            frame.fill(0xFF38_4450);
            {
                let _f = liquid::frame(dc, bits, w, h);
                SetBkMode(dc, TRANSPARENT as i32);
                crate::mac::paint(dc, RECT { left: 0, top: 0, right: w, bottom: h }, crate::bar_fonts());
            }
            GdiFlush();
            frame.iter_mut().for_each(|p| *p |= 0xFF00_0000);
            let mut out = vec![0u32; (ow * oh) as usize];
            let wave = ST.with_borrow(|s| s.wave);
            over::compose(frame, (w, h), &wave, &over::staged(), out.as_mut_ptr());
            // over a plain ground, as DWM would put it
            rows.extend(out.iter().map(|p| {
                let a = 255 - (p >> 24);
                let ch = |s: u32, g: u32| ((p >> s & 255) + g * a / 255).min(255) << s;
                0xFF00_0000 | ch(16, 0x20) | ch(8, 0x40) | ch(0, 0x60)
            }));
        }
        let mut f = Vec::from(*b"BM");
        for v in [54 + rows.len() as u32 * 4, 0, 54, 40, ow as u32, (-oh * spots.len() as i32) as u32, 32 << 16 | 1, 0, 0, 0, 0, 0, 0] {
            f.extend_from_slice(&v.to_le_bytes());
        }
        f.extend(rows.iter().flat_map(|p| p.to_le_bytes()));
        std::fs::write(file, f).unwrap();
    }
}

/// An app that opens makes the dock come up over the other topmost windows: the grown dock has to stay over it, else both
/// are seen.
#[test]
fn the_grown_dock_stays_over_a_dock_that_is_raised() {
    unsafe {
        let class = wide("STATIC");
        let ex = WS_EX_TOOLWINDOW | WS_EX_TOPMOST | WS_EX_NOACTIVATE | WS_EX_LAYERED;
        let bar = CreateWindowExW(ex, class.as_ptr(), null(), WS_POPUP, -4000, -4000, 90, 40, null_mut(), null_mut(), null_mut(), null());
        for owned in [false, true] {
            let grown = over::create(if owned { bar } else { null_mut() });
            let up = || SetWindowPos(bar, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            SetWindowPos(grown, HWND_TOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            up();
            up();
            let mut below = GetWindow(grown, GW_HWNDNEXT);
            while !below.is_null() && below != bar { below = GetWindow(below, GW_HWNDNEXT); }
            assert_eq!(below == bar, owned, "owned {owned}");
            DestroyWindow(grown);
        }
        DestroyWindow(bar);
    }
}
