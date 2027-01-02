//! Dragging a tray icon between the bar and the chevron's flyout, as on the Windows taskbar: off the bar or onto the
//! chevron hides it there, from the flyout onto the bar brings it back.
use super::*;

/// The pointer while it carries an icon: a copy of it, because the app may replace its own at any time.
struct Carried(HICON);

impl Drop for Carried {
    fn drop(&mut self) {
        unsafe {
            SetCursor(LoadCursorW(null_mut(), IDC_ARROW));
            DestroyIcon(self.0);
        }
    }
}

thread_local! {
    static CARRIED: RefCell<Option<Carried>> = const { RefCell::new(None) };
}

/// A drop at `(x, y)` is off the bar `bar`: clear of its edge, so a click that slips by a pixel stays a click.
fn off_bar(bar: RECT, (x, y): (i32, i32), slack: i32) -> bool {
    x < bar.left - slack || x >= bar.right + slack || y < bar.top - slack || y >= bar.bottom + slack
}

/// The icon held on the bar would go into the flyout if it was dropped now. `h`: what the pointer is over.
pub(crate) unsafe fn hides_at(bar: HWND, h: i32) -> bool {
    if h == TAPP { return true; } // the chevron
    let (mut r, mut at): (RECT, POINT) = (zeroed(), zeroed());
    GetWindowRect(bar, &mut r) != 0 && GetCursorPos(&mut at) != 0 && off_bar(r, (at.x, at.y), sc(6))
}

/// The pointer stands on the main bar, where an icon dragged out of the flyout is taken.
pub(crate) unsafe fn over_bar() -> bool {
    let (mut r, mut at): (RECT, POINT) = (zeroed(), zeroed());
    GetWindowRect(BAR.load(Relaxed) as HWND, &mut r) != 0 && GetCursorPos(&mut at) != 0 && !off_bar(r, (at.x, at.y), 0)
}

/// The kept icon the pointer is over on the main bar.
pub(crate) unsafe fn key_under_pointer() -> Option<String> {
    let bar = BAR.load(Relaxed) as HWND;
    let mut at: POINT = zeroed();
    if GetCursorPos(&mut at) == 0 || ScreenToClient(bar, &mut at) == 0 { return None; }
    tray_key(hit(bar, at.x, at.y))
}

/// Shows the icon of `key` at the pointer while it is over a place that takes it.
pub(crate) unsafe fn carry(key: &str, taken: bool) {
    CARRIED.with_borrow_mut(|c| {
        if !taken { *c = None; return; }
        if c.is_none() {
            let icon = TAPPS.with_borrow(|t| t.iter().find(|x| x.key == key).map_or(null_mut(), |x| x.icon));
            let copy = if icon.is_null() { null_mut() } else { CopyIcon(icon) };
            if !copy.is_null() { *c = Some(Carried(copy)); }
        }
        if let Some(c) = c { SetCursor(c.0); }
    });
}

pub(crate) fn put_down() {
    CARRIED.take();
}

#[test]
fn an_icon_is_off_the_bar_only_clear_of_its_edges() {
    let bar = RECT { left: 0, top: 1000, right: 1920, bottom: 1048 };
    assert!(off_bar(bar, (1700, 960), 6));
    assert!(!off_bar(bar, (1700, 995), 6), "a click that slipped off the edge");
    assert!(!off_bar(bar, (1700, 1020), 6));
    let side = RECT { left: 0, top: 0, right: 48, bottom: 1048 };
    assert!(off_bar(side, (120, 700), 6) && !off_bar(side, (50, 700), 6));
}
