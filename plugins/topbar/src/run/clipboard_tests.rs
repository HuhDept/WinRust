//! Input forwarded to the controlled PC, not a foreground remote client sending input away.
use super::*;
use super::hook_match::{InjectedAction, InjectedChord, match_injected_chord, matches_clipboard, step_injected_gesture};
use sc::{MOD_ALT, MOD_CONTROL, MOD_SHIFT, MOD_WIN};

#[test]
fn clipboard_ownership_is_shared_with_the_physical_shortcut() {
    let default = Action::BarClip.default();
    let v = b'V' as u32;
    let remap = sc::parse_table("topbar.clipboard = Ctrl+Alt+V\n")[Action::BarClip as usize];
    for up in [false, true] {
        for (clip, mods, expected) in [
            (default, MOD_WIN, !up), (default, MOD_CONTROL, false), (default, MOD_WIN | MOD_SHIFT, false),
            (default, 0, false), (sc::NONE, MOD_WIN, false), (remap, MOD_WIN, false),
            (remap, MOD_CONTROL | MOD_ALT, true), (remap, MOD_CONTROL, false),
        ] {
            assert_eq!(matches_clipboard(clip, mods, v, up), expected);
            let injected = |remote, probe| match_injected_chord(v, mods, remote, up, probe, clip);
            assert_eq!(injected(false, false), expected.then_some(InjectedChord::Clipboard { mods }));
            assert_eq!(injected(true, false), None);
            assert_eq!(injected(false, true), None);
        }
    }
    for vk in [b'R' as u32, b'E' as u32, b'Q' as u32, b'I' as u32] {
        assert_eq!(match_injected_chord(vk, MOD_WIN, false, false, false, default), None);
    }
}

#[test]
fn forwarded_clipboard_masks_win_once_and_releases_even_if_the_order_changes() {
    let v = b'V' as u32;
    for win in [VK_LWIN as u32, VK_RWIN as u32] {
        let held = AtomicU32::new(0);
        let mask = AtomicBool::new(false);
        let step = |vk, down, g| step_injected_gesture(&held, &mask, vk, down, g);
        let chord = InjectedChord::Clipboard { mods: MOD_WIN };
        assert_eq!(step(win, true, None), InjectedAction::Pass);
        assert_eq!(step(v, true, Some(chord)), InjectedAction::Trigger(chord));
        assert_eq!(step(v, true, Some(chord)), InjectedAction::Swallow);
        assert_eq!(step(win, false, None), InjectedAction::MaskWinRelease);
        assert_eq!(step(win, false, None), InjectedAction::Pass);
        assert_eq!(step(v, false, None), InjectedAction::Swallow);
        assert_eq!(step(v, true, None), InjectedAction::Pass);
    }
}

#[test]
fn clipboard_remap_without_win_does_not_mask_a_later_win_release() {
    let held = AtomicU32::new(0);
    let mask = AtomicBool::new(false);
    let mods = MOD_CONTROL | MOD_ALT;
    let vk = b'V' as u32;
    let chord = InjectedChord::Clipboard { mods };
    assert_eq!(chord.mask_mods(), MOD_ALT);
    assert_eq!(InjectedChord::Clipboard { mods: MOD_CONTROL | MOD_SHIFT }.mask_mods(), 0);
    let step = |vk, down, g| step_injected_gesture(&held, &mask, vk, down, g);
    assert_eq!(step(vk, false, Some(chord)), InjectedAction::Pass, "unmatched key-up");
    assert_eq!(step(vk, true, Some(chord)), InjectedAction::Trigger(chord));
    assert_eq!(step(vk, true, Some(chord)), InjectedAction::Swallow);
    assert_eq!(step(vk, false, None), InjectedAction::Swallow);
    assert_eq!(step(VK_LWIN as u32, false, None), InjectedAction::Pass);
}

