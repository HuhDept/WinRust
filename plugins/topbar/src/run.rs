//! topbar: run (split out of main.rs; shares its items through `super::*`).
use super::*;

static TILE_KEY_DOWN: AtomicBool = AtomicBool::new(false);

/// The Windows "Run" box. `rundll32 shell32.dll,#61` cannot do it: ordinal 61 is RunFileDlg(hwnd, icon, dir, title,
/// prompt, flags) and rundll32 passes other arguments. Its own thread: the box runs a modal loop until closed.
pub(crate) fn run_dialog() {
    std::thread::spawn(|| unsafe {
        let sh = LoadLibraryW(wide("shell32.dll").as_ptr());
        if let Some(f) = GetProcAddress(sh, 61 as *const u8) {
            type RunFileDlg =
                unsafe extern "system" fn(HWND, HICON, *const u16, *const u16, *const u16, u32);
            std::mem::transmute::<unsafe extern "system" fn() -> isize, RunFileDlg>(f)(
                null_mut(),
                null_mut(),
                null(),
                null(),
                null(),
                0,
            );
        }
    });
}

/// Win+R and the Start menu's "Run": rs-launcher's own Run mode when it runs (history, folder completion, the WinRust
/// look), else the Windows box.
pub(crate) unsafe fn run_box() {
    let mut h: HWND = null_mut();
    EnumWindows(Some(find_launcher), &mut h as *mut _ as LPARAM);
    if h.is_null() {
        return run_dialog();
    }
    let mut pid = 0;
    GetWindowThreadProcessId(h, &mut pid);
    AllowSetForegroundWindow(pid); // the card must take the keyboard, or the typing goes to the window below
    PostMessageW(h, WM_HOTKEY, 2, 0); // id 2: Run mode (1 is its Alt+Space)
}

/// The bar's own hook keeps only what the ReShell FSM does not own: the Alt+Tab switcher, the
/// volume / injected-PrtSc keys without explorer, and Ctrl+Alt+T tiling. Every Win-chord (Start,
/// Run, Search, Win+Shift+S, Win+I/V/X, desktops, the app dock, layout switching) arrives as a
/// `ShellEvent` over the ReShell IPC broker - one low-level hook owns the Win keys, and the
/// duplicated chord logic here is gone.
pub(crate) unsafe extern "system" fn kb_hook(n: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if n >= 0 {
        let k = &*(l as *const KBDLLHOOKSTRUCT);
        let down0 = w == WM_KEYDOWN as usize || w == WM_SYSKEYDOWN as usize;
        // without explorer nobody handles the volume keys, and Surface's power + volume-up arrives as an injected Win+PrtSc
        if !EXPLORER_UP.load(Relaxed) {
            let vol = [
                (VK_VOLUME_UP, 0usize),
                (VK_VOLUME_DOWN, 1),
                (VK_VOLUME_MUTE, 2),
            ]
            .into_iter()
            .find(|&(vk, _)| k.vkCode == vk as u32);
            if let Some((_, v)) = vol {
                if down0 {
                    PostMessageW(BAR.load(Relaxed) as HWND, VOLKEY, v, 0);
                }
                return 1;
            }
            if k.vkCode == VK_SNAPSHOT as u32 && k.flags & LLKHF_INJECTED != 0 {
                if down0 {
                    PostMessageW(BAR.load(Relaxed) as HWND, SNIP, 1, 0);
                }
                return 1;
            }
        }
        // Ctrl+Alt+T runs the same tiling action as the bar settings window, once per key press.
        if k.vkCode == b'T' as u32 && k.flags & LLKHF_INJECTED == 0 {
            let held = |vk: u16| GetAsyncKeyState(vk as i32) < 0;
            if !down0 {
                if TILE_KEY_DOWN.swap(false, Relaxed) {
                    return 1;
                }
            } else if held(VK_CONTROL)
                && held(VK_MENU)
                && !held(VK_SHIFT)
                && !held(VK_LWIN)
                && !held(VK_RWIN)
            {
                if !TILE_KEY_DOWN.swap(true, Relaxed) {
                    PostMessageW(BAR.load(Relaxed) as HWND, TILE_WINDOWS, 0, 0);
                }
                return 1;
            }
        }
        let down = down0;
        let bar = BAR.load(Relaxed) as HWND;
        // Alt+Tab: our own switcher. Without explorer Windows only flips to the next window blindly, and a fullscreen
        // game often takes the focus straight back.
        if k.vkCode == VK_TAB as u32
            && k.flags & LLKHF_ALTDOWN != 0
            && GetAsyncKeyState(VK_CONTROL as i32) >= 0
        {
            if down {
                SWITCHING.store(true, Relaxed);
                PostMessageW(
                    bar,
                    ALT_TAB,
                    (GetAsyncKeyState(VK_SHIFT as i32) < 0) as usize,
                    0,
                );
            }
            return 1;
        }
        if SWITCHING.load(Relaxed) {
            if k.vkCode == VK_ESCAPE as u32 && down {
                SWITCHING.store(false, Relaxed);
                PostMessageW(bar, ALT_UP, 1, 0);
                return 1;
            }
            // the switcher owns these keys while open (they must not reach the app behind it, #92)
            if matches!(
                k.vkCode as u16,
                VK_LEFT | VK_RIGHT | VK_UP | VK_DOWN | VK_DELETE | VK_RETURN
            ) {
                if down {
                    match k.vkCode as u16 {
                        VK_LEFT | VK_UP => {
                            PostMessageW(bar, ALT_TAB, 1, 0);
                        }
                        VK_RIGHT | VK_DOWN => {
                            PostMessageW(bar, ALT_TAB, 0, 0);
                        }
                        VK_DELETE => {
                            PostMessageW(bar, ALT_UP, 2, 0);
                        }
                        _ => {
                            // Enter: switch now; the Alt release afterwards must not open the menu bar
                            SWITCHING.store(false, Relaxed);
                            PostMessageW(bar, ALT_UP, 0, 0);
                            keys(&[0xE8]);
                        }
                    }
                }
                return 1;
            }
            if matches!(k.vkCode as u16, VK_LMENU | VK_RMENU | VK_MENU) && !down {
                SWITCHING.store(false, Relaxed);
                keys(&[0xE8]); // the target app must not take the lone Alt release as "open the menu bar"
                PostMessageW(bar, ALT_UP, 0, 0);
            }
        }
    }
    CallNextHookEx(null_mut(), n, w, l)
}

