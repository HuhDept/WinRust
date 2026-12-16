//! One system-wide low-level keyboard hook and the Win-chord state machine (`HotkeyFsm`).
//!
//! The FSM is pure state math (no allocations, no syscalls, no I/O on the hot path): the hook feeds
//! it raw key events and forwards its [`Decision`]s. Events leave the hook only through
//! `try_send` on a bounded `SyncSender` - the broker thread (see `ipc`) does the I/O and publishes
//! to IPC subscribers. The native Start menu is suppressed with a 0xFF SendInput tap only when a
//! consumer for [`ShellEvent::ToggleStart`] actually exists.
//!
//! Session hygiene: a hidden window registered with `WTSRegisterSessionNotification` resets the
//! machine on lock / unlock / console disconnect, and a 30 s timer reinstalls the hook (Windows
//! silently drops a slow low-level hook) and releases "stuck" Win keys.

pub use winrust_common::reshell_ipc::ShellEvent;

use std::sync::atomic::{AtomicBool, AtomicIsize, Ordering::Relaxed};
use std::sync::{Mutex, OnceLock, mpsc::TrySendError};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::System::RemoteDesktop::{
    NOTIFY_FOR_THIS_SESSION, WTSRegisterSessionNotification,
};
use windows_sys::Win32::System::{
    LibraryLoader::GetModuleHandleW,
    Registry::{HKEY_CURRENT_USER, RRF_RT_REG_BINARY, RegGetValueW},
};
use windows_sys::Win32::UI::Input::KeyboardAndMouse::*;
use windows_sys::Win32::UI::WindowsAndMessaging::{WM_WTSSESSION_CHANGE, *};

static HOOK: AtomicIsize = AtomicIsize::new(0);
static PREV: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(usize::MAX);

/// The bounded channel into the broker thread: the hook only ever calls `try_send`.
static EVENTS: OnceLock<std::sync::mpsc::SyncSender<ShellEvent>> = OnceLock::new();

/// The Win+Shift+S clipper can be switched off (the flag makes the chord fall through).
pub static SCREENSHOT_OFF: AtomicBool = AtomicBool::new(false);

/// Modifier bits: LWin 1, RWin 2, LCtrl 4, RCtrl 8, LAlt 16, RAlt 32, Shift 64.
pub const M_CTRL: u32 = 12;
pub const M_ALT: u32 = 48;
pub const M_SHIFT: u32 = 64;
pub const M_WIN: u32 = 3;

/// What to do with one key event.
#[derive(Clone, Copy, Default, PartialEq, Eq, Debug)]
pub struct Decision {
    pub event: Option<ShellEvent>,
    /// swallow the key (never reaches the app behind it)
    pub swallow: bool,
    /// the native Start menu must not open on the Win release (0xFF SendInput tap)
    pub suppress_start: bool,
    /// Win bits the system still holds although the release went by (#308): release them
    pub release_win: u8,
}

impl Decision {
    const PASS: Decision = Decision {
        event: None,
        swallow: false,
        suppress_start: false,
        release_win: 0,
    };
    const SWALLOW: Decision = Decision {
        event: None,
        swallow: true,
        suppress_start: false,
        release_win: 0,
    };
    fn emit(ev: ShellEvent) -> Decision {
        Decision {
            event: Some(ev),
            swallow: true,
            suppress_start: false,
            release_win: 0,
        }
    }
    fn emit_sup(ev: ShellEvent) -> Decision {
        Decision {
            event: Some(ev),
            swallow: true,
            suppress_start: true,
            release_win: 0,
        }
    }
}

/// Pure keyboard-chord state machine. Everything is plain integers: `step` allocates nothing and
/// performs no system calls, so it is safe to call from the low-level hook thread.
pub struct HotkeyFsm {
    mods: u32,
    /// Win is held and no other key has gone down since (a tap then = Start).
    win_alone: bool,
    /// a key was used while Win was held (Win+Space and friends)
    pub win_chord_used: bool,
    /// the chord key currently held down (auto-repeat must not fire twice)
    held: u32,
    /// Win keys seen down by our own events (for the stuck-release check)
    win_seen: u8,
    screenshot_off: bool,
}