// Exercise the real hook callback and bar message on a private desktop. No hook is installed,
// no system input is sent, and the panel has no clipboard listener or saved history.
#[test]
#[ignore = "requires a Windows desktop; run alone with default shortcuts"]
fn forwarded_win_v_toggles_the_panel_once_per_press() {
    use windows_sys::Win32::{System::{StationsAndDesktops::*, Threading::GetCurrentThreadId}, UI::Input::Ime::ImmDisableIME};
    unsafe {
        let thread = GetCurrentThreadId();
        let original = GetThreadDesktop(thread);
        let name = wide(&format!("WinRustClipboardTest-{}", std::process::id()));
        let desk = CreateDesktopW(name.as_ptr(), null(), null(), 0, DESKTOP_CREATEWINDOW | DESKTOP_READOBJECTS | DESKTOP_WRITEOBJECTS, null());
        assert!(!desk.is_null());
        assert_ne!(SetThreadDesktop(desk), 0);
        ImmDisableIME(thread);
        let bar = CreateWindowExW(0, wide("STATIC").as_ptr(), null(), 0, 0, 0, 0, 0, HWND_MESSAGE, null_mut(), GetModuleHandleW(null()), null());
        assert!(!bar.is_null());
        BAR.store(bar as isize, Relaxed);
        let event = |vk: u16, down: bool, extra: usize, lower: u32| {
            let (msg, flags) = if down { (WM_KEYDOWN, 0) } else { (WM_KEYUP, LLKHF_UP) };
            let k = KBDLLHOOKSTRUCT { vkCode: vk as u32, flags: LLKHF_INJECTED | flags | lower, dwExtraInfo: extra, ..Default::default() };
            kb_hook(0, msg as _, &k as *const _ as LPARAM)
        };
        let key = |vk, down| event(vk, down, 0, 0);
        let mut m = zeroed();
        let take = |msg: &mut MSG| PeekMessageW(msg, bar, WIN_V, WIN_V, PM_REMOVE) != 0;
        for (explorer, remote, win, open) in [
            (true, false, VK_LWIN, None), (false, true, VK_LWIN, None),
            (false, false, VK_LWIN, Some(true)), (false, false, VK_RWIN, Some(false)),
        ] {
            EXPLORER_UP.store(explorer, Relaxed);
            REMOTE_FG.store(remote, Relaxed);
            key(win, true);
            let v = b'V' as u16;
            for (tag, flags) in [(SYNTH_TAG, 0), (PROBE_TAG, 0), (0, LLKHF_LOWER_IL_INJECTED)] {
                assert_eq!(event(v, true, tag, flags), 0);
                assert_eq!(event(v, false, tag, flags), 0);
                assert!(!take(&mut m));
            }
            let handled = open.is_some() as isize;
            assert_eq!(key(v, true), handled, "first press: explorer={explorer}, remote client={remote}");
            assert_eq!(key(v, true), handled, "auto-repeat");
            if win == VK_RWIN { key(win, false); }
            assert_eq!(key(v, false), handled, "release");
            if win == VK_LWIN { key(win, false); }
            assert_eq!(WIN_DOWN.load(Relaxed), 0);
            if let Some(visible) = open {
                assert!(take(&mut m), "missing WIN_V");
                crate::bar_proc::wndproc(bar, m.message, m.wParam, m.lParam);
                assert_eq!(hist::is_open(), visible);
                let popup = FindWindowW(wide("WinRustClipboard").as_ptr(), null());
                assert_eq!(!popup.is_null(), visible);
                if visible {
                    UpdateWindow(popup);
                    assert_ne!(IsWindowVisible(popup), 0);
                    assert!(!MonitorFromWindow(popup, MONITOR_DEFAULTTONULL).is_null());
                }
            }
            assert!(!take(&mut m), "unexpected WIN_V");
        }
        BAR.store(0, Relaxed);
        DestroyWindow(bar);
        SetThreadDesktop(original);
        CloseDesktop(desk);
    }
}
