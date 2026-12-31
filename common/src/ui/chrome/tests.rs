use super::*;

#[test]
fn reveal_strips_follow_the_monitor_and_do_not_stack_with_work_area_insets() {
    let screen = RECT { left: -1920, top: -100, right: 0, bottom: 980 };
    let mut r = screen;
    reserve_appbars(&mut r, screen, |edge| matches!(edge, ABE_LEFT | ABE_BOTTOM));
    assert_eq!((r.left, r.top, r.right, r.bottom), (-1918, -100, 0, 978));
    r.left += 40;
    reserve_appbars(&mut r, screen, |_| true);
    assert_eq!((r.left, r.top, r.right, r.bottom), (-1878, -98, -2, 978));
}

#[test]
fn only_a_matching_caption_release_posts_a_command() {
    use std::ptr::null_mut;
    unsafe {
        let hwnd = CreateWindowExW(0, windows_sys::w!("STATIC"), null(), 0, 0, 0, 0, 0, HWND_MESSAGE, null_mut(), null_mut(), null());
        assert!(!hwnd.is_null());
        let send = |msg, hit: u32| message(hwnd, msg, hit as usize, 0, (0, 0), |_, _, _, _| HTCLIENT);
        let command = || {
            let mut m = MSG::default();
            (PeekMessageW(&mut m, hwnd, WM_SYSCOMMAND, WM_SYSCOMMAND, PM_REMOVE) != 0).then_some(m.wParam as u32)
        };
        for (msg, hit) in [(WM_NCLBUTTONUP, HTCAPTION), (WM_LBUTTONUP, 0), (WM_CAPTURECHANGED, 0),
                           (WM_CANCELMODE, 0), (WM_NCLBUTTONDOWN, HTCAPTION), (WM_NCMOUSELEAVE, 0)] {
            assert_eq!(send(WM_NCLBUTTONDOWN, HTCLOSE), Some(0));
            assert_eq!(send(msg, hit), None);
            assert_eq!(button_state(hwnd).1, 0);
            if msg == WM_CAPTURECHANGED { assert_eq!(button_state(hwnd).0, HTCLOSE); }
            assert_eq!(send(WM_NCLBUTTONUP, HTCLOSE), Some(0));
            assert_eq!(command(), None);
        }
        send(WM_NCLBUTTONDOWN, HTMINBUTTON);
        send(WM_NCLBUTTONUP, HTCLOSE);
        assert_eq!(command(), None);
        for (hit, cmd) in [(HTCLOSE, SC_CLOSE), (HTMINBUTTON, SC_MINIMIZE), (HTMAXBUTTON, SC_MAXIMIZE)] {
            send(WM_NCLBUTTONDOWN, hit);
            send(WM_NCLBUTTONUP, hit);
            assert_eq!(command(), Some(cmd));
            send(WM_NCLBUTTONUP, hit);
            assert_eq!(command(), None);
        }
        send(WM_NCDESTROY, 0);
        DestroyWindow(hwnd);
    }
}
