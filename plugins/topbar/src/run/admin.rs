//! The shortcuts while a program with administrator rights is in front. Windows then shows the keyboard to no hook of a
//! program with fewer rights, and the bar has none on purpose. Hotkeys registered with Windows still arrive, so for that time
//! the bar's shortcuts are registered, and each runs through the same table as in the hook. The ones Windows' own shell parts
//! hold (Win+arrows, Alt+Tab, Win+X...) cannot be had this way. The hook's thread owns them.
use super::hook_shortcuts::handle_shortcuts;
use super::*;
use windows_sys::Win32::System::Threading::GetCurrentThreadId;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{MOD_NOREPEAT, RegisterHotKey, UnregisterHotKey};

const SYNC: u32 = WM_APP + 1; // to the hook's thread; wParam: register (1) or give back (0)
const FIRST: i32 = 0x100; // the hotkeys' ids

static FRONT: AtomicBool = AtomicBool::new(false);
static THREAD: AtomicU32 = AtomicU32::new(0);

thread_local! {
    static HELD: Cell<Option<u32>> = const { Cell::new(None) }; // the modifiers of the hotkey that runs now
    static MINE: RefCell<Vec<i32>> = const { RefCell::new(Vec::new()) };
}

/// A program with more rights than the bar is in front.
pub(crate) fn in_front() -> bool {
    FRONT.load(Relaxed)
}

/// The next message of the keyboard hook's thread, after what belongs here was done.
pub(crate) unsafe fn next(m: &mut MSG) -> bool {
    if THREAD.load(Relaxed) == 0 {
        PeekMessageW(m, null_mut(), 0, 0, PM_NOREMOVE); // makes the thread's message queue
        THREAD.store(GetCurrentThreadId(), Relaxed);
        if in_front() {
            register();
        }
    }
    let more = winrust_common::msg::next(m);
    if more {
        message(m);
    }
    more
}

fn own() -> bool {
    static OWN: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *OWN.get_or_init(winrust_common::proc::elevated)
}

/// The window belongs to a program with more rights than the bar: Windows lets us neither move nor minimize it.
pub(crate) unsafe fn above(w: HWND) -> bool {
    let mut pid = 0;
    GetWindowThreadProcessId(w, &mut pid);
    pid != 0 && !own() && winrust_common::proc::elevated_pid(pid)
}

/// The process in front (0: none, or our own). Asked several times a second: only a new one is looked at.
pub(super) unsafe fn note(pid: u32) {
    static LAST: AtomicU32 = AtomicU32::new(0);
    if LAST.swap(pid, Relaxed) == pid {
        return;
    }
    let higher = pid != 0 && !own() && winrust_common::proc::elevated_pid(pid);
    if FRONT.swap(higher, Relaxed) != higher {
        PostThreadMessageW(THREAD.load(Relaxed), SYNC, higher as usize, 0);
    }
}

/// The modifiers of the hotkey that runs now: Windows does not tell which keys are held either.
pub(super) fn held() -> Option<u32> {
    HELD.get()
}

/// What to register: every shortcut the bar would take from the hook, each once.
fn wanted(table: &sc::Table, digits: bool, snips: bool, tiler: bool) -> Vec<sc::Shortcut> {
    use Action::*;
    let ours = sc::ALL.into_iter().filter(|a| match a {
        SearchOpen => false, // the launcher registers its own
        BarScreenshot | BarSnip | BarRecord | BarPinClipboard | BarPinsVisible | BarPinsPass => snips,
        TilerToggle => true,
        a if a.id().starts_with("tiler.") => tiler,
        a => a.global(),
    });
    let mut v: Vec<sc::Shortcut> = ours.map(|a| table[a as usize]).collect();
    if digits {
        v.extend((b'1'..=b'9').map(|d| sc::Shortcut::new(sc::MOD_WIN, d as u32)));
    }
    let mut seen = Vec::new();
    v.retain(|s| !s.is_none() && !seen.contains(&s.pack()) && { seen.push(s.pack()); true });
    v
}

unsafe fn register() {
    give_back();
    let v = wanted(&sc::cached_table(), opt(Opt::NoWinNum) == 0, opt(Opt::NoSnip) == 0, crate::tiler::on());
    for (id, s) in (FIRST..).zip(v) {
        if RegisterHotKey(null_mut(), id, s.mods | MOD_NOREPEAT, s.vk) != 0 {
            MINE.with_borrow_mut(|m| m.push(id));
        }
    }
}

unsafe fn give_back() {
    for id in MINE.take() {
        UnregisterHotKey(null_mut(), id);
    }
}

unsafe fn message(m: &MSG) {
    match m.message {
        SYNC if m.hwnd.is_null() => if m.wParam != 0 { register() } else { give_back() },
        WM_HOTKEY if m.hwnd.is_null() => {
            let (mods, vk) = (m.lParam as u32 & 0xF, m.lParam as u32 >> 16);
            let k = KBDLLHOOKSTRUCT { vkCode: vk, ..zeroed() };
            HELD.set(Some(mods));
            handle_shortcuts(&k, true);
            handle_shortcuts(&k, false); // Windows does not say when it is let go
            HELD.set(None);
        }
        _ => {}
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_shortcut_is_asked_for_once_and_only_if_the_bar_takes_it() {
        let has = |v: &[sc::Shortcut], mods, vk: u8| v.iter().filter(|s| s.matches(mods, vk as u32)).count();
        let all = wanted(&sc::defaults(), true, true, true);
        assert_eq!((has(&all, sc::MOD_WIN, b'E'), has(&all, sc::MOD_WIN, b'V'), has(&all, sc::MOD_WIN, b'9')), (1, 1, 1));
        assert_eq!(has(&all, sc::MOD_WIN | sc::MOD_SHIFT, b'S'), 1);
        assert_eq!(has(&all, sc::MOD_ALT, b' '), 0); // the launcher's
        assert!(all.iter().all(|s| !s.is_none() && s.valid_global())); // never a bare letter: typing goes to the app
        let few = wanted(&sc::defaults(), false, false, false);
        assert_eq!((has(&few, sc::MOD_WIN, b'1'), has(&few, sc::MOD_WIN | sc::MOD_SHIFT, b'S'), has(&few, 0, 0x2C)), (0, 0, 0));
        assert!(few.len() < all.len());
    }

    #[test]
    fn a_hotkeys_modifiers_count_as_held() {
        let k = KBDLLHOOKSTRUCT { vkCode: b'V' as u32, ..unsafe { zeroed() } };
        HELD.set(Some(sc::MOD_WIN | sc::MOD_SHIFT));
        assert_eq!(unsafe { super::super::hook::held_mods(&k) }, sc::MOD_WIN | sc::MOD_SHIFT);
        HELD.set(None);
    }
}
