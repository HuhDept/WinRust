use super::*;

#[test]
fn a_menus_name_loses_its_letter_and_keeps_its_shortcut() {
    assert_eq!(menus::label("&File"), ("File".into(), "".into()));
    assert_eq!(menus::label("Save &as...\tCtrl+Shift+S"), ("Save as...".into(), "Ctrl+Shift+S".into()));
    assert_eq!(menus::label("Find && &replace"), ("Find & replace".into(), "".into()));
    assert_eq!((menus::letter("Find && &replace"), menus::letter("Help"), menus::letter("a&")), (Some('r'), None, None));
}

#[test]
fn what_is_hidden_of_a_window() {
    let never = || -> i32 { panic!("not asked") };
    assert_eq!(place::hidden(23, 0, None, 18, never), 23); // Windows' title bar
    assert_eq!(place::hidden(43, 0, None, 18, never), 43); // and the menu row under it
    assert_eq!(place::hidden(23, 20, None, 18, never), 43); // a menu row the app draws
    assert_eq!(place::hidden(43, 20, Some(false), 18, never), 0); // the user wants it
    assert_eq!(place::hidden(0, 0, None, 18, || 0), 0); // tabs up there: it stays
    assert_eq!(place::hidden(1, 20, Some(true), 18, || 32), 32);
}

#[test]
fn windows_lets_a_window_only_so_far_up() {
    let up = |px| place::reach(px, 28, 43, 5);
    assert_eq!([0, 23, 28, 43, 60].map(up), [0, 23, 28, 43, 60]);
    assert_eq!((up(41), up(32)), (43, 28)); // two px more, or a strip of the row stays
}

#[test]
fn a_window_that_goes_back_is_left_alone() {
    let mut m = place::Moves::default();
    let moved = (0..400u64).filter(|i| m.may(100_000 + i * 100)).count(); // tried ten times a second for 40 s
    assert_eq!((moved, m.quiet(140_000)), (5, true));
    let mut slow = place::Moves::default();
    assert_eq!((0..60u64).filter(|i| slow.may(100_000 + i * 3_500)).count(), 5 + 5); // back after 3.5 s each time, for 3.5 minutes
    let mut fine = place::Moves::default();
    assert!((0..20u64).all(|i| fine.may(100_000 + i * 8_000))); // minimized and back now and then
}

#[test]
fn a_row_with_something_to_use_in_it_is_no_title() {
    assert_eq!(place::row_height(10, 64, |_, y| y < 32), 32);
    assert_eq!(place::row_height(10, 64, |x, y| y < 32 && x > 35), 0); // buttons or tabs at the left
    assert_eq!(place::row_height(10, 64, |_, _| false), 0);
    assert_eq!(place::row_height(10, 64, |_, _| true), 0); // an app that moves by any place has no row
}

#[test]
fn the_choice_per_app_is_read_as_it_is_written() {
    assert_eq!(place::parse("+WhatsApp.exe\r\n-epic.exe\n\nrubbish\n+\n"), [("whatsapp.exe".to_string(), true), ("epic.exe".to_string(), false)]);
}

#[test]
fn only_apps_with_their_own_kind_of_menu_are_asked_for_it() {
    assert!(auto::may_ask("HwndWrapper[App.exe;;1]") && auto::may_ask("Qt683QWindowIcon"));
    assert!(!auto::may_ask("Chrome_WidgetWin_1") && !auto::may_ask("MozillaWindowClass") && !auto::may_ask("Notepad++"));
}

/// The Oxid dock beside a top bar, on this test's own thread. False: this PC's bar is not at the bottom.
fn bar() -> bool {
    i18n::style::set_own_style(i18n::style::OwnStyle::Fixed(i18n::style::Style::Mac));
    TEST_ON.set(true);
    mac_dock()
}

#[test]
fn the_buttons_stand_in_the_far_corner_beside_the_clock() {
    if !bar() { return; }
    unsafe {
        let plain = as_group(|| layout(1920)).clock.1;
        assert_eq!(hit(1919, 1920), None);
        SHOWN.set(Front { win: 1, menus: Vec::new() });
        assert_eq!([1919, 1860, 1801].map(|x| hit(x, 1920)), [Some(CLOSE), Some(RESTORE), Some(MIN)]);
        let clock = as_group(|| layout(1920)).clock.1;
        assert_eq!(clock, plain - 3 * sc(40));
        assert_eq!(hit(clock - 1, 1920), None);
        assert_eq!(room(), 0); // the dock's own layout is not touched
    }
}

unsafe extern "system" fn plain_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    thread_local! { static SEEN: Cell<usize> = const { Cell::new(0) }; }
    match msg {
        WM_COMMAND => { SEEN.set(SEEN.get() * 1000 + wp); 0 }
        WM_APP => SEEN.replace(0) as LRESULT,
        _ => DefWindowProcW(h, msg, wp, lp),
    }
}

