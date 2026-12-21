//! topbar: lang (split out of main.rs; shares its items through `super::*`).
use super::*;
mod profile;

type Choice = (HKL, Option<profile::Profile>);

unsafe fn choices(own: bool) -> (Vec<Choice>, Choice) {
    let (layouts, app) = layouts();
    let current = if own { GetKeyboardLayout(0) } else { app };
    let active = profile::active(current);
    let mut list = Vec::new();
    for &k in &layouts {
        // Expand only a shared Chinese layout. Preserve distinct legacy HKLs.
        if k as usize & 0x3ff == LANG_CHINESE as usize
            && layouts.iter().filter(|&&h| h as u16 == k as u16).count() == 1
        {
            let tips = profile::enabled(k as u16);
            if !tips.is_empty() && (k != current || active.is_some_and(|a| tips.contains(&a))) {
                list.extend(tips.into_iter().map(|tip| (k, Some(tip))));
                continue;
            }
        }
        list.push((k, None));
    }
    let selected = if list.contains(&(current, active)) { active } else { None };
    (list, (current, selected))
}

thread_local! {
    pub(super) static LANG_TRY: Cell<(u32, usize, usize)> = const { Cell::new((0, 0, 0)) }; // (thread, layout before, layout asked for) of the last switch, checked by timer 7
}
use windows_sys::Win32::System::SystemServices::LANG_CHINESE;

/// The installed keyboard layouts and the one the app in front uses.
pub(crate) unsafe fn layouts() -> (Vec<HKL>, HKL) {
    let mut l: [HKL; 32] = [null_mut(); 32];
    let n = GetKeyboardLayoutList(32, l.as_mut_ptr()).clamp(0, 32) as usize;
    (l[..n].to_vec(), GetKeyboardLayout(GetWindowThreadProcessId(app_window(), null_mut())))
}

/// The window in front is one of the bar's own (Start, a flyout).
pub(crate) unsafe fn own_foreground() -> bool {
    let mut pid = 0u32;
    GetWindowThreadProcessId(GetForegroundWindow(), &mut pid);
    pid == std::process::id()
}

/// The next layout (or the previous one with `back`, Win+Shift+Space) for the app in front.
pub(crate) unsafe fn next_lang(bar: HWND, back: bool) {
    let own = own_foreground(); // our Start in front: switch this thread (app_window() is the app behind it)
    let (l, cur) = choices(own);
    if l.len() < 2 {
        return; // one layout: nothing to switch to
    }
    let i = l.iter().position(|&k| k == cur);
    let n = l.len();
    let (next, tip) = l[match (i, back) { (Some(i), false) => (i + 1) % n, (Some(i), true) => (i + n - 1) % n, (None, _) => 0 }];
    if let Some(tip) = tip {
        KillTimer(bar, 7);
        tip.activate();
    } else if own {
        ActivateKeyboardLayout(next, 0);
    } else {
        set_lang(bar, next);
    }
}

unsafe fn focused_window(tid: u32, fallback: HWND) -> HWND {
    let mut gi: GUITHREADINFO = zeroed();
    gi.cbSize = size_of::<GUITHREADINFO>() as u32;
    if GetGUIThreadInfo(tid, &mut gi) != 0 && !gi.hwndFocus.is_null() { gi.hwndFocus } else { fallback }
}

/// Asks the app in front to switch to layout `next` (the bar's own thread cannot change another app's language).
pub(crate) unsafe fn set_lang(bar: HWND, next: HKL) {
    let w = app_window();
    let tid = GetWindowThreadProcessId(w, null_mut());
    let cur = GetKeyboardLayout(tid);
    let target = focused_window(tid, w);
    PostMessageW(target, WM_INPUTLANGCHANGEREQUEST, 0, next as isize);
    LANG_TRY.set((tid, cur as usize, next as usize));
    SetTimer(bar, 7, 250, None);
}