impl HotkeyFsm {
    pub const fn new(screenshot_off: bool) -> HotkeyFsm {
        HotkeyFsm {
            mods: 0,
            win_alone: false,
            win_chord_used: false,
            held: 0,
            win_seen: 0,
            screenshot_off,
        }
    }

    /// Lock / unlock / console disconnect / hook reinstall: drop every "held" assumption.
    pub fn reset(&mut self) {
        self.mods = 0;
        self.win_alone = false;
        self.win_chord_used = false;
        self.held = 0;
        self.win_seen = 0;
    }

    /// Modifier bookkeeping for one event. Win+L clears the Win bits right away: the real release
    /// goes to the lock screen and would otherwise leave Win "held" (#450).
    pub fn mods(&mut self, vk: u32, down: bool) {
        if vk == 0x4C && down && self.mods & M_WIN != 0 {
            self.mods &= !M_WIN;
            self.win_alone = false;
            return;
        }
        let bit = match vk as u16 {
            VK_LWIN => 1,
            VK_RWIN => 2,
            VK_LCONTROL => 4,
            VK_RCONTROL => 8,
            VK_LMENU => 16,
            VK_RMENU => 32,
            VK_SHIFT | VK_LSHIFT | VK_RSHIFT => 64,
            _ => return,
        };
        if down {
            self.mods |= bit;
        } else {
            self.mods &= !bit;
        }
    }