unsafe fn pump() {
    let mut m: MSG = zeroed();
    for _ in 0..20 {
        while PeekMessageW(&mut m, null_mut(), 0, 0, PM_REMOVE) != 0 { DispatchMessageW(&m); }
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// A real window: `cargo test -p topbar title_row -- --ignored`. It shows for a moment.
#[test]
#[ignore]
fn title_row_goes_under_the_bar_and_comes_back() {
    unsafe {
        windows_sys::Win32::UI::HiDpi::SetThreadDpiAwarenessContext(windows_sys::Win32::UI::HiDpi::DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        barmon::apply();
        if !bar() { return; }
        let class = wide("topbar_title_test");
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(plain_proc), lpszClassName: class.as_ptr(), hbrBackground: 6 as _, ..zeroed() });
        let (menu, file) = (CreateMenu(), CreatePopupMenu());
        AppendMenuW(file, MF_STRING, 77, wide("&Open\tCtrl+O").as_ptr());
        AppendMenuW(menu, MF_POPUP, file as usize, wide("&File").as_ptr());
        for menu in [menu, null_mut()] {
        let names: &[&str] = if menu.is_null() { &[] } else { &["File"] };
        let w = CreateWindowExW(WS_EX_NOACTIVATE, class.as_ptr(), wide("test").as_ptr(), WS_OVERLAPPEDWINDOW, 300, 200, 600, 400, null_mut(), menu, null_mut(), null());
        let front = GetForegroundWindow();
        ShowWindow(w, SW_SHOWMAXIMIZED);
        pump();
        let (mut before, mut after, mut c): (RECT, RECT, POINT) = (zeroed(), zeroed(), zeroed());
        GetWindowRect(w, &mut before);
        assert_eq!(menus::names(w).iter().map(|m| m.name.as_str()).collect::<Vec<_>>(), names);
        place::fit(w);
        pump();
        GetWindowRect(w, &mut after);
        ClientToScreen(w, &mut c);
        assert_eq!((c.y, after.bottom, IsZoomed(w) != 0), (barmon::top() + height(), before.bottom, true));
        assert!(lifted(w) && place::hides(w));
        // minimized and back: Windows puts it where it maximizes, we put it up again
        ShowWindow(w, SW_MINIMIZE);
        ShowWindow(w, SW_RESTORE);
        pump();
        std::thread::sleep(std::time::Duration::from_millis(200));
        place::fit(w);
        pump();
        ClientToScreen(w, { c = zeroed(); &mut c });
        assert_eq!(c.y, barmon::top() + height());
        menus::send(w, file, 0, 77); // what is picked arrives once
        pump();
        assert_eq!(SendMessageW(w, WM_APP, 0, 0), 77);
        // the bar that runs on this PC acts on the window in front: not on this one, then
        SetForegroundWindow(front);
        std::thread::sleep(std::time::Duration::from_millis(400));
        pump();
        place::all_back();
        let (mut stood, mut m): (Vec<(i32, i32)>, MSG) = (Vec::new(), zeroed());
        for _ in 0..100 {
            while PeekMessageW(&mut m, null_mut(), 0, 0, PM_REMOVE) != 0 { DispatchMessageW(&m); }
            GetWindowRect(w, &mut after);
            if stood.last() != Some(&(after.top, after.bottom)) { stood.push((after.top, after.bottom)); }
            std::thread::sleep(std::time::Duration::from_millis(1));
        }
        assert!(stood.contains(&(before.top, before.bottom)) && !lifted(w), "{stood:?}");
        let mut area: RECT = zeroed();
        SystemParametersInfoW(SPI_GETWORKAREA, 0, &mut area as *mut _ as *mut _, 0);
        assert!(!moving() && area.top == barmon::top() + height()); // the work area is as it was
        DestroyWindow(w);
        }
    }
}

/// `TITLE_OF`: the title of an open WPF or Qt window with a menu; its menus are printed and the first one is opened.
#[test]
#[ignore]
fn an_app_that_draws_its_menus_is_asked() {
    unsafe {
        let Ok(title) = std::env::var("TITLE_OF") else { return };
        let w = FindWindowW(null(), wide(&title).as_ptr());
        assert!(!w.is_null());
        assert!(auto::names(w).is_empty()); // asked in the background
        std::thread::sleep(std::time::Duration::from_millis(1500));
        let names: Vec<String> = auto::names(w).into_iter().map(|m| m.name).collect();
        println!("{names:?} row {}", auto::row(w));
        assert!(!names.is_empty() && auto::row(w) > 10);
        auto::open(w, 0);
        std::thread::sleep(std::time::Duration::from_millis(800));
    }
}
