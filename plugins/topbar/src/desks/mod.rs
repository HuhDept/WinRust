//! Virtual desktops of the bar's own while Explorer, which runs Windows' ones, is absent (#4676). The windows of the
//! other desktops are hidden and shown again on return. Everything but `ours` runs on the bar's thread.

use super::*;

mod guard;
mod model;
pub(crate) use guard::{command_line, recover};
pub(crate) use model::MAX;
use model::{Desks, Win};

/// Posted by the keyboard hook: wp is a `Cmd` number.
pub(crate) const DESK_CMD: u32 = WM_APP + 95;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Cmd { Left, Right, New, Close, Prev, SendLeft, SendRight, Go(usize) }

impl Cmd {
    pub(crate) fn code(self) -> usize {
        match self { Cmd::Left => 0, Cmd::Right => 1, Cmd::New => 2, Cmd::Close => 3, Cmd::Prev => 4, Cmd::SendLeft => 5, Cmd::SendRight => 6, Cmd::Go(i) => 7 + i.min(MAX) }
    }
    fn of(code: usize) -> Self {
        match code { 0 => Cmd::Left, 1 => Cmd::Right, 2 => Cmd::New, 3 => Cmd::Close, 4 => Cmd::Prev, 5 => Cmd::SendLeft, 6 => Cmd::SendRight, n => Cmd::Go(n - 7) }
    }
}

/// Windows' own desktop keys, taken over without Explorer unless the user gave the chord to another action.
pub(crate) fn key(table: &i18n::shortcuts::Table, mods: u32, vk: u32, ours: bool) -> Option<Cmd> {
    use i18n::shortcuts as sc;
    if !ours || mods != sc::MOD_WIN | sc::MOD_CONTROL { return None; }
    let cmd = match vk as u16 {
        VK_LEFT => Cmd::Left,
        VK_RIGHT => Cmd::Right,
        VK_F4 => Cmd::Close,
        0x44 => Cmd::New,
        _ => return None,
    };
    (!sc::ALL.iter().any(|&a| a.global() && table[a as usize].matches(mods, vk))).then_some(cmd)
}

static IN_USE: AtomicBool = AtomicBool::new(false); // more than one desktop of ours

thread_local! {
    static DESKS: RefCell<Desks> = RefCell::new(Desks::default());
    // windows just shown again: ShowWindowAsync has not reached them yet
    static COMING: RefCell<(Vec<HWND>, u64)> = const { RefCell::new((Vec::new(), 0)) };
    static HID: Cell<u64> = const { Cell::new(0) };
}
const COMING_MS: u64 = 1500;

/// Whether the bar's own desktops answer: without Explorer, and while they are in use (Explorer lent to Settings).
pub(crate) fn ours() -> bool {
    !EXPLORER_UP.load(Relaxed) || IN_USE.load(Relaxed)
}

pub(crate) fn state() -> (usize, usize) { DESKS.with_borrow(|d| (d.cur(), d.count())) }

/// The windows waiting on desktop `i`, front to back.
pub(crate) unsafe fn waiting(i: usize) -> Vec<HWND> {
    let wins = DESKS.with_borrow(|d| d.away(i).to_vec());
    wins.into_iter().filter(|w| pid_of(w.h as HWND) == w.pid).map(|w| w.h as HWND).collect()
}

/// `w` waits on another desktop of ours.
pub(crate) fn away(w: HWND) -> bool { IN_USE.load(Relaxed) && DESKS.with_borrow(|d| d.holds(w as isize)) }

fn settle() { IN_USE.store(DESKS.with_borrow(|d| d.count() > 1), Relaxed); }

/// The app windows of the current desktop, front to back.
pub(crate) unsafe fn here() -> Vec<HWND> {
    let mut v: Vec<HWND> = Vec::new();
    EnumWindows(Some(collect), &mut v as *mut _ as LPARAM);
    let me = std::process::id();
    v.retain(|&w| pid_of(w) != me);
    let coming = COMING.with_borrow(|(c, at)| if now_ms().saturating_sub(*at) < COMING_MS { c.clone() } else { Vec::new() });
    for w in coming {
        if !v.contains(&w) && IsWindow(w) != 0 && !away(w) { v.push(w); }
    }
    v
}

unsafe fn hide(w: HWND) -> Option<Win> {
    let pid = pid_of(w);
    if pid == 0 || !guard::mark(w) { return None; }
    guard::watch();
    HID.set(now_ms());
    ShowWindowAsync(w, SW_HIDE);
    Some(Win { h: w as isize, pid })
}

unsafe fn show(wins: &[Win]) -> Vec<HWND> {
    let live: Vec<HWND> = wins.iter().filter(|w| pid_of(w.h as HWND) == w.pid).map(|w| w.h as HWND).collect();
    for &w in live.iter().rev() { // back to front keeps their order
        guard::unmark(w);
        ShowWindowAsync(w, SW_SHOWNA);
    }
    COMING.with_borrow_mut(|(c, at)| {
        c.retain(|w| !live.contains(w));
        c.extend(&live);
        *at = now_ms();
    });
    live
}