    /// The hot path. `topbar_up` - a `TOPIC_SHELL` subscriber exists (the bar owns the UI actions),
    /// `explorer_up` - the real Explorer shell is running (it owns PrtSc / Win+V natively).
    pub fn step(
        &mut self,
        vk: u32,
        down: bool,
        injected: bool,
        topbar_up: bool,
        explorer_up: bool,
    ) -> Decision {
        // injected events pass through instantly: they are ours (or the system's) already
        if injected {
            return Decision::PASS;
        }
        let win = self.mods & M_WIN != 0;
        let shift = self.mods & M_SHIFT != 0;
        let ctrl = self.mods & M_CTRL != 0;
        let alt = self.mods & M_ALT != 0;

        // Win keys themselves
        if vk == VK_LWIN as u32 || vk == VK_RWIN as u32 {
            if down {
                self.win_seen |= if vk == VK_LWIN as u32 { 1 } else { 2 };
                self.win_alone = true;
                self.win_chord_used = false;
                self.held = 0;
                return Decision::PASS;
            }
            // release
            self.win_seen &= if vk == VK_LWIN as u32 { !1u8 } else { !2u8 };
            if self.win_alone && !self.win_chord_used {
                self.win_alone = false;
                if self.win_seen == 0 && topbar_up {
                    return Decision {
                        event: Some(ShellEvent::ToggleStart),
                        swallow: false,
                        suppress_start: true,
                        release_win: 0,
                    };
                }
                return Decision::PASS;
            }
            self.win_alone = false;
            return Decision::PASS;
        }
        if down && win {
            self.win_alone = false;
            self.win_chord_used = true;
        }

        // Alt+Space: the system window menu; consumers may react, the keys stay native.
        if alt && vk == VK_SPACE as u32 {
            self.win_alone = false;
            return if down {
                self.alt_space()
            } else {
                Decision::PASS
            };
        }

        // Win+Space: the layout switcher. With explorer the system does it (the FSM only marks the
        // chord so the Win release does not open Start); without it the bar switches (#105).
        if win && vk == VK_SPACE as u32 {
            self.win_chord_used = true;
            if down && !explorer_up {
                return Decision::emit_sup(ShellEvent::NextLayout(shift));
            }
            return if down {
                Decision {
                    swallow: false,
                    suppress_start: true,
                    ..Decision::default()
                }
            } else {
                Decision::PASS
            };
        }

        // Win+L is handled in `mods` (the release goes to the lock screen).
        if !down || !win {
            // a plain key with no Win held: nothing to decide here
            return Decision::PASS;
        }

        // auto-repeat guard: one chord per physical press
        if self.held == vk {
            return Decision::SWALLOW;
        }

        // Win+E / R / S / Shift+S / I / D, Win+X / V, desktop switching, app dock
        let chord: Option<Decision> = match vk {
            0x45 /* E */ if !shift && !ctrl => Some(if topbar_up { Decision::emit_sup(ShellEvent::OpenFiles) } else { Decision::emit(ShellEvent::OpenFiles) }),
            0x52 /* R */ if !shift && !ctrl => Some(if topbar_up { Decision::emit_sup(ShellEvent::OpenRun) } else { Decision::emit(ShellEvent::OpenRun) }),
            0x53 /* S */ if shift => {
                if self.screenshot_off {
                    None // the flag: let it fall through (the system's own snipper if any)
                } else {
                    Some(if topbar_up { Decision::emit_sup(ShellEvent::Screenshot) } else { Decision::emit(ShellEvent::Screenshot) })
                }
            }
            0x53 /* S */ if !shift && !ctrl => Some(if topbar_up { Decision::emit_sup(ShellEvent::OpenSearch) } else { Decision::emit(ShellEvent::OpenSearch) }),
            0x49 /* I */ if !shift && !ctrl => Some(if topbar_up { Decision::emit_sup(ShellEvent::OpenSettings) } else { Decision::emit(ShellEvent::OpenSettings) }),
            0x44 /* D */ if !shift && !ctrl => Some(Decision::emit(ShellEvent::ShowDesktop)),
            0x58 /* X */ if !shift && !ctrl => Some(if topbar_up { Decision::emit_sup(ShellEvent::WinX) } else { Decision::PASS }),
            0x56 /* V */ if !shift && !ctrl => Some(if !explorer_up && topbar_up { Decision::emit_sup(ShellEvent::WinV) } else { Decision::PASS }),
            0x31..=0x39 => {
                let n = (vk - 0x31) as u8;
                if ctrl {
                    if n < 3 {
                        Some(Decision::emit(ShellEvent::DesktopSwitch(n as usize)))
                    } else {
                        Some(Decision::SWALLOW)
                    }
                } else if topbar_up {
                    Some(Decision::emit_sup(ShellEvent::AppDock(n)))
                } else if n < 3 {
                    Some(Decision::emit(ShellEvent::DesktopSwitch(n as usize)))
                } else {
                    Some(Decision::SWALLOW)
                }
            }
            0xC0 /* ` */ => Some(Decision::emit(ShellEvent::DesktopSwitch(usize::MAX))),
            _ => None,
        };
        if let Some(d) = chord {
            if d.event.is_some() {
                self.held = vk;
            }
            return d;
        }
        // no chord of ours: at least keep the release from opening Start
        Decision {
            swallow: false,
            suppress_start: true,
            ..Decision::default()
        }
    }

    /// Stuck-Win check (pure): given the system's live Win bits, which of the Win keys we saw down
    /// are no longer held but never got a release (#308 - typing G then opened the Game Bar)?
    pub fn stuck_win(&self, system_bits: u8) -> u8 {
        system_bits & !self.win_seen
    }

    /// Alt+Space: emitted for consumers but never swallowed (the system menu stays native).
    pub fn alt_space(&mut self) -> Decision {
        Decision {
            event: Some(ShellEvent::WindowMenu),
            swallow: false,
            suppress_start: false,
            release_win: 0,
        }
    }
}

// ---------------------------------------------------------------- hook glue

static FSM: Mutex<HotkeyFsm> = Mutex::new(HotkeyFsm::new(false));
static EXPLORER_UP: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(true);

fn tap(vk: u16, up: bool) -> INPUT {
    let mut i: INPUT = unsafe { std::mem::zeroed() };
    i.r#type = INPUT_KEYBOARD;
    i.Anonymous.ki = KEYBDINPUT {
        wVk: vk,
        wScan: 0,
        dwFlags: if up { KEYEVENTF_KEYUP } else { 0 },
        time: 0,
        dwExtraInfo: 0,
    };
    i
}

