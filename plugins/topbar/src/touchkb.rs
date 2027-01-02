//! The touch keyboard button (#195), on the bar and in Start's search field: the touch keyboard (TabTip), else the classic
//! on-screen keyboard (osk).
//!
//! Without Explorer nobody starts TabTip at sign-in, and only the running TabTip answers the switch below. It asks for
//! UIAccess, so it is started like osk, through the shell (#1539). `Toggle` answers S_OK whether or not a keyboard
//! appears: what counts is a keyboard on the screen, and osk opens when there is none after a moment.

use super::*;
use windows::Win32::System::Com::{CLSCTX_LOCAL_SERVER, COINIT_APARTMENTTHREADED, CoCreateInstance, CoInitializeEx, CoUninitialize};
use windows_sys::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};

// The touch keyboard's own switch: the COM object Windows' tray button uses (an undocumented but long-stable class). Starting
// TabTip.exe again does nothing while it already runs, which is how it sits from boot on under Explorer (#807).
#[windows::core::interface("37c994e7-432b-4834-a2f7-dce1f13b834b")]
unsafe trait ITipInvocation: windows::core::IUnknown {
    fn toggle(&self, wnd: *mut std::ffi::c_void) -> windows::core::HRESULT;
}

/// Shows or hides the keyboard. On its own thread: waiting for a keyboard must not hold up the bar.
pub(crate) fn toggle() {
    static BUSY: AtomicBool = AtomicBool::new(false); // a second click while the first one still waits
    crate::shared::spawn_one(&BUSY, || unsafe {
        let com = CoInitializeEx(None, COINIT_APARTMENTTHREADED).is_ok();
        switch();
        if com {
            CoUninitialize();
        }
    });
}

unsafe fn switch() {
    let osk = FindWindowW(wide("OSKMainClass").as_ptr(), null());
    if !osk.is_null() && IsWindowVisible(osk) != 0 {
        PostMessageW(osk, WM_SYSCOMMAND, SC_CLOSE as usize, 0); // the fallback of an earlier click: this one closes it
        return;
    }
    let hiding = shown();
    if let Some(tip) = running_tip() {
        let _ = tip.toggle(GetDesktopWindow());
    } else if start_tip() {
        // Windows 10 shows the keyboard as TabTip starts; asking then would hide it again
        if let Some(tip) = wait(3000, || running_tip()) && wait(500, || shown().then_some(())).is_none() {
            let _ = tip.toggle(GetDesktopWindow());
        }
    }
    if !hiding && wait(2000, || shown().then_some(())).is_none() {
        winrust_common::launch::program("osk.exe");
    }
}

/// The switch of the TabTip that runs. None = it does not run: the class has no program to start.
unsafe fn running_tip() -> Option<ITipInvocation> {
    let clsid = windows::core::GUID::from_u128(0x4ce576fa_83dc_4f88_951c_9d0782b4e376);
    CoCreateInstance(&clsid, None, CLSCTX_LOCAL_SERVER).ok()
}

fn start_tip() -> bool {
    std::env::var_os("CommonProgramFiles").map(|p| PathBuf::from(p).join(r"microsoft shared\ink\TabTip.exe"))
        .is_some_and(|exe| exe.is_file() && winrust_common::launch::program(&exe.to_string_lossy()))
}

/// Asks `f` every 50 ms until it has an answer, for `ms` at most.
fn wait<T>(ms: u32, f: impl Fn() -> Option<T>) -> Option<T> {
    (0..=ms / 50).find_map(|i| {
        if i > 0 {
            std::thread::sleep(std::time::Duration::from_millis(50));
        }
        f()
    })
}

/// The touch keyboard is on the screen. Looked up class by class with FindWindowEx: EnumWindows leaves out the windows
/// Windows 11 draws it in, and osk then opened over a keyboard that was already there.
unsafe fn shown() -> bool {
    HOSTS.iter().any(|(class, _)| {
        let name = wide(class);
        let mut h: HWND = null_mut();
        // the order of the windows can change on the way: never walk them forever
        for _ in 0..500 {
            h = FindWindowExW(null_mut(), h, name.as_ptr(), null());
            if h.is_null() {
                break;
            }
            if IsWindowVisible(h) == 0 {
                continue;
            }
            let mut cloaked = 0u32;
            DwmGetWindowAttribute(h, DWMWA_CLOAKED as u32, &mut cloaked as *mut u32 as *mut _, 4);
            let mut r: RECT = zeroed();
            GetWindowRect(h, &mut r);
            if is_keyboard(class, &exe_of(h), cloaked != 0, r.right - r.left, r.bottom - r.top) {
                return true;
            }
        }
        false
    })
}

