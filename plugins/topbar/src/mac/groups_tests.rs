use super::*;

/// Pins called a, b, c...: a dock of them.
fn dock(names: &str, groups: &str) -> MutexGuard<'static, ()> {
    static ONE: Mutex<()> = Mutex::new(()); // the groups are the program's, not the thread's
    let one = ONE.lock().unwrap_or_else(|e| e.into_inner());
    i18n::style::set_own_style(i18n::style::OwnStyle::Fixed(i18n::style::Style::Mac));
    PINS.set(names.chars().map(|c| Pin { lnk: wide(&format!(r"q:\{c}.lnk")), target: format!(r"q:\{c}.exe"), args: String::new(), aumid: String::new(), icon: null_mut(), file_manager: false }).collect());
    BUTTON_ORDER.set(vec![]);
    let mut l = lock();
    *l = PinLayout::parse(&groups.replace("  ", r"  q:\").lines().map(|l| if l.starts_with("  ") { format!("{l}.lnk\n") } else { format!("{l}\n") }).collect::<String>());
    drop(l);
    refresh_buttons();
    one
}

fn name(pin: usize) -> String { PINS.with_borrow(|p| stem(&wstr_of(&p[pin].lnk))) }

/// The dock as text: "a (bc) d".
fn row() -> String {
    let b = BTNS.with_borrow(|b| b.clone());
    b.iter().skip(1).map(|b| match of(b) {
        Some(g) => format!("({})", g.apps.iter().map(|a| name(a.pin)).collect::<String>()),
        None => name(b.pin.unwrap()),
    }).collect::<Vec<_>>().join(" ")
}

fn key(c: char) -> DragButton { DragButton::Pin(wide(&format!(r"q:\{c}.lnk"))) }

#[test]
fn a_group_is_one_button_where_its_first_app_is() {
    let _one = dock("abcde", "[G]\n  d\n  b");
    assert_eq!(row(), "a c (db) e");
    assert_eq!(at(3).unwrap().name, "G");
    assert!(at(1).is_none() && at(0).is_none() && at(9).is_none());
    drop(_one);
    let _one = dock("abc", "[G]\n  b\n  x"); // the other one is not pinned any more
    assert_eq!(row(), "a b c");
    drop(_one);
    let _one = dock("abc", "junk\n]\n[\n[G\n  a\n[]\n  \n[H]\n  b\n  c\n  b");
    let mut all: Vec<char> = row().chars().filter(char::is_ascii_lowercase).collect();
    all.sort();
    assert_eq!(all, ['a', 'b', 'c'], "a damaged file loses no app: {}", row());
}

#[test]
fn apps_join_move_and_leave() {
    unsafe {
        let _one = dock("abcde", "");
        assert_eq!(row(), "a b c d e");
        join(&key('d'), &key('b'));
        assert_eq!(row(), "a (bd) c e", "the group stands where the app was that it was dropped on");
        join(&key('a'), &key('b'));
        assert_eq!(row(), "(bda) c e");
        assert!(is_group(&key('b')) && !is_group(&key('d')) && !is_group(&key('c')));
        reorder_buttons(key('b'), key('e')); // the whole group moves
        assert_eq!(row(), "c e (bda)");
        reorder_buttons(key('e'), key('b')); // past it to the right
        assert_eq!(row(), "c (bda) e");
        let k = lift(lock_idx(), 0).unwrap();
        assert!(k == key('b'));
        assert_eq!(row().replace(['(', ')', ' '], "").len(), 5);
        assert!(row().contains("(da)"), "{}", row());
        take_out(r"q:\a.lnk"); // one is left: no group any more
        assert!(!row().contains('(') && row().len() == 9, "{}", row());
    }
}

/// Letting go of the mouse capture tells the dock's window so at once, in the middle of the drop: the group is made all the same.
#[test]
fn an_icon_held_over_another_and_let_go_makes_a_group() {
    unsafe extern "system" fn proc(w: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        if msg == WM_CAPTURECHANGED { unsafe { crate::bar_input::on_input(w, msg, wp, lp) }; }
        unsafe { DefWindowProcW(w, msg, wp, lp) }
    }
    unsafe {
        let _one = dock("abcd", "");
        if !on() || arrange::locked() { return; } // this PC's own bar
        let class = wide("topbar_test_group_drop");
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(proc), lpszClassName: class.as_ptr(), ..zeroed() });
        crate::menubar::TEST_ON.set(true);
        let (w, h) = (fitted_w(1920), bar_height());
        let bar = CreateWindowExW(0, class.as_ptr(), null(), WS_POPUP, -4000, -4000, w, h, null_mut(), null_mut(), null_mut(), null());
        let l = bar_layout(bar);
        let at = |i: i32, d: i32| (h as LPARAM / 2) << 16 | (l.btn_pos(i) + l.bw / 2 + d) as LPARAM;
        let send = |msg, lp| crate::bar_input::on_input(bar, msg, 1, lp);
        send(WM_LBUTTONDOWN, at(1, 0));
        assert_eq!(windows_sys::Win32::UI::Input::KeyboardAndMouse::GetCapture(), bar);
        for d in 0..=l.bw { send(WM_MOUSEMOVE, at(1, d)); }
        std::thread::sleep(std::time::Duration::from_millis(420));
        send(WM_LBUTTONUP, at(2, 0));
        assert_eq!(row(), "(ba) c d");
        DestroyWindow(bar);
    }
}

