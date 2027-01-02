//! topbar: bringing a window to the front, opening and closing apps.
//! (split out of main.rs; shares its items through `super::*`).

use super::*;

// windows topbar itself minimized while maximized: they must come back maximized even if the placement flags lost it (#268)

mod focus;
pub(crate) mod here;
mod launch;
mod restore;
mod switch;
mod unpark;
mod wheel;

pub(crate) use focus::{PROBE_TAG, SYNTH_TAG, force_fg, clear_toggle, toggle_window, minimize, note_minimize, bring, bring_fast, bring_group, click_group, key_input, tap_e8, masked_release};
pub(crate) use restore::{activate_card, restore_card};
#[cfg(test)]
pub(crate) use focus::synth_tag;
pub(crate) use switch::invalidate as invalidate_switches;
pub(crate) use unpark::needs_restore;
#[cfg(test)]
pub(crate) use unpark::parked;
pub(crate) use launch::{close_window, shift_click, launch_instance, open, open_settings_shortcut, open_game_bar, activate_request, activate_here, activate_app, open_uri_request, open_uri_here, open_uri, packaged};
pub(crate) use wheel::{wheel_cycle, wheel_window, wheel_window_enabled, wheel_window_mode};
#[cfg(test)]
use launch::{GAME_BAR_AUMID, GAME_BAR_URI, instance_click, direct_app, run_game_bar, shortcut_target_id};