/// The window classes the touch keyboard lives in, each with its program: Windows 10's own one (TabTip's path may be
/// unreadable), and Windows 11's, an app window of TextInputHost or, without Explorer, a frame of ShellAppRuntime around it.
const HOSTS: [(&str, &str); 3] = [
    ("IPTip_Main_Window", ""),
    ("Windows.UI.Core.CoreWindow", "TextInputHost.exe"),
    ("ApplicationFrameWindow", "ShellAppRuntime.exe"),
];

/// Whether a visible window is the touch keyboard. Its host keeps the window while the keyboard is away, cloaked or as a
/// small leftover; the app window classes are every Store app's, so there the program decides.
fn is_keyboard(class: &str, exe: &str, cloaked: bool, w: i32, h: i32) -> bool {
    let file = exe.rsplit('\\').next().unwrap_or("");
    let host = HOSTS.iter().any(|(c, program)| *c == class && (program.is_empty() || file.eq_ignore_ascii_case(program)));
    host && !cloaked && w >= 200 && h >= 150
}

#[cfg(test)]
mod tests {
    use super::*;

    const HOST: &str = r"C:\Windows\SystemApps\MicrosoftWindows.Client.CBS_cw5n1h2txyewy\TextInputHost.exe";
    const RUNTIME: &str = r"C:\Windows\System32\ShellAppRuntime.exe";

    #[test]
    fn only_a_keyboard_on_the_screen_counts() {
        let (win10, app, frame) = (HOSTS[0].0, HOSTS[1].0, HOSTS[2].0);
        assert!(is_keyboard(app, HOST, false, 1920, 600));
        assert!(is_keyboard(win10, "", false, 1200, 400));
        // Windows 11 without Explorer: the size it had there, and the same window while the keyboard is away
        assert!(is_keyboard(frame, RUNTIME, false, 1516, 898));
        assert!(!is_keyboard(frame, RUNTIME, true, 1516, 898));
        assert!(!is_keyboard(frame, RUNTIME, false, 258, 71));
        assert!(!is_keyboard(app, HOST, true, 1920, 1080));
        assert!(!is_keyboard(app, HOST, false, 1, 1));
        // every Store app's window has these classes too
        assert!(!is_keyboard(app, r"C:\Windows\SystemApps\ShellExperienceHost.exe", false, 1920, 600));
        assert!(!is_keyboard(frame, r"C:\Windows\System32\ApplicationFrameHost.exe", false, 1516, 898));
        assert!(!is_keyboard("Notepad", HOST, false, 1920, 600));
    }

    #[test]
    fn waiting_stops_at_the_first_answer_and_gives_up_in_time() {
        let calls = Cell::new(0);
        assert_eq!(wait(1000, || { calls.set(calls.get() + 1); (calls.get() == 2).then_some(7) }), Some(7));
        assert_eq!(calls.get(), 2);
        assert_eq!(wait(50, || { calls.set(calls.get() + 1); None::<()> }), None);
        assert_eq!(calls.get(), 4); // at once and after 50 ms
    }

    /// Run by hand, it opens and closes a keyboard on the screen:
    /// `cargo test -p topbar --bin topbar a_click_shows_a_keyboard -- --ignored --nocapture`
    #[test]
    #[ignore]
    fn a_click_shows_a_keyboard_and_the_next_one_puts_it_away() {
        let osk = || unsafe {
            let h = FindWindowW(wide("OSKMainClass").as_ptr(), null());
            !h.is_null() && IsWindowVisible(h) != 0
        };
        let touch = || unsafe { shown() };
        assert!(!touch() && !osk(), "a keyboard is already open");
        toggle();
        assert!(wait(8000, || (touch() || osk()).then_some(())).is_some());
        std::thread::sleep(std::time::Duration::from_millis(3000)); // the first click's thread is done
        println!("touch keyboard: {}, osk: {}", touch(), osk());
        assert!(touch() != osk(), "one keyboard, and it stays");
        toggle();
        assert!(wait(6000, || (!touch() && !osk()).then_some(())).is_some());
    }
}