fn send(keys: &[INPUT]) {
    unsafe { SendInput(keys.len() as u32, keys.as_ptr(), size_of::<INPUT>() as i32) };
}

/// The 0xFF tap: an unassigned key between Win down and up, so Windows does not open Start.
fn suppress_start() {
    send(&[tap(0xFF, false), tap(0xFF, true)]);
}

/// Desktop switching (Win+Ctrl+1..3, Win+`): the current desktop comes from the registry,
/// switching sends Ctrl+Win+Left/Right - Win is already held by the user.
fn desktops() -> Option<(usize, usize)> {
    let key: Vec<u16> = "SOFTWARE\\Microsoft\\Windows\\CurrentVersion\\Explorer\\VirtualDesktops\0"
        .encode_utf16()
        .collect();
    let get = |name: &str| -> Option<Vec<u8>> {
        let n: Vec<u16> = format!("{name}\0").encode_utf16().collect();
        let mut buf = vec![0u8; 1024];
        let mut len = buf.len() as u32;
        let r = unsafe {
            RegGetValueW(
                HKEY_CURRENT_USER,
                key.as_ptr(),
                n.as_ptr(),
                RRF_RT_REG_BINARY,
                std::ptr::null_mut(),
                buf.as_mut_ptr().cast(),
                &mut len,
            )
        };
        (r == 0).then(|| {
            buf.truncate(len as usize);
            buf
        })
    };
    index_in(&get("VirtualDesktopIDs")?, &get("CurrentVirtualDesktop")?)
}

fn index_in(ids: &[u8], cur: &[u8]) -> Option<(usize, usize)> {
    let i = ids.as_chunks::<16>().0.iter().position(|c| c == cur)?;
    Some((i, ids.len() / 16))
}

fn go(target: usize) {
    let Some((cur, count)) = desktops() else {
        return;
    };
    if target == cur || target >= count {
        return;
    }
    PREV.store(cur, Relaxed);
    let key = if target > cur { VK_RIGHT } else { VK_LEFT };
    for _ in 0..cur.abs_diff(target) {
        send(&[
            tap(VK_CONTROL, false),
            tap(key, false),
            tap(key, true),
            tap(VK_CONTROL, true),
        ]);
    }
}

/// Local execution for events with no UI consumer (no bar running): the old ReShell actions.
fn run_local(ev: ShellEvent) {
    match ev {
        ShellEvent::OpenFiles => open_files(),
        ShellEvent::OpenSettings => winrust_common::settings::open("ms-settings:"),
        ShellEvent::ShowDesktop => winrust_common::desktop::toggle(),
        ShellEvent::DesktopSwitch(usize::MAX) => go(PREV.load(Relaxed)),
        ShellEvent::DesktopSwitch(n) => go(n),
        _ => {}
    }
}

/// Win+E: rust-explorer when it is installed (the newest of its copies), else Explorer.
fn open_files() {
    // a warm, cloaked reserve window beats a cold process start by an order of magnitude
    if crate::prewarm::show_explorer() {
        return;
    }
    use std::{
        path::PathBuf,
        process::{Command, Stdio},
    };
    let mine = std::env::var_os("LOCALAPPDATA")
        .map(|b| PathBuf::from(b).join(r"plugin-launcher\bin\rust-explorer.exe"));
    let beside = std::env::current_exe()
        .ok()
        .map(|e| e.with_file_name("rust-explorer.exe"));
    let installed = std::env::var_os("ProgramFiles")
        .map(|b| PathBuf::from(b).join(r"rust-explorer\rust-explorer.exe"));
    let copies = if installed.as_ref().is_some_and(|p| p.is_file()) {
        vec![installed, mine, beside]
    } else {
        vec![]
    };
    let exe = copies
        .into_iter()
        .flatten()
        .filter_map(|p| Some((p.metadata().ok()?.modified().ok()?, p)))
        .max()
        .map(|(_, p)| p)
        .unwrap_or_else(|| "explorer.exe".into());
    let _ = Command::new(exe)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn();
}