fn lock_idx() -> usize { lock().items.iter().position(|i| matches!(i, StartItem::Group { .. })).unwrap() }

#[test]
fn whatever_is_done_every_app_stays_on_the_dock_once() {
    let names = "abcdefgh";
    let _one = dock(names, "[G]\n  a\n  b\n  c\n[H]\n  f\n  g");
    let mut seed = 11u64;
    for _ in 0..600 {
        seed = seed.wrapping_mul(6_364_136_223_846_793_005).wrapping_add(1_442_695_040_888_963_407);
        let pick = |n: u32| names.chars().nth((seed >> n) as usize % 8).unwrap();
        let (x, y) = (pick(20), pick(33));
        match seed >> 45 & 3 {
            0 | 1 => unsafe { join(&key(x), &key(y)) },
            2 => take_out(&format!(r"q:\{x}.lnk")),
            _ => _ = change(|l| l.ungroup((seed >> 50) as usize % 4)),
        }
        let mut all: Vec<char> = row().chars().filter(char::is_ascii_lowercase).collect();
        all.sort();
        assert_eq!(all.iter().collect::<String>(), names);
    }
}

/// The dock with groups, a drag that makes one, and the open group, painted by their own code into `GROUP_PICTURES`\*.bmp;
/// nothing is on screen: `cargo test -p topbar --bin topbar dock_group_pictures -- --ignored`
#[test]
#[ignore]
fn dock_group_pictures() {
    let Ok(dir) = std::env::var("GROUP_PICTURES") else { return };
    let _ = liquid::PICTURE.set(format!(r"{dir}\panel.bmp").into());
    unsafe {
        SetProcessDPIAware();
        winrust_common::style::load_private_fonts();
        crate::barmon::apply();
        let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_APARTMENTTHREADED);
        let (mut tok, mut inp): (usize, GdiplusStartupInput) = (0, zeroed());
        inp.GdiplusVersion = 1;
        GdiplusStartup(&mut tok, &inp, null_mut());
        crate::SCALE.set(1.0);
        let _one = dock("abcdefghijkl", "[Tools]\n  c\n  d\n  e\n  f\n  g\n  h\n[Media]\n  j\n  k");
        let mut files: Vec<PathBuf> = std::fs::read_dir(pin_dir()).map(|d| d.flatten().map(|e| e.path()).collect()).unwrap_or_default();
        files.extend(std::fs::read_dir(r"C:\ProgramData\Microsoft\Windows\Start Menu\Programs").unwrap().flatten().map(|e| e.path()));
        files.retain(|f| f.extension().is_some_and(|e| e == "lnk"));
        let mut n = 0;
        PINS.with_borrow_mut(|p| for f in files {
            let lnk = wide(&f.to_string_lossy());
            let target = lnk_target(&lnk);
            let icon = lnk_icon(&lnk, &target);
            if n < p.len() && !icon.is_null() && !target.is_empty() { (p[n].icon, p[n].target) = (icon, target); n += 1; }
        });
        crate::menubar::TEST_ON.set(true); // the dock beside a top bar
        BAR_P.set(1.0);
        let (w, h) = (fitted_w(1920), bar_height());
        let bar = CreateWindowExW(0, wide("STATIC").as_ptr(), null(), WS_POPUP, 300, 900, w, h, null_mut(), null_mut(), null_mut(), null());
        BAR.store(bar as isize, Relaxed);
        SHOWN.with_borrow_mut(|s| s[0].apps[1].wins = vec![7 as HWND]);
        BTNS.with_borrow_mut(|b| { b[3].wins = vec![7 as HWND]; b[1].wins = vec![8 as HWND] });
        let shot = |name: &str| {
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
            let (frame, w, h) = zoom::picture(frame, (w, h));
            let mut f = Vec::from(*b"BM");
            for v in [54 + frame.len() as u32 * 4, 0, 54, 40, w as u32, (-h) as u32, 32 << 16 | 1, 0, 0, 0, 0, 0, 0] { f.extend_from_slice(&v.to_le_bytes()); }
            f.extend(frame.iter().flat_map(|p| (p | 0xFF00_0000).to_le_bytes()));
            std::fs::write(format!(r"{dir}\{name}.bmp"), f).unwrap();
        };
        shot("rest");
        println!("{}", row());
        // a is dragged over b, waits there, and is let go
        let l = bar_layout(bar);
        let at = |i: i32, y: i32| (y as LPARAM) << 16 | (l.btn_pos(i) + l.bw / 2) as LPARAM;
        let send = |msg, lp| crate::bar_input::on_input(bar, msg, 1, lp);
        let y = h / 2;
        send(WM_LBUTTONDOWN, at(1, y));
        for d in 0..=l.bw { send(WM_MOUSEMOVE, at(1, y) + d as LPARAM); }
        std::thread::sleep(std::time::Duration::from_millis(200));
        send(WM_MOUSEMOVE, at(2, y));
        println!("early {}", ring_of('b'));
        std::thread::sleep(std::time::Duration::from_millis(400));
        send(WM_MOUSEMOVE, at(2, y) + 2);
        for _ in 0..12 { shot("held"); std::thread::sleep(std::time::Duration::from_millis(16)); }
        println!("held {}", ring_of('b'));
        send(WM_LBUTTONUP, at(2, y) + 2);
        println!("joined: {}", row());
        assert!(row().starts_with("(ba) ("), "{}", row());
        // a quick drag past a neighbour only changes the order
        let l = bar_layout(bar);
        let at = |i: i32| (y as LPARAM) << 16 | (l.btn_pos(i) + l.bw / 2) as LPARAM;
        send(WM_LBUTTONDOWN, at(3));
        for d in 0..=l.bw { send(WM_MOUSEMOVE, at(3) + d as LPARAM); }
        send(WM_LBUTTONUP, at(4));
        println!("moved: {}", row());
        // the open group
        fly::PREVIEW.store(true, Relaxed);
        fly::init(null_mut());
        SHOWN.with_borrow_mut(|s| { let i = s.iter().position(|g| g.name == "Tools").unwrap(); s[i].apps[1].wins = vec![7 as HWND] });
        let g = SHOWN.with_borrow(|s| s.iter().find(|g| g.name == "Tools").unwrap().idx);
        for (rename, name) in [(false, "open"), (true, "rename")] {
            fly::open_dock_group(g, 900, rename);
            let hw = fly::current_hwnd().unwrap();
            RedrawWindow(hw, null(), null_mut(), RDW_INVALIDATE | RDW_UPDATENOW);
            std::fs::copy(format!(r"{dir}\panel.bmp"), format!(r"{dir}\{name}.bmp")).unwrap();
        }
        // in the pane: the first app goes behind the second; then it is dragged out onto the dock
        let hw = fly::current_hwnd().unwrap();
        let p = |x: i32, y: i32| (y as LPARAM) << 16 | x as u16 as LPARAM;
        let drag = |to: (i32, i32)| {
            SendMessageW(hw, WM_LBUTTONDOWN, 1, p(62, 80));
            for i in 1..=8 { SendMessageW(hw, WM_MOUSEMOVE, 1, p(62 + (to.0 - 62) * i / 8, 80 + (to.1 - 80) * i / 8)); }
        };
        drag((180, 84));
        std::fs::copy(format!(r"{dir}\panel.bmp"), format!(r"{dir}\drag.bmp")).unwrap();
        SendMessageW(hw, WM_LBUTTONUP, 0, p(180, 84));
        settle();
        println!("in the pane: {}", row());
        assert!(row().contains("(dcefgh)"));
        drag((62, -60));
        assert!(!fly::any_open() && BUTTON_DRAG.with_borrow(|d| d.as_ref().is_some_and(|d| d.moved)));
        println!("out: {}", row());
        send(WM_MOUSEMOVE, at(1));
        send(WM_LBUTTONUP, at(1));
        println!("dropped: {}", row());
        assert!(row().contains("(cefgh)"));
        let g = lock().items.iter().position(|i| matches!(i, StartItem::Group { name, .. } if name == "Tools")).unwrap();
        fly::open_dock_group(g, 900, true);
        // renamed by typing
        let hw = fly::current_hwnd().unwrap();
        for c in "Work\r".encode_utf16() { SendMessageW(hw, WM_CHAR, c as usize, 0); }
        fly::close_now();
        println!("{}", lock().serialize());
        assert!(lock().serialize().contains("[Work]"));
    }
}

unsafe fn ring_of(c: char) -> f32 { group_drag::ring(&Some(key(c))) }
