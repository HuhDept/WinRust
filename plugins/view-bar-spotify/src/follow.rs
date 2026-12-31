//! Tells the widgets the moment the bar moves, appears or goes, so that they slide out and in with it (auto-hide).
use std::{cell::Cell, sync::atomic::{AtomicBool, AtomicIsize, Ordering::Relaxed}};
use windows::{Win32::{Foundation::*, UI::{Accessibility::*, WindowsAndMessaging::*}}, core::*};

/// To the main window: the bar is somewhere else now, or was shown or hidden.
pub const WM_BAR: u32 = WM_APP + 5;

static MAIN: AtomicIsize = AtomicIsize::new(0);
static ASKED: AtomicBool = AtomicBool::new(false); // a WM_BAR is on its way: more moves until then need no other

thread_local!(static HOOK: Cell<(u32, HWINEVENTHOOK)> = Cell::new((0, HWINEVENTHOOK::default()))); // the bar's process

/// Listens to the bar's process; called again now and then, as the bar can restart or Windows' own one take its place.
pub fn watch(main: HWND) {
    let (old, hook) = HOOK.get();
    unsafe {
        let mut pid = 0;
        if let Ok(bar) = FindWindowW(w!("topbar"), None).or_else(|_| FindWindowW(w!("Shell_TrayWnd"), None)) { GetWindowThreadProcessId(bar, Some(&mut pid)); }
        if pid == old { return }
        if !hook.is_invalid() { let _ = UnhookWinEvent(hook); }
        MAIN.store(main.0 as isize, Relaxed);
        let hook = if pid == 0 { HWINEVENTHOOK::default() } else { SetWinEventHook(EVENT_OBJECT_SHOW, EVENT_OBJECT_LOCATIONCHANGE, None, Some(event), pid, 0, WINEVENT_OUTOFCONTEXT) };
        HOOK.set((if hook.is_invalid() { 0 } else { pid }, hook)); // 0: tried again the next time
    }
}

/// The message has arrived: the next move sends another one.
pub fn heard() { ASKED.store(false, Relaxed) }

fn is_bar(class: &str) -> bool { ["topbar", "topbar_second", "Shell_TrayWnd", "Shell_SecondaryTrayWnd"].contains(&class) }

unsafe extern "system" fn event(_: HWINEVENTHOOK, what: u32, h: HWND, object: i32, _: i32, _: u32, _: u32) {
    if object != OBJID_WINDOW.0 || !matches!(what, EVENT_OBJECT_SHOW | EVENT_OBJECT_HIDE | EVENT_OBJECT_LOCATIONCHANGE) { return }
    let mut c = [0u16; 32];
    let n = unsafe { GetClassNameW(h, &mut c) } as usize;
    if !is_bar(&String::from_utf16_lossy(&c[..n])) || ASKED.swap(true, Relaxed) { return }
    if unsafe { PostMessageW(Some(HWND(MAIN.load(Relaxed) as _)), WM_BAR, WPARAM(0), LPARAM(0)) }.is_err() { heard() }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_the_bars_themselves_are_followed() {
        assert!(is_bar("topbar") && is_bar("topbar_second") && is_bar("Shell_TrayWnd"));
        assert!(!is_bar("topbar_fly") && !is_bar("ViewBarSpotify") && !is_bar(""));
    }
}
