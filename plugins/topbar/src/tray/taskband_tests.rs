use super::*;
use std::{sync::mpsc, time::{Duration, Instant}};
use windows::Win32::{
    System::Com::{CLSCTX_INPROC_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize},
    UI::Shell::{ITaskbarList, TaskbarList},
};
use windows_sys::Win32::System::{StationsAndDesktops::*, Threading::GetCurrentThreadId};

// The real COM client must finish while the private desktop's tray UI is not pumping.
// Only pump after the deadline on failure so even the original synchronous code can unwind.
#[test]
fn busy_tray_does_not_block_taskbar_list() {
    let _guard = TRAY_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    thread::spawn(|| unsafe {
        let original = GetThreadDesktop(GetCurrentThreadId());
        let name = wide(&format!("WinRustBandTest-{}", std::process::id()));
        let desk = CreateDesktopW(name.as_ptr(), null(), null(), 0,
            DESKTOP_CREATEWINDOW | DESKTOP_READOBJECTS | DESKTOP_WRITEOBJECTS, null());
        assert!(!desk.is_null());
        assert_ne!(SetThreadDesktop(desk), 0);
        windows_sys::Win32::UI::Input::Ime::ImmDisableIME(GetCurrentThreadId());
        let cls = wide("Shell_TrayWnd");
        let hi = GetModuleHandleW(null());
        RegisterClassW(&WNDCLASSW { lpfnWndProc: Some(tray_proc), hInstance: hi, lpszClassName: cls.as_ptr(), ..zeroed() });
        let host = CreateWindowExW(WS_EX_TOOLWINDOW, cls.as_ptr(), null(), WS_POPUP, 0, 0, 0, 0, null_mut(), null_mut(), hi, null());
        assert!(!host.is_null());
        SH_MSG.set(RegisterWindowMessageW(wide("SHELLHOOK").as_ptr()));
        let app = CreateWindowExW(0, wide("STATIC").as_ptr(), null(), WS_POPUP, 0, 0, 0, 0, null_mut(), null_mut(), hi, null());
        assert!(!app.is_null());
        install(host);
        let band = GetPropW(host, PROP);
        assert!(!band.is_null() && band != host, "task band failed to start");
        assert_ne!(GetWindowThreadProcessId(band, null_mut()), GetCurrentThreadId());
        // An external close request must not detach the published receiver.
        assert_ne!(SendMessageTimeoutW(band, WM_CLOSE, 0, 0, SMTO_ABORTIFHUNG, 2000, null_mut()), 0);
        assert_ne!(IsWindow(band), 0);
        let (ready, initialized) = mpsc::sync_channel(0);
        let (tx, rx) = mpsc::channel();
        let (desktop, window, tray) = (desk as usize, app as usize, host as usize);
        let client = thread::spawn(move || {
            assert_ne!(SetThreadDesktop(desktop as _), 0);
            assert_eq!(FindWindowW(wide("Shell_TrayWnd").as_ptr(), null()) as usize, tray);
            CoInitializeEx(None, COINIT_APARTMENTTHREADED).ok().unwrap();
            let list: ITaskbarList = CoCreateInstance(&TaskbarList, None, CLSCTX_INPROC_SERVER).unwrap();
            list.HrInit().unwrap();
            ready.send(()).unwrap();
            let now = Instant::now();
            let hwnd = windows::Win32::Foundation::HWND(window as _);
            for _ in 0..41 {
                list.DeleteTab(hwnd).unwrap();
                list.AddTab(hwnd).unwrap();
            }
            list.DeleteTab(hwnd).unwrap();
            tx.send(now.elapsed()).unwrap();
            drop(list);
            CoUninitialize();
        });
        // Test the dependency, not machine speed: the client must finish before
        // the UI pumps even one message. The timeout only bounds a failed test
        // on shared CI machines where other desktop tests can delay shell32.
        initialized.recv_timeout(Duration::from_secs(8)).expect("COM initialization");
        let early = rx.recv_timeout(Duration::from_secs(5));
        let mut m = zeroed();
        let end = Instant::now() + Duration::from_secs(3);
        let mut events = Vec::new();
        loop {
            let finished = client.is_finished();
            while PeekMessageW(&mut m, null_mut(), 0, 0, PM_REMOVE) != 0 {
                if m.hwnd == host && m.message == SH_MSG.get() && m.lParam == app as LPARAM {
                    events.push(m.wParam);
                }
                DispatchMessageW(&m);
            }
            if finished || Instant::now() >= end { break; }
            thread::sleep(Duration::from_millis(1));
        }
        assert!(client.is_finished());
        client.join().unwrap();
        let hidden = SKIP.with_borrow(|s| s.contains(&app));
        DestroyWindow(app);
        DestroyWindow(host);
        let end = Instant::now() + Duration::from_secs(1);
        while IsWindow(band) != 0 && Instant::now() < end { thread::sleep(Duration::from_millis(1)); }
        assert_eq!(IsWindow(band), 0, "receiver must exit when Explorer replaces the host");
        UnregisterClassW(cls.as_ptr(), hi);
        SetThreadDesktop(original);
        CloseDesktop(desk);
        eprintln!("83 calls with tray UI blocked: {early:?}");
        assert!(early.is_ok(), "ITaskbarList blocked on the tray UI");
        assert_eq!(events, [2, 1].into_iter().cycle().take(83).collect::<Vec<_>>());
        assert!(hidden, "the last DeleteTab must reach the UI in order");
    }).join().unwrap();
}
