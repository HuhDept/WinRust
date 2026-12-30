//! Where a glass panel flows out of: the button it belongs to.

use super::*;
use crate::liquid::pop::{self, Area};

/// A button's middle and half its width, on the bar beside `panel` (left, top, right, bottom; `under`: the panel hangs from it).
fn beside(panel: [i32; 4], cx: i32, half: i32, under: bool, (gap, thick): (i32, i32)) -> Area {
    let cx = cx.clamp(panel[0].min(panel[2]), panel[2]);
    let (top, bottom) = if under { (panel[1] - gap - thick, panel[1] - gap) } else { (panel[3] + gap, panel[3] + gap + thick) };
    [cx - half, top, cx + half, bottom].map(|v| v as f32)
}

thread_local! { static AT_POINTER: Cell<bool> = const { Cell::new(false) }; } // the menu opening now belongs to a tile, not to the bar

/// The panel `k` has a tail to its button: all but Start and what opens elsewhere.
fn tailed(k: Kind) -> bool {
    crate::mac() && fly_glass(k) && k != Kind::Start && !(k == Kind::Cal && CAL_MINI.get()) && !AT_POINTER.get()
}

/// The room between the bar and the panel `k`.
pub(super) fn air(k: Kind) -> i32 { if tailed(k) { sc(12) } else { sc(8) } }

/// Runs `open`, which opens the menu of something that is not on a bar.
pub(super) fn at_pointer<R>(open: impl FnOnce() -> R) -> R {
    let was = AT_POINTER.replace(true);
    let out = open();
    AT_POINTER.set(was);
    out
}

/// The panel now open as `k`, in the window `hw`: where it comes from, and whether that is its button.
unsafe fn from(k: Kind, hw: HWND) -> (Area, bool) {
    let mut r: RECT = zeroed();
    GetWindowRect(hw, &mut r);
    let p = [r.left, r.top, r.right, r.bottom];
    let on = |w: HWND| MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST) == MonitorFromWindow(hw, MONITOR_DEFAULTTONEAREST);
    let bar = crate::BAR.load(Relaxed) as HWND;
    if vert() && on(bar) {
        // out of the side the bar is at
        let left = i18n::style::side() == i18n::style::Side::Left;
        let (x, y) = (if left { p[0] - sc(30) } else { p[2] + sc(10) }, if k == Kind::Menu { MENU_X.get() } else { (p[1] + p[3]) / 2 }.clamp(p[1], p[3]));
        return ([x, y - sc(12), x + sc(20), y + sc(12)].map(|v| v as f32), k == Kind::Menu);
    }
    let mut at: POINT = zeroed();
    GetCursorPos(&mut at);
    let pressed = (p[0]..p[2]).contains(&at.x) && wnd::point_in_any_bar(at);
    let mut sure = true;
    let mut guess = |at| { sure = false; at };
    let (cx, half) = match k {
        Kind::Start if on(bar) => (crate::tip_cx(&crate::bar_layout(bar), 0), sc(16)),
        Kind::Start if crate::mac_dock() => (p[0] + sc(30), sc(16)),
        Kind::Menu | Kind::Group if on(bar) => (MENU_X.get(), sc(14)),
        Kind::Cal if CAL_MINI.get() => ((p[0] + p[2]) / 2, sc(40)),
        _ if crate::menubar::holds(k) && on(bar) => crate::menubar::button(k, at).unwrap_or_else(|| guess(((p[0] + p[2]) / 2, sc(12)))),
        _ if pressed => (at.x, sc(12)),
        Kind::Start => ((p[0] + p[2]) / 2, sc(16)),
        _ => guess((p[2] - sc(40), sc(12))),
    };
    (beside(p, cx, half, FIN_TOP.get(), (sc(12), sc(18))), sure)
}

/// The panel `k`, just made and not shown yet, comes out of its button.
pub(super) unsafe fn enter(k: Kind, hw: HWND) {
    if fly_glass(k) { pop::enter(hw, if k == Kind::Cal && CAL_NOTES.get() { u8::MAX } else { k as u8 }, from(k, hw).0, 1.0); }
    point(k, hw);
}

unsafe fn point(k: Kind, hw: HWND) {
    let at = Some(from(k, hw)).filter(|f| tailed(k) && f.1).map(|f| f.0);
    crate::liquid::tail::point(hw, at, draw::glass_radius(k));
}

thread_local! { static BAR_OF_MENU: Cell<Option<(HWND, i32, bool)>> = const { Cell::new(None) }; }

/// Runs `open`, which may open a menu: that one is made at screen x `cx` of `bar` (`top`: a bar at the top) from the start.
/// Made at the main dock and moved afterwards, it was painted twice and its drop ran where nobody saw it.
pub(crate) fn menu_on<R>(bar: HWND, cx: i32, top: bool, open: impl FnOnce() -> R) -> R {
    let was = BAR_OF_MENU.replace(Some((bar, cx, top)));
    let out = open();
    BAR_OF_MENU.set(was);
    out
}

/// The panel `k` is made but not shown: a menu goes to the bar it was asked for on.
pub(super) fn place(k: Kind) {
    if k == Kind::Menu && let Some((bar, cx, top)) = BAR_OF_MENU.get() { move_menu(cx, bar, top); }
}

/// It was moved to another place.
pub(super) unsafe fn moved(k: Kind) {
    if fly_glass(k) { pop::aim(FH.get(), from(k, FH.get()).0); }
    point(k, FH.get());
}

#[test]
fn the_drop_starts_at_the_bar() {
    let p = [100, 50, 400, 600];
    assert_eq!(beside(p, 380, 10, true, (12, 18)), [370.0, 20.0, 390.0, 38.0]);
    assert_eq!(beside(p, 900, 10, false, (12, 18)), [390.0, 612.0, 410.0, 630.0]); // never beyond the panel
}