/// The window to type in on the current desktop; the desktop itself when there is none.
pub(crate) unsafe fn front() -> HWND {
    let top = here().into_iter().find(|&w| IsIconic(w) == 0 && GetWindowLongW(w, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST == 0);
    top.unwrap_or_else(|| GetShellWindow())
}

unsafe fn focus_front() {
    let w = front();
    if w.is_null() { return; }
    if w == GetShellWindow() { SetForegroundWindow(w); } else { ShowWindowAsync(w, SW_SHOW); bring(w); }
}

pub(crate) unsafe fn go(to: usize) -> bool {
    let (cur, count) = state();
    if to == cur || to >= count { return false; }
    let hidden: Vec<Win> = here().into_iter().filter_map(|w| hide(w)).collect();
    COMING.with_borrow_mut(|(c, _)| c.clear());
    let Some(back) = DESKS.with_borrow_mut(|d| d.switch(to, hidden)) else { return false };
    show(&back);
    changed();
    true
}

pub(crate) unsafe fn step(by: isize) {
    go(DESKS.with_borrow(|d| d.beside(by)));
}

pub(crate) unsafe fn add() -> Option<usize> {
    let i = DESKS.with_borrow_mut(Desks::add);
    settle();
    i
}

pub(crate) unsafe fn close(i: usize) -> bool {
    let Some(back) = DESKS.with_borrow_mut(|d| d.close(i)) else { return false };
    show(&back);
    settle();
    changed();
    true
}

/// Sends `w` of the current desktop to desktop `to`.
pub(crate) unsafe fn send(w: HWND, to: usize) -> bool {
    let (cur, count) = state();
    if to == cur || to >= count || !here().contains(&w) { return false; }
    let Some(win) = hide(w) else { return false };
    COMING.with_borrow_mut(|(c, _)| c.retain(|&x| x != w));
    DESKS.with_borrow_mut(|d| d.put(to, win));
    refresh_windows();
    true
}

unsafe fn changed() {
    let bar = BAR.load(Relaxed) as HWND;
    let sw = SWWND.get();
    if !sw.is_null() && IsWindowVisible(sw) != 0 {
        refresh_windows();
        return crate::switcher::task_view::reload(sw);
    }
    focus_front();
    refresh_windows();
    if !bar.is_null() {
        fs_update(bar);
        popups::name_desktop(default_desktop_name(state().0));
        popups::show_desktop_osd(bar);
    }
}

pub(crate) unsafe fn command(code: usize) {
    if !ours() { return; }
    match Cmd::of(code) {
        Cmd::Left => step(-1),
        Cmd::Right => step(1),
        Cmd::New => if let Some(i) = add() { go(i); },
        Cmd::Close => { close(state().0); }
        Cmd::Prev => if let Some(p) = DESKS.with_borrow(Desks::prev) { go(p); },
        Cmd::SendLeft => crate::switcher::task_view::send_selected(-1),
        Cmd::SendRight => crate::switcher::task_view::send_selected(1),
        Cmd::Go(i) => { go(i); }
    }
}

/// A window event: a destroyed window leaves its desktop; one that shows itself joins the current desktop.
pub(crate) unsafe fn event(ev: u32, w: HWND) {
    if !matches!(ev, 0x8001 | 0x8002) || !away(w) { return; }
    if ev == 0x8002 {
        // a show from before our hide may still be on its way
        if IsWindowVisible(w) == 0 || now_ms().saturating_sub(HID.get()) < COMING_MS { return; }
        guard::unmark(w);
    }
    DESKS.with_borrow_mut(|d| d.forget(w as isize));
}

/// The bar ends: every hidden window comes back.
pub(crate) unsafe fn release() {
    let all: Vec<Win> = DESKS.with_borrow(|d| d.all_away().collect());
    DESKS.set(Desks::default());
    settle();
    show(&all);
}

#[cfg(test)]
mod tests {
    use super::*;
    use i18n::shortcuts::{self as sc, Action};

    #[test]
    fn windows_desktop_keys_are_ours_only_without_explorer() {
        let mut t = sc::ALL.map(|a| a.default());
        let m = sc::MOD_WIN | sc::MOD_CONTROL;
        assert_eq!(key(&t, m, VK_LEFT as u32, true), Some(Cmd::Left));
        assert_eq!(key(&t, m, VK_RIGHT as u32, true), Some(Cmd::Right));
        assert_eq!(key(&t, m, b'D' as u32, true), Some(Cmd::New));
        assert_eq!(key(&t, m, VK_F4 as u32, true), Some(Cmd::Close));
        assert_eq!(key(&t, m, VK_LEFT as u32, false), None);
        assert_eq!(key(&t, sc::MOD_WIN, VK_LEFT as u32, true), None);
        assert_eq!(key(&t, m | sc::MOD_SHIFT, VK_LEFT as u32, true), None);
        t[Action::BarClip as usize] = sc::Shortcut::new(m, b'D' as u32);
        assert_eq!(key(&t, m, b'D' as u32, true), None);
    }

    #[test]
    fn commands_survive_the_post() {
        for c in [Cmd::Left, Cmd::Right, Cmd::New, Cmd::Close, Cmd::Prev, Cmd::SendLeft, Cmd::SendRight, Cmd::Go(0), Cmd::Go(2)] {
            assert_eq!(Cmd::of(c.code()), c);
        }
    }
}