#[cfg(test)]
// the unpark fallbacks share the process-wide minimize epoch, so tests that trigger them must not run concurrently
pub(crate) static UNPARK_TEST_LOCK: std::sync::Mutex<()> = std::sync::Mutex::new(());

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rapid_clicks_alternate_minimize_and_restore_without_lockout() {
        use focus::{LastToggle, PENDING_MS, ToggleAction::{Minimize, Restore}, choose_toggle};
        // spam burst while Windows has not yet applied ShowWindowAsync or switch-thread restore
        let a1 = choose_toggle(None, 11, true, false, 11, 0);
        assert_eq!(a1, Minimize);
        let l1 = Some(LastToggle { window: 11, action: a1, prev_fg: 11, at: 0 });
        let a2 = choose_toggle(l1, 11, true, false, 11, 80); // still looks active: must restore, not drop
        assert_eq!(a2, Restore);
        let l2 = Some(LastToggle { window: 11, action: a2, prev_fg: 11, at: 80 });
        let a3 = choose_toggle(l2, 11, false, true, 11, 160); // still looks iconic: must minimize
        assert_eq!(a3, Minimize);
        let l3 = Some(LastToggle { window: 11, action: a3, prev_fg: 11, at: 160 });
        assert_eq!(choose_toggle(l3, 11, false, true, 0, 240), Restore);
        // after PENDING_MS, live state wins (e.g. window refused to minimize)
        assert_eq!(choose_toggle(l1, 11, true, false, 11, PENDING_MS + 1), Minimize);
        // another window or a third foreground app ignores the previous pending toggle
        assert_eq!(choose_toggle(l1, 22, true, false, 22, 40), Minimize);
        assert_eq!(choose_toggle(l2, 11, false, false, 99, 120), Restore);
        // u32 tick wraparound
        let wrap = Some(LastToggle { window: 11, action: Minimize, prev_fg: 11, at: u32::MAX - 20 });
        assert_eq!(choose_toggle(wrap, 11, true, false, 11, 30), Restore);
    }

    #[test]
    fn only_packaged_ids_go_to_the_activation_manager() {
        assert!(packaged("Microsoft.WindowsTerminal_8wekyb3d8bbwe!App"));
        assert!(!packaged("Microsoft.Windows.RemoteDesktop"));
    }

    #[test]
    fn the_helper_gets_the_app_id_after_its_flag() {
        let args = |a: &[&str]| a.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        assert_eq!(activate_request(&args(&["topbar.exe", "--activate", "Pkg_8wekyb3d8bbwe!App"])), Some("Pkg_8wekyb3d8bbwe!App"));
        assert_eq!(activate_request(&args(&["topbar.exe", "--activate"])), None);
        assert_eq!(activate_request(&args(&["topbar.exe", "--activate", " "])), None);
        assert_eq!(activate_request(&args(&["topbar.exe"])), None);
        assert_eq!(activate_request(&args(&["topbar.exe", "--preview", "menu"])), None);
        assert_eq!(open_uri_request(&args(&["topbar.exe", "--open-uri", "ms-crossdevice-share:x"])), Some("ms-crossdevice-share:x"));
        assert_eq!(open_uri_request(&args(&["topbar.exe", "--open-uri"])), None);
        assert_eq!(open_uri_request(&args(&["topbar.exe", "--open-uri", " "])), None);
    }

    #[test]
    fn open_uri_allows_only_phone_link_schemes() {
        use super::launch::allowed_uri;
        for ok in ["ms-crossdevice-share:?scenarioId=WinShareSendFiles", "ms-phone:photos", "MS-PHONE:photos"] {
            assert!(allowed_uri(ok), "{ok} should be allowed");
        }
        for bad in [
            "", "file:///C:/Windows/System32/cmd.exe", "http://example.com", "ms-settings:", "ms-phone2:x",
            r"\\server\share", r"C:\Windows\notepad.exe", " ms-phone:photos", "ms-phone",
        ] {
            assert!(!allowed_uri(bad), "{bad} should be rejected");
        }
    }

    use windows_sys::Win32::System::SystemServices::{MK_CONTROL, MK_LBUTTON, MK_MBUTTON, MK_SHIFT};

    #[test]
    fn only_a_plain_shift_left_click_requests_an_instance() {
        let keys = MK_LBUTTON | MK_SHIFT;
        assert!(instance_click(WM_LBUTTONDOWN, keys, false));
        for other in [MK_LBUTTON, MK_LBUTTON | MK_CONTROL, keys | MK_CONTROL, keys | MK_MBUTTON] {
            assert!(!instance_click(WM_LBUTTONDOWN, other, false));
        }
        assert!(!instance_click(WM_LBUTTONDOWN, keys, true));
        assert!(!instance_click(WM_MBUTTONDOWN, MK_MBUTTON | MK_SHIFT, false));
        assert!(!instance_click(WM_RBUTTONDOWN, keys, false));
    }

    #[test]
    fn a_store_shortcut_launches_its_own_app_of_the_package() {
        const CODEX: &str = r"c:\program files\windowsapps\openai.codex_26.1218.6710.0_x64__2p2nqsd0c76g0\chatgpt.exe";
        const CHATGPT: &str = "OpenAI.Codex_2p2nqsd0c76g0!App";
        const SKYDIVE: &str = "OpenAI.Codex_2p2nqsd0c76g0!Skydive";
        // the Apps folder lists Skydive before ChatGPT on some PCs
        let codex = || vec![("Skydive".to_string(), SKYDIVE.to_string()), ("ChatGPT".to_string(), CHATGPT.to_string())];
        let names = |n: &[&str]| n.iter().map(|s| s.to_string()).collect::<Vec<_>>();
        // a pin .lnk that points straight at ChatGPT.exe with no AppUserModelID of its own starts ChatGPT, not Skydive
        assert_eq!(shortcut_target_id(CODEX, "", &names(&["chatgpt.exe", "chatgpt"]), &codex()), Some(CHATGPT.to_string()));
        // a shortcut carrying the AppUserModelID of one app of the package starts that app
        assert_eq!(shortcut_target_id(CODEX, SKYDIVE, &names(&["chatgpt"]), &codex()), Some(SKYDIVE.to_string()));
        assert_eq!(shortcut_target_id(CODEX, CHATGPT, &names(&["skydive"]), &codex()), Some(CHATGPT.to_string()));
        assert_eq!(shortcut_target_id(CODEX, SKYDIVE, &[], &[]), Some(SKYDIVE.to_string()));
        // a package of one app (WhatsApp) starts it without a name to match
        const WHATSAPP: &str = r"c:\program files\windowsapps\5319275a.whatsappdesktop_2.2522.3.0_x64__cv1g1gvanyjgm\whatsapp.root.exe";
        let id = "5319275A.WhatsAppDesktop_cv1g1gvanyjgm!App";
        let whatsapp = vec![("WhatsApp".to_string(), id.to_string())];
        assert_eq!(shortcut_target_id(WHATSAPP, "", &[], &whatsapp), Some(id.to_string()));
        // nothing to go on, or not a package folder at all: no app id
        assert_eq!(shortcut_target_id(CODEX, "", &[], &[]), None);
        assert_eq!(shortcut_target_id(r"c:\program files\app\app.exe", "", &names(&["app"]), &codex()), None);
        assert_eq!(shortcut_target_id("", "", &[], &codex()), None);
    }

    #[test]
    fn game_bar_activates_package_first_and_falls_back_to_uri() {
        let log = RefCell::new(Vec::new());
        assert!(run_game_bar(
            |id| { log.borrow_mut().push(format!("act:{id}")); true },
            |uri| { log.borrow_mut().push(format!("uri:{uri}")); true },
        ));
        assert_eq!(*log.borrow(), vec![format!("act:{GAME_BAR_AUMID}")]);

        log.borrow_mut().clear();
        assert!(run_game_bar(
            |id| { log.borrow_mut().push(format!("act:{id}")); false },
            |uri| { log.borrow_mut().push(format!("uri:{uri}")); true },
        ));
        assert_eq!(*log.borrow(), vec![format!("act:{GAME_BAR_AUMID}"), format!("uri:{GAME_BAR_URI}")]);

        assert!(!run_game_bar(|_| false, |_| false));
    }

    #[test]
    fn shift_click_does_not_run_the_shell_or_a_store_host_directly() {
        assert!(direct_app(r"C:\Program Files\App\App.EXE"));
        for path in ["", "Folder.lnk", "notes.txt", "ApplicationFrameHost.exe", r"C:\Windows\Explorer.exe", r"C:\Program Files\WindowsApps\Package\app.exe"] {
            assert!(!direct_app(path), "{path}");
        }
        // a UIAccess app (osk.exe) exits when created directly; it must go through the shell
        let osk = r"C:\Windows\System32\osk.exe";
        if std::path::Path::new(osk).exists() {
            assert!(!direct_app(osk), "a UIAccess app only starts through the shell");
        }
    }

    #[test]
    fn a_parked_wpf_window_takes_the_maximize_path() {
        use unpark::{RestorePlan, restore_plan};
        // Visual Studio parks at (-32000,-32000) without WS_MINIMIZE, keeping flags=2, showCmd=3 (#4134)
        assert_eq!(restore_plan(false, true, false, 0x0002, 3, true, false), RestorePlan::Maximize);
        // placement flags can be lost while showCmd still asks for maximized
        assert_eq!(restore_plan(false, true, false, 0, 3, true, false), RestorePlan::Maximize);
    }

    #[test]
    fn a_parked_restored_window_takes_the_restore_path() {
        use unpark::{RestorePlan, restore_plan};
        // minimized while restored, then parked off-screen: SetWindowPlacement with SW_SHOWNORMAL must move it back
        assert_eq!(restore_plan(false, true, false, 0, 1, true, false), RestorePlan::Restore);
        assert_eq!(restore_plan(false, true, false, 0, 2, true, false), RestorePlan::Restore);
        assert_eq!(restore_plan(true, true, false, 0, 1, true, false), RestorePlan::Restore);
        // iconic window remembered as maximized still restores maximized even if GetWindowPlacement failed
        assert_eq!(restore_plan(true, true, true, 0, 2, false, false), RestorePlan::Maximize);
        // non-iconic parked window with no placement data falls back to Restore
        assert_eq!(restore_plan(false, true, true, 0, 3, false, false), RestorePlan::Restore);
        // iconic window with stale showCmd=3 but neither WPF_RESTORETOMAXIMIZED nor WAS_MAX is not forced maximized
        assert_eq!(restore_plan(true, true, false, 0, 3, true, false), RestorePlan::Restore);
        // shrunk bare fullscreen game (#3496) takes Restore when parked off-screen, never Maximize
        assert_eq!(restore_plan(false, true, true, 0x0002, 3, true, true), RestorePlan::Restore);
        // iconic WAS_MAX / WPF_RESTORETOMAXIMIZED windows are never demoted out of Maximize (#268)
        assert_eq!(restore_plan(true, true, true, 0, 2, true, true), RestorePlan::Maximize);
        assert_eq!(restore_plan(true, true, false, 0x0002, 2, true, true), RestorePlan::Maximize);
        // framed Visual Studio / browser that previously entered fullscreen still unparks maximized (shrunk_fullscreen=false)
        assert_eq!(restore_plan(false, true, false, 0x0002, 3, true, false), RestorePlan::Maximize);
    }

    #[test]
    fn normal_restore_and_maximize_paths_are_unchanged() {
        use unpark::{RestorePlan, restore_plan};
        assert_eq!(restore_plan(false, false, false, 0, 1, true, false), RestorePlan::Foreground);
        assert_eq!(restore_plan(false, false, false, 0x0002, 3, true, false), RestorePlan::Foreground); // visible maximized
        assert_eq!(restore_plan(true, false, false, 0x0002, 2, true, false), RestorePlan::Maximize);
        assert_eq!(restore_plan(true, false, true, 0, 2, true, false), RestorePlan::Maximize);
        assert_eq!(restore_plan(true, false, false, 0, 1, true, false), RestorePlan::Restore);
        assert_eq!(restore_plan(true, true, false, 0x0002, 2, true, false), RestorePlan::Maximize);
    }

    #[test]
    fn placing_a_window_only_unparks_non_iconic_windows_with_usable_normal_rects() {
        use unpark::placement_action;
        assert_eq!(placement_action(false, true, false, false, true, false), (false, false)); // GetWindowPlacement failed
        assert_eq!(placement_action(false, true, false, true, true, false), (false, false));
        // ordinary minimized windows never go through pre-emptive SetWindowPlacement (#4835)
        assert_eq!(placement_action(true, true, true, false, true, false), (false, false));
        assert_eq!(placement_action(true, true, true, true, true, false), (false, false));
        assert_eq!(placement_action(true, true, true, true, false, false), (false, false));
        // genuinely parked non-iconic WPF window (#4134)
        assert_eq!(placement_action(false, true, true, false, true, false), (true, false)); // on-monitor normal rect: no clamp
        assert_eq!(placement_action(false, true, true, true, true, false), (true, true)); // off-monitor usable normal rect: clamp
        // degenerate/tiny normal rect or shrunk fullscreen game: skip pre-emptive SetWindowPlacement (#4835, #3496)
        assert_eq!(placement_action(false, true, true, true, false, false), (false, false));
        assert_eq!(placement_action(false, true, true, false, false, false), (false, false));
        assert_eq!(placement_action(false, true, true, true, true, true), (false, false));
    }

    #[test]
    fn a_parked_card_keeps_maximized_state_and_falls_back_with_the_same_command() {
        use unpark::{card_fallback_cmd, parked_was_max};
        assert!(parked_was_max(false, 0x0002, 3, true)); // VS: flags=2, showCmd=3
        assert!(parked_was_max(false, 0, 3, true)); // flags lost, showCmd=3 heuristic
        assert!(!parked_was_max(false, 0, 1, true)); // parked while restored
        assert!(parked_was_max(true, 0, 1, true)); // remembered maximized
        assert!(!parked_was_max(false, 0x0002, 3, false)); // no placement data
        assert_eq!(card_fallback_cmd(true), 3); // SW_SHOWMAXIMIZED
        assert_eq!(card_fallback_cmd(false), 9); // SW_RESTORE
    }

    #[test]
    fn a_window_that_ignored_placement_is_unparked_by_the_fallback() {
        use windows_sys::Win32::UI::WindowsAndMessaging::{DispatchMessageW, MSG, PM_REMOVE, PeekMessageW};
        let _guard = UNPARK_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        unsafe {
            let w = CreateWindowExW(WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, wide("STATIC").as_ptr(), null(), WS_OVERLAPPEDWINDOW, 0, 0, 300, 200, null_mut(), null_mut(), GetModuleHandleW(null()), null());
            assert!(!w.is_null());
            // SetWindowPlacement succeeds with an on-monitor normal rect, but WPF leaves the frame parked
            let mut wp: WINDOWPLACEMENT = zeroed();
            wp.length = size_of::<WINDOWPLACEMENT>() as u32;
            assert!(GetWindowPlacement(w, &mut wp) != 0);
            wp.rcNormalPosition = RECT { left: 0, top: 0, right: 300, bottom: 200 };
            wp.showCmd = 1;
            assert!(SetWindowPlacement(w, &wp) != 0);
            SetWindowPos(w, null_mut(), -32000, -32000, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
            assert!(parked(w));
            unpark::unpark_later(w, false);
            for _ in 0..100 {
                let mut msg: MSG = zeroed();
                while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 { DispatchMessageW(&msg); }
                if !parked(w) { break; }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            let ok = !parked(w);
            DestroyWindow(w);
            assert!(ok);
        }
    }

    #[test]
    fn a_minimize_within_the_settle_window_cancels_the_fallback() {
        use windows_sys::Win32::UI::WindowsAndMessaging::{DispatchMessageW, MSG, PM_REMOVE, PeekMessageW};
        let _guard = UNPARK_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        unsafe {
            let w = CreateWindowExW(WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, wide("STATIC").as_ptr(), null(), WS_OVERLAPPEDWINDOW, 0, 0, 300, 200, null_mut(), null_mut(), GetModuleHandleW(null()), null());
            assert!(!w.is_null());
            let mut wp: WINDOWPLACEMENT = zeroed();
            wp.length = size_of::<WINDOWPLACEMENT>() as u32;
            assert!(GetWindowPlacement(w, &mut wp) != 0);
            wp.rcNormalPosition = RECT { left: 0, top: 0, right: 300, bottom: 200 };
            wp.showCmd = 1;
            assert!(SetWindowPlacement(w, &wp) != 0);
            SetWindowPos(w, null_mut(), -32000, -32000, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
            assert!(parked(w));
            unpark::unpark_later(w, false);
            // a second minimize within the settle window (WPF parks non-iconically, so IsIconic stays 0)
            focus::minimize(null_mut());
            std::thread::sleep(std::time::Duration::from_millis(160));
            let mut msg: MSG = zeroed();
            while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 { DispatchMessageW(&msg); }
            let ok = parked(w);
            DestroyWindow(w);
            assert!(ok);
        }
    }

    #[test]
    fn a_new_minimize_invalidates_a_pending_unpark_fallback() {
        let _guard = UNPARK_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let epoch = focus::minimize_epoch();
        unsafe { focus::minimize(null_mut()); } // bumps the minimize generation without any window
        assert!(unpark::minimize_since(epoch));
    }

    #[test]
    fn a_window_parked_off_all_monitors_is_detected() {
        unsafe {
            let w = CreateWindowExW(WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, wide("STATIC").as_ptr(), null(), WS_OVERLAPPEDWINDOW, 0, 0, 300, 200, null_mut(), null_mut(), GetModuleHandleW(null()), null());
            assert!(!w.is_null());
            SetWindowPos(w, null_mut(), -32000, -32000, 237, 39, SWP_NOZORDER | SWP_NOACTIVATE);
            assert!(parked(w));
            assert!(needs_restore(w));
            SetWindowPos(w, null_mut(), 0, 0, 237, 39, SWP_NOZORDER | SWP_NOACTIVATE);
            assert!(!parked(w));
            assert!(!needs_restore(w));
            DestroyWindow(w);
        }
    }

    #[test]
    fn restore_card_on_minimized_maximized_window_restores_maximized_without_shrinking_to_a_strip() {
        use windows_sys::Win32::UI::WindowsAndMessaging::{DispatchMessageW, MSG, PM_REMOVE, PeekMessageW};
        let _guard = UNPARK_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        unsafe {
            let w = CreateWindowExW(WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, wide("STATIC").as_ptr(), null(), WS_OVERLAPPEDWINDOW, 40, 40, 480, 320, null_mut(), null_mut(), GetModuleHandleW(null()), null());
            assert!(!w.is_null());
            let mut wp: WINDOWPLACEMENT = zeroed();
            wp.length = size_of::<WINDOWPLACEMENT>() as u32;
            assert!(GetWindowPlacement(w, &mut wp) != 0);
            wp.flags = 0x0002; // WPF_RESTORETOMAXIMIZED
            wp.showCmd = 2; // SW_SHOWMINIMIZED
            wp.rcNormalPosition = RECT { left: 40, top: 40, right: 520, bottom: 360 };
            assert!(SetWindowPlacement(w, &wp) != 0);
            assert!(IsIconic(w) != 0);
            restore_card(w);
            for _ in 0..50 {
                let mut msg: MSG = zeroed();
                while PeekMessageW(&mut msg, null_mut(), 0, 0, PM_REMOVE) != 0 { DispatchMessageW(&msg); }
                if IsIconic(w) == 0 && IsZoomed(w) != 0 { break; }
                std::thread::sleep(std::time::Duration::from_millis(10));
            }
            let restored_max = IsIconic(w) == 0 && IsZoomed(w) != 0;
            let mut r: RECT = zeroed();
            GetWindowRect(w, &mut r);
            let mut after: WINDOWPLACEMENT = zeroed();
            after.length = size_of::<WINDOWPLACEMENT>() as u32;
            assert!(GetWindowPlacement(w, &mut after) != 0);
            DestroyWindow(w);
            assert!(restored_max, "restore_card must restore a WPF_RESTORETOMAXIMIZED window straight to maximized");
            assert!(!unpark::is_degenerate_rect(r), "restored rect must not collapse into a tiny strip: {:?}", (r.left, r.top, r.right, r.bottom));
            assert!(!unpark::is_degenerate_rect(after.rcNormalPosition), "normal rect must remain intact");
        }
    }

    #[test]
    fn place_parked_for_maximized_window_does_not_bake_a_tiny_strip_into_normal_rect() {
        let _guard = UNPARK_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        unsafe {
            let w = CreateWindowExW(WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, wide("STATIC").as_ptr(), null(), WS_OVERLAPPEDWINDOW, 0, 0, 300, 200, null_mut(), null_mut(), GetModuleHandleW(null()), null());
            assert!(!w.is_null());
            SetWindowPos(w, null_mut(), -32000, -32000, 237, 39, SWP_NOZORDER | SWP_NOACTIVATE);
            assert!(parked(w));
            unpark::place_parked(w, 3); // SW_SHOWMAXIMIZED
            let mut wp: WINDOWPLACEMENT = zeroed();
            wp.length = size_of::<WINDOWPLACEMENT>() as u32;
            assert!(GetWindowPlacement(w, &mut wp) != 0);
            let zoomed = IsZoomed(w) != 0;
            let still_parked = parked(w);
            DestroyWindow(w);
            assert!(!still_parked);
            assert!(zoomed);
            assert!(!unpark::is_degenerate_rect(wp.rcNormalPosition), "maximized normal rect must not be a tiny strip: {:?}", (wp.rcNormalPosition.left, wp.rcNormalPosition.top, wp.rcNormalPosition.right, wp.rcNormalPosition.bottom));
        }
    }

    #[test]
    fn bring_ex_foreground_clears_stale_remembered_maximized_state() {
        let _guard = UNPARK_TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        unsafe {
            let w = CreateWindowExW(WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW, wide("STATIC").as_ptr(), null(), WS_OVERLAPPEDWINDOW, 40, 40, 320, 240, null_mut(), null_mut(), GetModuleHandleW(null()), null());
            assert!(!w.is_null());
            focus::set_maximized(w, true);
            assert!(focus::has_maximized(w));
            // `w` is already on-monitor and non-iconic, so `bring_ex` takes `RestorePlan::Foreground` and must clear stale WAS_MAX.
            restore::bring_ex(w, true, false, None);
            let still_max = focus::has_maximized(w);
            DestroyWindow(w);
            assert!(!still_max, "RestorePlan::Foreground must clear stale WAS_MAX left by an AsyncShow fallback");
        }
    }
}