// ---------- the ReShell broker: Win-chords arrive as ShellEvents ----------

/// Subscribes to the ReShell broker and turns `ShellEvent`s back into the bar's own messages -
/// the same posts the removed Win-chord hook used to make, now owned by one system hook.
pub(crate) fn subscribe_reshell() {
    winrust_common::reshell_ipc::subscribe(
        winrust_common::reshell_ipc::TOPIC_SHELL,
        |ev| unsafe { handle_shell_event(ev) },
        |_| {}, // state reloads: the bar re-reads style/language every frame already
    );
}

/// Tell the shell whether the real Explorer is up: the FSM gates Win+V and the layout switcher on it.
pub(crate) fn broadcast_explorer_state(up: bool) {
    if let Some(c) =
        winrust_common::reshell_ipc::Client::connect(winrust_common::reshell_ipc::TOPIC_GLOBAL)
    {
        c.broadcast_state(
            winrust_common::reshell_ipc::TOPIC_GLOBAL,
            if up { b"explorer=1" } else { b"explorer=0" },
        );
    }
}

unsafe fn handle_shell_event(ev: winrust_common::reshell_ipc::ShellEvent) {
    use winrust_common::reshell_ipc::ShellEvent as SE;
    let bar = BAR.load(Relaxed) as HWND;
    match ev {
        SE::ToggleStart => {
            PostMessageW(bar, WIN_START, 0, 0);
        }
        SE::OpenRun => run_box(),
        SE::OpenSearch => {
            // our search card when it runs (rust-search switches Windows' own search off, so Win+S opened nothing)
            let h = FindWindowW(wide("rs_launcher").as_ptr(), std::ptr::null());
            if !h.is_null() {
                let mut pid = 0;
                GetWindowThreadProcessId(h, &mut pid);
                AllowSetForegroundWindow(pid);
                PostMessageW(h, WM_HOTKEY, 1, 0); // id 1: search mode, like its Alt+Space
            }
        }
        SE::Screenshot => {
            PostMessageW(bar, SNIP, 0, 0);
        } // wp 0: Win+Shift+S region clip
        SE::OpenSettings => {
            winrust_common::settings::open("ms-settings:");
        }
        SE::WinX => {
            PostMessageW(bar, WIN_X, 0, 0);
        }
        SE::WinV => {
            PostMessageW(bar, WIN_V, 0, 0);
        }
        SE::NextLayout(back) => {
            PostMessageW(bar, NEXT_LANG, back as usize, 0);
        }
        SE::AppDock(n) => {
            PostMessageW(bar, WIN_NUM, n as usize, 0);
        }
        SE::WindowMenu | SE::OpenFiles | SE::ShowDesktop | SE::DesktopSwitch(_) => {} // owned by the shell itself
    }
}

// ---------- drawing ----------
