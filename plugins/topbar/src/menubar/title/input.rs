//! The mouse on it. The window buttons act when the button is let go over them; an empty place of the bar works like a title
//! bar: a double click, or a pull down, makes the app a normal window again.

use super::*;

thread_local! {
    static HELD: Cell<i32> = const { Cell::new(NONE) }; // the window button pressed
    static OPEN: Cell<i32> = const { Cell::new(NONE) }; // the menu opened last
    static GRAB: Cell<Option<POINT>> = const { Cell::new(None) }; // an empty place is held since here
    static LAST: Cell<(u64, i32)> = const { Cell::new((0, 0)) }; // the last click on an empty place: when, x
}

unsafe fn middle(h: i32) -> i32 {
    let at = SPOTS.with_borrow(|v| v.iter().find(|s| s.0 == h).map_or(0, |s| (s.1 + s.2) / 2));
    barmon::left() + at
}

/// A press on the element `h`.
pub(in crate::menubar) unsafe fn press(bar: HWND, h: i32, left: bool) {
    if (CLOSE..=MIN).contains(&h) {
        if fly::any_open() { fly::close(); }
        HELD.set(if left { h } else { NONE });
    } else if left && fly::is_open(fly::Kind::Menu) && OPEN.get() == h {
        fly::close(); // a second click closes it
    } else if left {
        open(bar, h);
    }
}

unsafe fn open(bar: HWND, h: i32) {
    OPEN.set(h);
    let cx = middle(h);
    if h == NAME {
        return name_menu(bar, cx);
    }
    let Some(m) = usize::try_from(MENU - h).ok().and_then(|i| SHOWN.with_borrow(|s| s.menus.get(i).cloned())) else { return };
    if m.from != From::Window && fly::any_open() && matches!(m.from, From::Auto(_)) { fly::close(); }
    menus::open_menu(window_shown(), &m, bar, cx);
}

/// The dock's own menu for the app in front: new window, pin, its windows, close.
unsafe fn name_menu(bar: HWND, cx: i32) {
    if let Some((i, _)) = siblings(APP_FG.get()) {
        app_menu_on(BAR.load(Relaxed) as HWND, i, Some((cx, bar, true)));
    }
}

/// While one of the menus is open, the pointer on another name opens that one, as in every menu bar.
pub(in crate::menubar) unsafe fn slide(bar: HWND, h: i32) {
    let menu = |h: i32| h <= NAME && is(h);
    if menu(h) && menu(OPEN.get()) && h != OPEN.get() && fly::is_open(fly::Kind::Menu) {
        open(bar, h);
    }
}

/// The button was let go over `h`. True: it was one of the window buttons.
pub(in crate::menubar) unsafe fn release(h: i32) -> bool {
    if GRAB.take().is_some() { ReleaseCapture(); }
    let held = HELD.replace(NONE);
    let w = window_shown();
    if held == NONE || held != h || w.is_null() {
        return held != NONE;
    }
    match h {
        MIN => minimize(w),
        RESTORE => menus::restore(w),
        _ => if PostMessageW(w, WM_SYSCOMMAND, SC_CLOSE as usize, 0) == 0 { close_window(w) },
    }
    true
}

/// A press on an empty place of the bar, at `x`.
pub(in crate::menubar) unsafe fn empty(bar: HWND, x: i32) {
    if !shown() {
        return;
    }
    let (now, (at, was)) = (now_ms(), LAST.get());
    if now.saturating_sub(at) <= GetDoubleClickTime() as u64 && (x - was).abs() <= sc(4) {
        LAST.set((0, 0));
        return menus::restore(window_shown());
    }
    LAST.set((now, x));
    let mut p: POINT = zeroed();
    GetCursorPos(&mut p);
    GRAB.set(Some(p));
    SetCapture(bar);
}

/// The pointer moves. True: an empty place is held, so nothing else happens.
pub(in crate::menubar) unsafe fn drag() -> bool {
    let Some(from) = GRAB.get() else { return false };
    let mut p: POINT = zeroed();
    GetCursorPos(&mut p);
    if p.y - from.y > sc(12) {
        GRAB.set(None);
        ReleaseCapture();
        menus::tear_off(window_shown(), p);
    }
    true
}

/// A right click on `h`. False: the bar's own menu is to open.
pub(in crate::menubar) unsafe fn right(bar: HWND, h: i32) -> bool {
    let w = window_shown();
    if h != NAME || w.is_null() {
        return false;
    }
    let (cx, hides) = (middle(h), place::hides(w));
    let mut it = fly::MItem::new(words::hide_row());
    it.on = hides;
    fly::menu_on(bar, cx, true, || fly::menu(cx, None, vec![it], move |_| {
        place::say(w, !hides);
        update();
    }));
    true
}