/// The FSM decision applied: suppression SendInputs, event push, swallow. The broker thread owns
/// the local execution and the IPC publish; the hook thread stays allocation-free.
fn apply(d: Decision) {
    if d.release_win != 0 {
        let mut keys: [INPUT; 2] = [tap(VK_LWIN, true), tap(VK_RWIN, true)];
        let mut n = 0;
        if d.release_win & 1 != 0 {
            keys[n] = tap(VK_LWIN, true);
            n += 1;
        }
        if d.release_win & 2 != 0 {
            keys[n] = tap(VK_RWIN, true);
            n += 1;
        }
        if n > 0 {
            send(&keys[..n]);
        }
    }
    if d.suppress_start {
        suppress_start();
    }
    if let Some(ev) = d.event {
        match EVENTS.get().map(|tx| tx.try_send(ev)) {
            Some(Ok(())) | Some(Err(TrySendError::Full(_))) => {}
            Some(Err(TrySendError::Disconnected(_))) => run_local(ev), // broker gone: act alone
            None => run_local(ev), // no broker wired (tests / early boot)
        }
    }
}

unsafe extern "system" fn hook(n: i32, w: WPARAM, l: LPARAM) -> LRESULT {
    if n >= 0 {
        let k = unsafe { &*(l as *const KBDLLHOOKSTRUCT) };
        let down = w == WM_KEYDOWN as usize || w == WM_SYSKEYDOWN as usize;
        let injected = k.flags & LLKHF_INJECTED != 0;
        let d = {
            let mut f = FSM.lock().unwrap();
            f.mods(k.vkCode, down);
            let d = f.step(
                k.vkCode,
                down,
                injected,
                crate::ipc::SHELL_SUBSCRIBERS.load(Relaxed) != 0,
                EXPLORER_UP.load(Relaxed),
            );
            if !injected && !down && k.vkCode != VK_LWIN as u32 && k.vkCode != VK_RWIN as u32 {
                let sys = unsafe {
                    (GetAsyncKeyState(VK_LWIN as i32) < 0) as u8
                        | ((GetAsyncKeyState(VK_RWIN as i32) < 0) as u8) << 1
                };
                let d = Decision {
                    release_win: f.stuck_win(sys),
                    ..d
                };
                if d.release_win != 0 {
                    f.win_seen |= d.release_win; // the synthetic release counts as seen
                }
                d
            } else {
                d
            }
        };
        if d.swallow || d.suppress_start || d.event.is_some() || d.release_win != 0 {
            apply(d);
            if d.swallow {
                return 1;
            }
        }
    }
    unsafe { CallNextHookEx(HOOK.load(Relaxed) as _, n, w, l) }
}

// ---------------------------------------------------------------- WTS window + run

unsafe extern "system" fn wts_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == WM_WTSSESSION_CHANGE {
        // lock / unlock / console disconnect: chord state is meaningless across sessions
        if matches!(wp as u32, 7 | 8 | 3) {
            // WTS_SESSION_LOCK | WTS_SESSION_UNLOCK | WTS_CONSOLE_DISCONNECT

            FSM.lock().unwrap().reset();
        }
        return 0;
    }
    if msg == WM_TIMER && wp == 1 {
        // Windows silently drops a slow low-level hook: reinstall it now and then; also clear
        // modifier state if nothing is physically held any more (a lost release).
        if (0..7).all(|i| unsafe { GetAsyncKeyState([VK_LWIN, VK_RWIN, VK_LCONTROL, VK_RCONTROL, VK_LMENU, VK_RMENU, VK_SHIFT][i] as i32) } >= 0) {
            FSM.lock().unwrap().reset();
        }
        let set = || unsafe {
            SetWindowsHookExW(
                WH_KEYBOARD_LL,
                Some(hook),
                GetModuleHandleW(std::ptr::null()),
                0,
            )
        };
        let new = set();
        if !new.is_null() {
            unsafe { UnhookWindowsHookEx(HOOK.swap(new as isize, Relaxed) as _) };
        }
        return 0;
    }
    unsafe { DefWindowProcW(h, msg, wp, lp) }
}

