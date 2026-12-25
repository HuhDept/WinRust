//! The Win key on its own opens veloce's launcher instead of the Start menu. A low-level keyboard hook watches the
//! keys; `WinKey` decides (pure, tested anywhere), `sys` is the hook. Win plus any other key is a Windows shortcut
//! (Win+E, Win+R, Win+L...) and passes untouched. Same approach as topbar's Start key (plugins/topbar/src/run.rs).

pub const VK_LWIN: u32 = 0x5B;
pub const VK_RWIN: u32 = 0x5C;
/// An unassigned key. Windows opens Start on a Win release only when no other key came since the Win press, so a tap
/// of this one before the release keeps Start shut. Other programs (topbar, Windows itself) use it the same way.
pub const VK_UNASSIGNED: u32 = 0xE8;
/// The mark (`dwExtraInfo`) on every key veloce sends itself, so its own hook knows them.
pub const OURS: usize = 0x5645_4C4F;

/// Whether a key event is not the user's. A key a program sent (`sent`) may be the user's all the same: remote tools
/// (TailRemote, RustDesk) and the on-screen keyboard type that way. With `remote_keys` on they count, as they do for
/// Windows; veloce's own never do.
pub fn not_the_users(sent: bool, extra: usize, remote_keys: bool) -> bool {
    sent && (extra == OURS || !remote_keys)
}

/// What the hook has seen of the Win keys.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct WinKey {
    /// LWin 1, RWin 2: held right now.
    held: u8,
    /// A Win key went down and nothing else since.
    alone: bool,
}

impl WinKey {
    /// One key event. True when this is the release of a Win key pressed on its own: open the launcher.
    /// `injected`: not the user's (see `not_the_users`). Those never start or end a Win press of ours (veloce's own
    /// keys must not open the launcher), but an injected key between Win down and up still makes it a
    /// shortcut, as it does for Windows.
    pub fn event(&mut self, vk: u32, down: bool, injected: bool) -> bool {
        let bit = match vk {
            VK_LWIN => 1,
            VK_RWIN => 2,
            _ => {
                if down {
                    self.alone = false;
                }
                return false;
            }
        };
        if injected {
            if !down {
                self.held &= !bit;
            }
            return false;
        }
        if down {
            // Auto-repeat sends more downs while the key is held: only the first one starts a press.
            if self.held & bit == 0 {
                self.alone = self.held == 0;
            }
            self.held |= bit;
            return false;
        }
        let was_held = self.held & bit != 0;
        self.held &= !bit;
        let lone = was_held && self.alone && self.held == 0;
        if self.held == 0 {
            self.alone = false;
        }
        lone
    }

    /// Forget the press under way: the Win key now belongs to someone else (a remote desktop window).
    pub fn cancel(&mut self) {
        self.alone = false;
    }
}

/// A Win shortcut veloce answers while it has the taskbar's place: the ones the hidden Windows taskbar answered.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Combo {
    /// Win+1 … Win+9, Win+0: the dock's app at this place (0 is the first).
    Dock(usize),
    /// Win+A: quick settings.
    Quick,
    /// Win+V: clipboard history.
    Clips,
    /// Win+N: notifications.
    Notes,
}

impl Combo {
    /// The combo of a key pressed with Win held, if veloce answers it.
    pub fn of(vk: u32) -> Option<Combo> {
        match vk {
            0x31..=0x39 => Some(Combo::Dock((vk - 0x31) as usize)),
            0x30 => Some(Combo::Dock(9)),
            0x41 => Some(Combo::Quick),
            0x56 => Some(Combo::Clips),
            0x4E => Some(Combo::Notes),
            _ => None,
        }
    }

    /// As a message's wParam, and back.
    pub fn code(self) -> usize {
        match self {
            Combo::Dock(i) => i,
            Combo::Quick => 100,
            Combo::Clips => 101,
            Combo::Notes => 102,
        }
    }

    pub fn from_code(c: usize) -> Option<Combo> {
        match c {
            0..=9 => Some(Combo::Dock(c)),
            100 => Some(Combo::Quick),
            101 => Some(Combo::Clips),
            102 => Some(Combo::Notes),
            _ => None,
        }
    }
}

impl WinKey {
    /// Whether a Win key is held now (by the user, not a program).
    pub fn held(&self) -> bool {
        self.held != 0
    }
}

