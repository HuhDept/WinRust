//! The touch keyboard button (#195, #807): ask the running TabTip to toggle the keyboard, start TabTip when it is not running,
//! and open the classic on-screen keyboard when none of that put a keyboard on screen, so a click is never silent.
//! TabTip is single-instance and on Windows 11 the text input service starts it at boot: spawning it again does nothing.
use super::*;
use std::ffi::c_void;

/// Whether a visible top-level window is the touch keyboard: the classic IPTip_Main_Window, or a window of TextInputHost /
/// TabTip (Windows 11 draws the keyboard there) that really is on screen: their helper windows are tiny, cloaked or hidden.
pub(super) fn keyboard_window(class: &str, exe: &str, cloaked: bool, w: i32, h: i32) -> bool {
    if cloaked || w < 100 || h < 50 {
        return false;
    }
    class.eq_ignore_ascii_case("IPTip_Main_Window") || exe.ends_with("textinputhost.exe") || exe.ends_with("tabtip.exe")
}

/// A touch keyboard is on screen now.
unsafe fn shown() -> bool {
    unsafe extern "system" fn each(h: HWND, lp: LPARAM) -> i32 {
        if IsWindowVisible(h) == 0 {
            return 1;
        }
        let mut cloaked = 0u32;
        DwmGetWindowAttribute(h, 14, &mut cloaked as *mut _ as *mut _, 4);
        let mut r: RECT = zeroed();
        GetWindowRect(h, &mut r);
        let mut c = [0u16; 64];
        let n = GetClassNameW(h, c.as_mut_ptr(), 64) as usize;
        if keyboard_window(&String::from_utf16_lossy(&c[..n]), &exe_of(h), cloaked != 0, r.right - r.left, r.bottom - r.top) {
            *(lp as *mut bool) = true;
            return 0;
        }
        1
    }
    let mut found = false;
    EnumWindows(Some(each), &mut found as *mut _ as LPARAM);
    found
}

/// Waits up to `ms` for the keyboard to appear (or, when it was up, to go away). true = it changed.
unsafe fn changed(was: bool, ms: u64) -> bool {
    let end = now_ms() + ms;
    while now_ms() < end {
        if shown() != was {
            return true;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
    shown() != was
}

/// ITipInvocation::Toggle of the running TabTip. false = TabTip does not answer (not running, or the call failed).
unsafe fn tip_toggle() -> bool {
    use windows::{
        Win32::System::Com::{CLSCTX_INPROC_HANDLER, CLSCTX_LOCAL_SERVER, CoCreateInstance},
        core::{GUID, IUnknown},
    };
    let clsid = GUID::from_u128(0x4ce576fa_83dc_4f88_951c_9d0782b4e376); // UIHostNoLaunch: only exists while TabTip runs
    let iid = GUID::from_u128(0x37c994e7_432b_4834_a2f7_dce1f13b834b); // ITipInvocation
    let Ok(unk) = CoCreateInstance::<_, IUnknown>(&clsid, None, CLSCTX_INPROC_HANDLER | CLSCTX_LOCAL_SERVER) else { return false };
    let mut tip: *mut c_void = null_mut();
    if unk.query(&iid, &mut tip).is_err() || tip.is_null() {
        return false;
    }
    // IUnknown's three methods, then Toggle(HWND)
    let vtbl = *(tip as *const *const usize);
    let toggle: unsafe extern "system" fn(*mut c_void, HWND) -> i32 = std::mem::transmute(*vtbl.add(3));
    let release: unsafe extern "system" fn(*mut c_void) -> u32 = std::mem::transmute(*vtbl.add(2));
    let ok = toggle(tip, GetDesktopWindow()) >= 0;
    release(tip);
    ok
}

/// Starts TabTip or osk the way the shell does. Both ask for UI access in their manifest, which only ShellExecute grants
/// (through the AppInfo service): started with CreateProcess they quit at once and nothing showed (#807).
unsafe fn shell_start(exe: &str) -> bool {
    ShellExecuteW(null_mut(), wide("open").as_ptr(), wide(exe).as_ptr(), null(), null(), SW_SHOWNORMAL) as isize > 32
}

/// Asks TabTip to toggle the keyboard as soon as it answers: a TabTip just started registers what it is asked through a
/// moment later.
unsafe fn tip_toggle_within(ms: u64) -> bool {
    let end = now_ms() + ms;
    loop {
        if tip_toggle() {
            return true;
        }
        if now_ms() >= end {
            return false;
        }
        std::thread::sleep(std::time::Duration::from_millis(100));
    }
}

unsafe fn run() {
    // the on-screen keyboard we opened last time: a second click closes it
    let osk = FindWindowW(wide("OSKMainClass").as_ptr(), null());
    if !osk.is_null() {
        PostMessageW(osk, WM_CLOSE, 0, 0);
        return;
    }
    let _ = windows::Win32::System::Com::CoInitializeEx(None, windows::Win32::System::Com::COINIT_MULTITHREADED);
    let was = shown();
    if tip_toggle() {
        if changed(was, 1000) {
            return;
        }
    } else if let Some(tip) = std::env::var_os("CommonProgramFiles").map(|p| PathBuf::from(p).join(r"microsoft shared\ink\TabTip.exe")).filter(|p| p.is_file()) {
        // not running: Windows 10 shows the keyboard as TabTip starts, Windows 11 only once TabTip is asked
        if shell_start(&tip.to_string_lossy()) && (changed(was, 1200) || tip_toggle_within(1500) && changed(was, 1000)) {
            return;
        }
    }
    // nothing showed up (a keyboard that comes shows within a few hundred ms; Windows 11 holds the touch keyboard back while
    // a hardware keyboard is attached): the classic on-screen keyboard, never a silent click
    if !was {
        shell_start("osk.exe");
    }
}

/// The touch keyboard button and the keyboard glyph in Start's search field. On a thread of its own: it waits for the answer.
pub fn toggle() {
    std::thread::spawn(|| unsafe { run() });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_window_really_on_screen_counts_as_the_keyboard() {
        assert!(keyboard_window("IPTip_Main_Window", r"c:\program files\common files\microsoft shared\ink\tabtip.exe", false, 1920, 330));
        assert!(keyboard_window("Windows.UI.Core.CoreWindow", r"c:\windows\systemapps\microsoftwindows.client.cbs_cw5n1h2txyewy\textinputhost.exe", false, 1280, 360));
        assert!(!keyboard_window("IPTip_Main_Window", "", true, 1920, 330), "cloaked: hidden by DWM");
        assert!(!keyboard_window("IPTip_Main_Window", "", false, 1, 1), "a helper window");
        assert!(!keyboard_window("Windows.UI.Core.CoreWindow", r"c:\windows\systemapps\x\textinputhost.exe", false, 0, 0));
        assert!(!keyboard_window("Notepad", r"c:\windows\notepad.exe", false, 800, 600));
    }
}
