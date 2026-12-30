//! The title bar of a maximized app, in the top bar: the app's name, its menus, and at the far right minimize, restore and
//! close. The window itself is moved up so that its own title row lies under the top bar (place.rs); nothing in the app is
//! changed. It belongs to the app in front, on the main monitor. An administrator's program stays as it is.

use super::*;

mod auto;
mod draw;
mod input;
mod menus;
mod place;
#[cfg(test)]
mod tests;
mod words;
pub(super) use draw::{paint_buttons, paint_left};
pub(crate) use draw::room;
pub(super) use input::{drag, empty, press, release, right, slide};
pub(crate) use place::{lifted, moving};
pub(super) use words::setting_words;

const MIN: i32 = -801;
const RESTORE: i32 = -802;
const CLOSE: i32 = -803;
const NAME: i32 = -804;
const MENU: i32 = -810; // the first menu, the next ones below it

/// Where a menu comes from.
#[derive(Clone, Copy, PartialEq, Debug)]
enum From {
    App(i32),  // its own menu bar, by position
    Auto(i32), // the app shows it itself, asked through the accessibility system
    Window,    // ours
}

#[derive(Clone, PartialEq, Debug)]
struct Menu {
    name: String,
    from: From,
}

/// The maximized app in front: its window (0: there is none) and its menus.
#[derive(Clone, PartialEq, Default, Debug)]
struct Front {
    win: isize,
    menus: Vec<Menu>,
}

thread_local! {
    static SHOWN: RefCell<Front> = const { RefCell::new(Front { win: 0, menus: Vec::new() }) };
    static SPOTS: RefCell<Vec<(i32, i32, i32)>> = const { RefCell::new(Vec::new()) }; // the elements drawn last at the left: id, left, right
    static BEHIND: Cell<bool> = const { Cell::new(false) }; // a hidden title row lies right under the bar
    static SAMPLE: Cell<bool> = const { Cell::new(false) };
}

/// Switched on, beside a top bar.
fn wanted() -> bool {
    on() && opt(Opt::NoTitles) == 0
}

fn shown() -> bool {
    SHOWN.with_borrow(|s| s.win != 0)
}

fn window_shown() -> HWND {
    SHOWN.with_borrow(|s| s.win) as HWND
}

/// One of the elements here.
pub(super) fn is(h: i32) -> bool {
    (MIN - 60..=MIN).contains(&h)
}

/// The element at `x` of the bar, `width` px wide.
pub(super) fn hit(x: i32, width: i32) -> Option<i32> {
    if let Some(h) = draw::button_at(x, width) {
        return Some(h);
    }
    SPOTS.with_borrow(|v| v.iter().find(|s| (s.1..s.2).contains(&x)).map(|s| s.0))
}

/// Follows the app in front. Called on window events and once a second.
pub(crate) unsafe fn update() {
    if SAMPLE.get() || FULLSCREEN.load(Relaxed) {
        return;
    }
    let (w, on) = (app_window(), wanted());
    let now = if on && fits(w) { Front { win: w as isize, menus: menus_of(w) } } else { Front::default() };
    if !on {
        place::all_back();
    } else if now.win != 0 {
        place::fit(w);
    }
    let behind = on && place::behind();
    if BEHIND.replace(behind) != behind || SHOWN.with_borrow(|s| *s != now) {
        crate::liquid::note(&format!("title: app {:x}, {} menus, behind {behind}", now.win, now.menus.len()));
        SHOWN.set(now);
        invalidate();
    }
}

/// `w` is a maximized app window of the main monitor that lets the bar act on it.
unsafe fn fits(w: HWND) -> bool {
    thread_local! { static ABOVE: Cell<(isize, bool)> = const { Cell::new((0, false)) }; }
    if w.is_null() || IsWindowVisible(w) == 0 || IsIconic(w) != 0 || IsZoomed(w) == 0 || IsHungAppWindow(w) != 0 {
        return false;
    }
    if GetWindowLongW(w, GWL_STYLE) as u32 & WS_CAPTION != WS_CAPTION {
        return false; // a game or a video: never touched
    }
    let mut mi: MONITORINFO = zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    let m = barmon::rect();
    if GetMonitorInfoW(MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST), &mut mi) == 0 || [mi.rcMonitor.left, mi.rcMonitor.top] != [m[0], m[1]] {
        return false;
    }
    if ABOVE.get().0 != w as isize {
        ABOVE.set((w as isize, crate::run::admin::above(w)));
    }
    !ABOVE.get().1
}

/// The app's menus, then ours.
unsafe fn menus_of(w: HWND) -> Vec<Menu> {
    let mut v = menus::names(w);
    if v.is_empty() {
        v = auto::names(w);
    }
    v.push(Menu { name: words::window().into(), from: From::Window });
    v
}

/// Where the glass of the bar `w` is to look instead of behind itself: below the title row that is hidden there, or that
/// row would shine through behind our text.
pub(crate) fn looks_at(w: HWND) -> Option<(i32, i32)> {
    (window() == Some(w) && BEHIND.get()).then(|| (barmon::left(), barmon::top() + 2 * height()))
}

/// The windows the app of `w` has on the dock, `w` among them, and the dock's button for it.
unsafe fn siblings(w: HWND) -> Option<(i32, Vec<HWND>)> {
    BTNS.with_borrow(|b| b.iter().position(|b| b.wins.contains(&w)).map(|i| (i as i32, b[i].wins.clone())))
}

/// For the preview: the name of an app with menus, maximized.
pub(super) fn sample() {
    SAMPLE.set(true);
    let mut menus: Vec<Menu> = (0..).zip(["File", "Edit", "Search", "View", "Encoding", "Language", "Tools"]).map(|(i, n)| Menu { name: n.into(), from: From::App(i) }).collect();
    menus.push(Menu { name: words::window().into(), from: From::Window });
    SHOWN.set(Front { win: 1, menus });
}

pub(super) fn sampled() -> Option<String> {
    SAMPLE.get().then(|| "Notepad++".into())
}