/// Windows whose program forwards Win and its shortcuts to another computer: Remote Desktop, Hyper-V, VMware.
/// The Win key there is theirs, not ours.
pub fn remote_class(class: &str) -> bool {
    matches!(class, "TscShellContainerClass" | "TSSHELLWND" | "VMUIFrame" | "VMPlayerFrame" | "VMwareUnityHostWndClass")
}

#[cfg(windows)]
pub mod sys {
    use super::{Combo, OURS, VK_UNASSIGNED, WinKey, not_the_users, remote_class};
    use std::cell::Cell;
    use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering};
    use windows::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
    use windows::Win32::System::LibraryLoader::GetModuleHandleW;
    use windows::Win32::System::Threading::{GetCurrentThread, SetThreadPriority, THREAD_PRIORITY_TIME_CRITICAL};
    use windows::Win32::UI::Input::KeyboardAndMouse::{
        INPUT, INPUT_0, INPUT_KEYBOARD, KEYBD_EVENT_FLAGS, KEYBDINPUT, KEYEVENTF_EXTENDEDKEY, KEYEVENTF_KEYUP, SendInput, VIRTUAL_KEY,
    };
    use windows::Win32::UI::WindowsAndMessaging::{
        CallNextHookEx, GetClassNameW, GetForegroundWindow, GetMessageW, HHOOK, KBDLLHOOKSTRUCT, LLKHF_INJECTED, MSG, PostMessageW,
        SetTimer, SetWindowsHookExW, UnhookWindowsHookEx, WH_KEYBOARD_LL, WM_KEYDOWN, WM_SYSKEYDOWN, WM_TIMER,
    };

    /// Posted to veloce's host window when Win was pressed and released on its own.
    pub const WM_APP_START: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 3;
    /// Posted when Win plus a key veloce answers was pressed; wParam is `Combo::code`.
    pub const WM_APP_COMBO: u32 = windows::Win32::UI::WindowsAndMessaging::WM_APP + 5;
    /// Windows silently drops a low-level hook that once answers too slowly (a busy boot); it is set again this often.
    const REHOOK_MS: u32 = 30_000;

    /// The host window (as a number: a handle cannot cross threads) and whether the Win key is ours right now.
    static HOST: AtomicIsize = AtomicIsize::new(0);
    static ENABLED: AtomicBool = AtomicBool::new(false);
    /// Whether keys sent by a remote tool count as typed (`remote_keys`).
    static REMOTE_KEYS: AtomicBool = AtomicBool::new(true);

    thread_local! {
        /// The hook runs only on its own thread, so its state needs no lock.
        static STATE: Cell<WinKey> = Cell::new(WinKey::default());
        /// The key of a combo swallowed and still down (its repeats and release are swallowed too), and whether a combo
        /// was swallowed during this Win press: its release then must not open Start.
        static COMBO_KEY: Cell<u32> = const { Cell::new(0) };
        static COMBO_IN_PRESS: Cell<bool> = const { Cell::new(false) };
    }

    /// Starts the hook thread; the Win key stays Windows' until `set_enabled(true)`.
    pub fn start(host: HWND) {
        HOST.store(host.0 as isize, Ordering::SeqCst);
        std::thread::spawn(|| {
            // SAFETY: plain calls on this thread. Every key typed anywhere waits for this hook: it must run at once,
            // even when a game keeps every core busy.
            unsafe {
                let _ = SetThreadPriority(GetCurrentThread(), THREAD_PRIORITY_TIME_CRITICAL);
                let mut hook = install();
                let _ = SetTimer(None, 0, REHOOK_MS, None);
                let mut m = MSG::default();
                // Hook callbacks run inside GetMessageW on this thread, so swapping the hook here never sees a key twice.
                while GetMessageW(&mut m, None, 0, 0).as_bool() {
                    if m.message == WM_TIMER {
                        if let Some(new) = install() {
                            if let Some(old) = hook.replace(new) {
                                let _ = UnhookWindowsHookEx(old);
                            }
                        }
                    }
                }
            }
        });
    }

    /// Whether a lone Win opens the launcher: on while veloce has the taskbar's place and `win_key` is set.
    /// `remote_keys`: keys a remote tool sends count too.
    pub fn set_enabled(on: bool, remote_keys: bool) {
        REMOTE_KEYS.store(remote_keys, Ordering::SeqCst);
        ENABLED.store(on, Ordering::SeqCst);
    }

    fn install() -> Option<HHOOK> {
        // SAFETY: a hook procedure of this module, for the whole desktop.
        unsafe {
            let module = GetModuleHandleW(None).ok()?;
            SetWindowsHookExW(WH_KEYBOARD_LL, Some(hook_proc), Some(module.into()), 0).ok()
        }
    }

    /// Releases the Win key `vk` with an unassigned key tap before it, in one SendInput call so no real key lands in
    /// between: Windows sees Win+something and opens no Start. False when Windows took none or only part of it.
    fn release_quietly(vk: u32) -> bool {
        let key = |vk: u32, flags: KEYBD_EVENT_FLAGS| INPUT {
            r#type: INPUT_KEYBOARD,
            Anonymous: INPUT_0 { ki: KEYBDINPUT { wVk: VIRTUAL_KEY(vk as u16), wScan: 0, dwFlags: flags, time: 0, dwExtraInfo: OURS } },
        };
        let v = [key(VK_UNASSIGNED, KEYBD_EVENT_FLAGS(0)), key(VK_UNASSIGNED, KEYEVENTF_KEYUP), key(vk, KEYEVENTF_KEYUP | KEYEVENTF_EXTENDEDKEY)];
        // SAFETY: the array outlives the call.
        unsafe { SendInput(&v, size_of::<INPUT>() as i32) == v.len() as u32 }
    }

    fn foreground_is_remote() -> bool {
        let mut buf = [0u16; 64];
        // SAFETY: the buffer outlives the call.
        let n = unsafe { GetClassNameW(GetForegroundWindow(), &mut buf) };
        n > 0 && remote_class(&String::from_utf16_lossy(&buf[..n as usize]))
    }

    extern "system" fn hook_proc(code: i32, wp: WPARAM, lp: LPARAM) -> LRESULT {
        if code >= 0 && ENABLED.load(Ordering::Relaxed) {
            // SAFETY: for WH_KEYBOARD_LL, lParam points to this struct for the length of the call.
            let k = unsafe { &*(lp.0 as *const KBDLLHOOKSTRUCT) };
            let down = wp.0 == WM_KEYDOWN as usize || wp.0 == WM_SYSKEYDOWN as usize;
            let injected = not_the_users(k.flags.0 & LLKHF_INJECTED.0 != 0, k.dwExtraInfo, REMOTE_KEYS.load(Ordering::Relaxed));
            let is_win = k.vkCode == super::VK_LWIN || k.vkCode == super::VK_RWIN;
            // Win+1…9, Win+A, Win+N and Win+V: the hidden taskbar answered them; now veloce does. The key never reaches Windows.
            if !is_win && !injected {
                if COMBO_KEY.get() == k.vkCode {
                    if !down {
                        COMBO_KEY.set(0);
                    }
                    return LRESULT(1);
                }
                let held = STATE.with(|s| s.get().held());
                if down && held && !foreground_is_remote() {
                    if let Some(c) = Combo::of(k.vkCode) {
                        STATE.with(|s| {
                            let mut st = s.get();
                            st.event(k.vkCode, true, false); // not a lone Win any more
                            s.set(st);
                        });
                        COMBO_KEY.set(k.vkCode);
                        COMBO_IN_PRESS.set(true);
                        let host = HWND(HOST.load(Ordering::SeqCst) as *mut core::ffi::c_void);
                        // SAFETY: posting to veloce's own host window.
                        let _ = unsafe { PostMessageW(Some(host), WM_APP_COMBO, WPARAM(c.code()), LPARAM(0)) };
                        return LRESULT(1);
                    }
                }
            }
            // The Win release after a swallowed combo: Windows saw no other key, so it would open Start.
            if is_win && !down && !injected && COMBO_IN_PRESS.get() {
                let still_held = STATE.with(|s| {
                    let mut st = s.get();
                    st.event(k.vkCode, false, false);
                    s.set(st);
                    st.held()
                });
                if !still_held {
                    COMBO_IN_PRESS.set(false);
                    if release_quietly(k.vkCode) {
                        return LRESULT(1);
                    }
                }
                // SAFETY: passing the event on, as every hook must.
                return unsafe { CallNextHookEx(None, code, wp, lp) };
            }
            let lone = STATE.with(|s| {
                let mut st = s.get();
                let mut lone = st.event(k.vkCode, down, injected);
                if is_win && down && foreground_is_remote() {
                    st.cancel();
                    lone = false;
                }
                s.set(st);
                lone
            });
            if lone {
                // Swallow the real release and send our own, with a key before it: an unassigned key sent from here
                // alone could queue behind the release and Start would open over the launcher.
                let sent = release_quietly(k.vkCode);
                let host = HWND(HOST.load(Ordering::SeqCst) as *mut core::ffi::c_void);
                // SAFETY: posting to veloce's own host window.
                let _ = unsafe { PostMessageW(Some(host), WM_APP_START, WPARAM(0), LPARAM(0)) };
                if sent {
                    return LRESULT(1);
                }
                // Not sent (the secure desktop, a higher-rights window in front): the real release must get through.
            }
        }
        // SAFETY: passing the event on, as every hook must.
        unsafe { CallNextHookEx(None, code, wp, lp) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn run(k: &mut WinKey, events: &[(u32, bool)]) -> Vec<bool> {
        events.iter().map(|&(vk, down)| k.event(vk, down, false)).collect()
    }

    #[test]
    fn a_lone_win_press_opens_the_launcher() {
        let mut k = WinKey::default();
        assert_eq!(run(&mut k, &[(VK_LWIN, true), (VK_LWIN, false)]), [false, true]);
        assert_eq!(run(&mut k, &[(VK_RWIN, true), (VK_RWIN, false)]), [false, true]);
    }

    #[test]
    fn auto_repeat_still_counts_as_alone() {
        let mut k = WinKey::default();
        assert_eq!(run(&mut k, &[(VK_LWIN, true), (VK_LWIN, true), (VK_LWIN, true), (VK_LWIN, false)]), [false, false, false, true]);
    }

    #[test]
    fn combos_veloce_answers() {
        assert_eq!(Combo::of(0x31), Some(Combo::Dock(0)));
        assert_eq!(Combo::of(0x39), Some(Combo::Dock(8)));
        assert_eq!(Combo::of(0x30), Some(Combo::Dock(9)));
        assert_eq!(Combo::of(b'A' as u32), Some(Combo::Quick));
        assert_eq!(Combo::of(b'E' as u32), None);
        assert_eq!(Combo::of(b'V' as u32), Some(Combo::Clips));
        assert_eq!(Combo::of(b'N' as u32), Some(Combo::Notes));
        for c in [Combo::Dock(0), Combo::Dock(9), Combo::Quick, Combo::Clips, Combo::Notes] {
            assert_eq!(Combo::from_code(c.code()), Some(c));
        }
        let mut k = WinKey::default();
        k.event(VK_LWIN, true, false);
        assert!(k.held());
        k.event(VK_LWIN, false, false);
        assert!(!k.held());
    }

    #[test]
    fn win_shortcuts_stay_windows() {
        let mut k = WinKey::default();
        let e = b'E' as u32;
        assert_eq!(run(&mut k, &[(VK_LWIN, true), (e, true), (e, false), (VK_LWIN, false)]), [false; 4]);
        // the next lone press works again
        assert_eq!(run(&mut k, &[(VK_LWIN, true), (VK_LWIN, false)]), [false, true]);
    }

    #[test]
    fn both_win_keys_together_are_not_a_lone_press() {
        let mut k = WinKey::default();
        assert_eq!(run(&mut k, &[(VK_LWIN, true), (VK_RWIN, true), (VK_RWIN, false), (VK_LWIN, false)]), [false; 4]);
    }

    #[test]
    fn injected_keys() {
        let mut k = WinKey::default();
        // a program's Win press opens nothing
        assert!(!k.event(VK_LWIN, true, true));
        assert!(!k.event(VK_LWIN, false, true));
        // an injected key between a typed Win down and up makes it a shortcut (our own quiet release does this)
        assert!(!k.event(VK_LWIN, true, false));
        assert!(!k.event(VK_UNASSIGNED, true, true));
        assert!(!k.event(VK_LWIN, false, false));
    }

    #[test]
    fn keys_from_a_remote_tool_count_but_never_our_own() {
        assert!(!not_the_users(false, 0, true), "typed");
        assert!(!not_the_users(false, 0, false), "typed");
        assert!(!not_the_users(true, 0, true), "a remote tool");
        assert!(not_the_users(true, 0, false), "a remote tool, turned off");
        assert!(not_the_users(true, OURS, true), "our own quiet release");
    }

    #[test]
    fn a_release_never_seen_pressed_does_nothing() {
        let mut k = WinKey::default();
        assert!(!k.event(VK_LWIN, false, false));
    }

    #[test]
    fn cancel_hands_the_press_to_someone_else() {
        let mut k = WinKey::default();
        k.event(VK_LWIN, true, false);
        k.cancel();
        assert!(!k.event(VK_LWIN, false, false));
    }

    #[test]
    fn remote_windows() {
        assert!(remote_class("TscShellContainerClass"));
        assert!(!remote_class("Chrome_WidgetWin_1"));
    }
}
