//! The scrolling layout on real windows: which monitor each column belongs to, how far each strip has scrolled, the keys.
use super::*;
use super::places::{Area, areas};
use windows_sys::Win32::System::SystemInformation::GetTickCount64;
use windows_sys::Win32::UI::Input::KeyboardAndMouse::{GetAsyncKeyState, VK_LBUTTON, VK_RBUTTON};

/// After a move Windows and the programs need a while: before this the position read can still be the old one.
const MOVING_MS: u64 = 700;

/// The strip of one monitor.
pub(super) struct View {
    screen: Rect,
    offset: i32,
    /// The last active column here: it stays in view while the focus is on another monitor too.
    active: HWND,
}

#[cfg(test)]
impl View {
    pub(super) fn offset(&self) -> i32 {
        self.offset
    }
}

pub(super) fn scrolling(s: &State) -> bool {
    s.mode == Mode::Scroll
}

/// The area without the margins, the columns and their stretches of strip: as wide as the window that needs the most.
fn spans_of(area: &Area) -> (Rect, Vec<Vec<usize>>, Vec<scroll::Span>) {
    let inner = layout::inset(area.work, area.gap);
    let columns = stack::columns(area);
    let widths: Vec<(i32, i32)> = columns.iter().map(|rows| {
        (area.wins[rows[0]].share, rows.iter().map(|&i| area.wins[i].min[0]).max().unwrap_or(0))
    }).collect();
    let spans = scroll::spans(&widths, inner[2] - inner[0], area.gap);
    (inner, columns, spans)
}

/// The places of a monitor's windows, with the strip where it is now.
pub(super) unsafe fn lay(s: &State, area: &Area) -> Vec<Rect> {
    let (inner, columns, spans) = spans_of(area);
    let offset = s.views.iter().find(|v| v.screen == area.screen).map_or(0, |v| v.offset);
    let screens = screens();
    let mut out = vec![[0; 4]; area.wins.len()];
    for (rows, column) in columns.iter().zip(scroll::rects(&spans, inner, offset)) {
        let [left, top, right, bottom] = scroll::tucked(column, area.screen, &screens, area.gap);
        let wants: Vec<(i32, i32)> = rows.iter().map(|&i| (area.wins[i].part, area.wins[i].min[1])).collect();
        for (&i, (from, to)) in rows.iter().zip(scroll::heights(&wants, bottom - top, area.gap)) {
            out[i] = [left, top + from, right, top + to];
        }
    }
    out
}

/// A mouse button is down: scrolling now would pull what is being clicked from under the pointer.
unsafe fn pressed() -> bool {
    [VK_LBUTTON, VK_RBUTTON].iter().any(|&k| GetAsyncKeyState(k as i32) < 0)
}

/// The strip was waiting for the mouse button to be let go, and now it has been.
pub(super) unsafe fn due(s: &State) -> bool {
    s.waiting && !pressed()
}

/// Gives every window a monitor and scrolls each strip to its active column.
pub(super) unsafe fn aim(s: &mut State, open: &[HWND]) {
    let still = GetTickCount64().saturating_sub(s.moved_at) > MOVING_MS;
    let (screens, mut columns) = (screens(), s.columns);
    for o in &mut s.order {
        if !open.contains(&o.w) || !tileable(o.w) {
            continue;
        }
        let now = match o.home {
            // moved to another monitor by someone else (Win+Shift+arrow): it becomes a column there
            Some(_) if still && o.w != held() && (o.sent.is_some() || o.zoomed) && !off_screen(o.w) => monitor(o.w),
            Some(home) => monitor_at(home), // the rectangle changes with the resolution
            None => monitor(o.w),
        };
        let now = now.map(|m| m.0);
        if o.home != now && o.home.is_some_and(|h| screens.contains(&h)) {
            columns += 1; // gone to another monitor: it leaves its column
            o.column = columns;
        }
        o.home = now;
    }
    s.columns = columns;
    s.waiting = pressed();
    let views = areas(s, open).iter().map(|area| {
        let (inner, columns, spans) = spans_of(area);
        let old = s.views.iter().find(|v| v.screen == area.screen);
        let at = |w: HWND| columns.iter().position(|rows| rows.iter().any(|&i| area.wins[i].w == w));
        let active = if at(s.framed).is_some() { s.framed } else { old.map_or(null_mut(), |v| v.active) };
        let shown = if s.waiting { None } else { at(active) };
        let offset = scroll::reveal(&spans, inner[2] - inner[0], old.map_or(0, |v| v.offset), shown);
        View { screen: area.screen, offset, active }
    }).collect();
    s.views = views;
}

/// Two columns of different monitors trade monitors as well.
pub(super) fn swap_homes(a: HWND, b: HWND) {
    STATE.with_borrow_mut(|s| {
        let at = |w| s.order.iter().position(|o| o.w == w);
        if let (Some(i), Some(j)) = (at(a), at(b)) {
            let (home, other) = (s.order[i].home, s.order[j].home);
            (s.order[i].home, s.order[j].home) = (other, home);
        }
        s.moved_at = unsafe { GetTickCount64() };
    });
}

/// The column in front goes to the next preset width.
pub(super) unsafe fn widen(wider: bool) {
    let front = GetForegroundWindow();
    adjust(|s| stack::set_share(s, front, |share| scroll::step(share, wider)));
}

/// Sends `w` to its place: gliding, or at once if the way there crosses another monitor.
pub(super) unsafe fn send(w: HWND, to: Rect) {
    if STATE.with_borrow(scrolling) && scroll::crosses(visible(w), to, &screens()) { put_now(w, to) } else { put(w, to) }
}