/// Broker plumbing: the worker consumes hook events, runs the local actions and publishes to IPC.
pub fn wire_broker(
    ev_rx: std::sync::mpsc::Receiver<ShellEvent>,
    srv: std::sync::Arc<crate::ipc::Server>,
) {
    std::thread::Builder::new()
        .stack_size(64 * 1024)
        .name("hotkey-broker".into())
        .spawn(move || {
            while let Ok(ev) = ev_rx.recv() {
                if crate::ipc::SHELL_SUBSCRIBERS.load(Relaxed) == 0 {
                    run_local(ev); // no bar: the shell acts alone (like the old hook did)
                }
                srv.publish_shell_event(ev);
            }
        })
        .expect("hotkey broker thread");
}

/// Flags the bar publishes through `BroadcastState`: `explorer=0/1` gates the layout switcher.
pub fn set_explorer_up(up: bool) {
    EXPLORER_UP.store(up, Relaxed);
}

/// Entry: hook + WTS window + 30 s timer; blocks until the process is told to quit.
pub fn run() -> i32 {
    if std::env::var_os("WINRUST_NO_WIN_SHIFT_S").is_some() {
        SCREENSHOT_OFF.store(true, Relaxed);
    }
    *FSM.lock().unwrap() = HotkeyFsm::new(SCREENSHOT_OFF.load(Relaxed));
    crate::ipc::set_state_hook(Box::new(|payload: &[u8]| match payload {
        b"explorer=0" => set_explorer_up(false),
        b"explorer=1" => set_explorer_up(true),
        b"noshifts=0" => SCREENSHOT_OFF.store(false, Relaxed),
        b"noshifts=1" => SCREENSHOT_OFF.store(true, Relaxed),
        _ => {}
    }));
    let (tx, rx) = std::sync::mpsc::sync_channel::<ShellEvent>(64);
    let _ = EVENTS.set(tx);
    let srv = crate::ipc::spawn_server();
    wire_broker(rx, srv);

    let h = unsafe {
        SetWindowsHookExW(
            WH_KEYBOARD_LL,
            Some(hook),
            GetModuleHandleW(std::ptr::null()),
            0,
        )
    };
    if h.is_null() {
        eprintln!("hook failed");
        return 1;
    }
    HOOK.store(h as isize, Relaxed);

    // the hidden window that receives session notifications and carries the reinstall timer
    unsafe {
        let hi = GetModuleHandleW(std::ptr::null());
        let cls: Vec<u16> = "reshell-wts\0".encode_utf16().collect();
        RegisterClassW(&WNDCLASSW {
            lpfnWndProc: Some(wts_proc),
            hInstance: hi,
            lpszClassName: cls.as_ptr(),
            ..std::mem::zeroed()
        });
        let w: Vec<u16> = "reshell-wts\0".encode_utf16().collect();
        let hwnd = CreateWindowExW(
            0,
            cls.as_ptr(),
            w.as_ptr(),
            0,
            0,
            0,
            0,
            0,
            std::ptr::null_mut(),
            std::ptr::null_mut(),
            hi,
            std::ptr::null(),
        );
        WTSRegisterSessionNotification(hwnd, NOTIFY_FOR_THIS_SESSION);
        SetTimer(hwnd, 1, 30_000, None);
        let mut m: MSG = std::mem::zeroed();
        while GetMessageW(&mut m, hwnd, 0, 0) > 0 {
            TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
    0
}

#[cfg(test)]
mod tests {
    use super::*;

    fn fsm() -> HotkeyFsm {
        HotkeyFsm::new(false)
    }

    fn win_down(f: &mut HotkeyFsm) {
        f.mods(VK_LWIN as u32, true);
        f.step(VK_LWIN as u32, true, false, true, true);
    }

    #[test]
    fn win_tap_toggles_start_only_with_a_consumer() {
        let mut f = fsm();
        win_down(&mut f);
        let d = f.step(VK_LWIN as u32, false, false, true, true);
        assert_eq!(d.event, Some(ShellEvent::ToggleStart));
        assert!(d.suppress_start);
        // no bar: no Start of ours to open, let the system handle it
        let mut f = fsm();
        win_down(&mut f);
        let d = f.step(VK_LWIN as u32, false, false, false, true);
        assert_eq!(d.event, None);
    }

    #[test]
    fn chords_emit_and_suppress() {
        let mut f = fsm();
        win_down(&mut f);
        let d = f.step(0x45, true, false, true, true); // Win+E
        assert_eq!(d.event, Some(ShellEvent::OpenFiles));
        assert!(d.suppress_start && d.swallow);
        // auto-repeat: the same key down again is swallowed silently
        assert_eq!(f.step(0x45, true, false, true, true), Decision::SWALLOW);

        let mut f = fsm();
        win_down(&mut f);
        f.mods(VK_SHIFT as u32, true);
        let d = f.step(0x53, true, false, true, true); // Win+Shift+S
        assert_eq!(d.event, Some(ShellEvent::Screenshot));

        // the disable flag: the chord falls through
        let mut f = HotkeyFsm::new(true);
        win_down(&mut f);
        f.mods(VK_SHIFT as u32, true);
        let d = f.step(0x53, true, false, true, true);
        assert_eq!(d.event, None);
        assert!(!d.swallow);
    }

    #[test]
    fn injected_passes_through_instantly() {
        let mut f = fsm();
        win_down(&mut f);
        let d = f.step(0x45, true, true, true, true);
        assert_eq!(d, Decision::PASS);
    }

    #[test]
    fn win_l_resets_win_bits() {
        let mut f = fsm();
        win_down(&mut f);
        f.mods(0x4C, true); // Win+L
        assert_eq!(f.mods & M_WIN, 0);
        assert!(!f.win_alone);
    }

    #[test]
    fn win_space_marks_the_chord() {
        let mut f = fsm();
        win_down(&mut f);
        let d = f.step(VK_SPACE as u32, true, false, true, true);
        assert!(f.win_chord_used);
        assert_eq!(d.event, None);
        // the release must not open Start
        let d = f.step(VK_LWIN as u32, false, false, true, true);
        assert_eq!(d.event, None);
        assert!(!d.suppress_start);
    }

    #[test]
    fn desktop_and_dock_routing() {
        let mut f = fsm();
        win_down(&mut f);
        f.mods(VK_LCONTROL as u32, true);
        let d = f.step(0x31, true, false, true, true); // Win+Ctrl+1
        assert_eq!(d.event, Some(ShellEvent::DesktopSwitch(0)));
        let mut f = fsm();
        win_down(&mut f);
        let d = f.step(0x31, true, false, true, true); // Win+1 with the bar: app button
        assert_eq!(d.event, Some(ShellEvent::AppDock(0)));
        let mut f = fsm();
        win_down(&mut f);
        let d = f.step(0x31, true, false, false, true); // no bar: desktop
        assert_eq!(d.event, Some(ShellEvent::DesktopSwitch(0)));
    }

    #[test]
    fn alt_space_emits_but_stays_native() {
        let mut f = fsm();
        f.mods(VK_LMENU as u32, true);
        let d = f.step(VK_SPACE as u32, true, false, true, true);
        assert_eq!(d.event, Some(ShellEvent::WindowMenu));
        assert!(!d.swallow); // the system menu still opens
    }

    #[test]
    fn reset_clears_everything() {
        let mut f = fsm();
        win_down(&mut f);
        f.reset();
        let d = f.step(VK_LWIN as u32, false, false, true, true);
        assert_eq!(d.event, None);
    }

    #[test]
    fn stuck_win_release_is_pure() {
        let mut f = fsm();
        win_down(&mut f);
        assert_eq!(f.stuck_win(1), 0); // seen down and still held: a normal hold
        assert_eq!(f.stuck_win(0), 0); // Windows does not hold it at all
        assert_eq!(f.stuck_win(3), 2); // Windows holds RWin the FSM never saw pressed: release it
    }
}
