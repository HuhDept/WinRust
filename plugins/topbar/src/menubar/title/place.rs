//! Where a maximized window stands: moved up so far that its title row (and its menu row) lies under the top bar. Its lower
//! edge stays. Windows snaps a maximized window of nearly the size it maximizes to back into the work area (`Reach` has what it
//! lets through), so for the moment of the move the work area is as large as the window. A normal maximize, or this bar
//! going, puts the window right again.

use super::*;

const TALLEST: i32 = 160; // logical px: more than this is no title row

#[derive(Clone, Copy, Default)]
struct Lift {
    win: isize,
    moves: Moves,
    up: bool, // it is to stand higher than Windows puts it
    own: Option<(i32, i32)>, // the row the app draws itself, for a window so wide
}

/// When a window was moved, ms. An app that puts itself back, or changes its title row with every move, would go up and
/// down without end and the bar's glass with it: it is left alone for a while.
#[derive(Clone, Copy, Default)]
pub(super) struct Moves {
    last: [u64; 5],
    quiet: u64, // until then
}

impl Moves {
    /// Whether it may be moved now. The fifth move within half a minute was the last one.
    pub(super) fn may(&mut self, now: u64) -> bool {
        if now < self.quiet || now.saturating_sub(self.last[4]) < 250 {
            return false; // or its last move is still on its way
        }
        if self.last[0] != 0 && now - self.last[0] < 30_000 {
            (self.quiet, self.last) = (now + 120_000, [0; 5]);
            return false;
        }
        self.last.rotate_left(1);
        self.last[4] = now;
        true
    }

    pub(super) fn quiet(&self, now: u64) -> bool {
        now < self.quiet
    }
}

thread_local! {
    static LIFTS: RefCell<Vec<Lift>> = const { RefCell::new(Vec::new()) };
    static SAID: RefCell<Option<Vec<(String, bool)>>> = const { RefCell::new(None) }; // the user's choice per app
}

/// Apps whose own top row holds nothing but the title and the window buttons.
const PLAIN: [&str; 2] = ["whatsapp.root.exe", "whatsapp.exe"];

fn file() -> std::path::PathBuf {
    appdata_file("topbar-title-rows.txt")
}

/// `+app.exe`: its row is hidden, `-app.exe`: it stays.
pub(super) fn parse(text: &str) -> Vec<(String, bool)> {
    let line = |l: &str| Some((l.get(1..)?.trim().to_lowercase(), l.starts_with('+'))).filter(|x| !x.0.is_empty() && l.starts_with(['+', '-']));
    text.lines().map(str::trim).filter_map(line).collect()
}

fn exe_name(w: HWND) -> String {
    unsafe { exe_of(w) }.rsplit('\\').next().unwrap_or("").to_lowercase()
}

/// What the user said about the app of `w`.
fn said(exe: &str) -> Option<bool> {
    SAID.with_borrow_mut(|s| {
        let all = s.get_or_insert_with(|| if cfg!(test) { Vec::new() } else { parse(&std::fs::read_to_string(file()).unwrap_or_default()) });
        all.iter().find(|a| a.0 == exe).map(|a| a.1)
    })
}

/// The user's choice for the app of `w`: hide its row or leave it.
pub(super) unsafe fn say(w: HWND, hide: bool) {
    let exe = exe_name(w);
    if exe.is_empty() {
        return;
    }
    said(&exe); // read once
    let text = SAID.with_borrow_mut(|s| {
        let all = s.get_or_insert_default();
        all.retain(|a| a.0 != exe);
        all.push((exe, hide));
        all.iter().map(|(e, h)| format!("{}{e}\n", if *h { '+' } else { '-' })).collect::<String>()
    });
    let _ = winrust_common::user_fs::write(file(), text);
    LIFTS.with_borrow_mut(|v| if let Some(l) = v.iter_mut().find(|l| l.win == w as isize) { (l.moves, l.own) = (Moves::default(), None) });
}

/// How many px of a window are hidden. `above`: what Windows draws over the content (title and menu row), `menu`: a menu row
/// the app draws at the top of its content, `own`: a title row the app draws itself, asked only where it may be hidden.
pub(super) fn hidden(above: i32, menu: i32, said: Option<bool>, title: i32, own: impl FnOnce() -> i32) -> i32 {
    if said == Some(false) {
        0
    } else if above >= title {
        above + menu
    } else {
        own()
    }
}

/// How far Windows lets a window be moved up when `px` are to be hidden. `bar`: the top bar's height, so far the work area can
/// grow; `free`: from there on the title is off the screen and Windows does not interfere. Between the two there is nothing:
/// a few px more are hidden, or the rest of the row stays in sight.
pub(super) fn reach(px: i32, bar: i32, free: i32, more: i32) -> i32 {
    if px <= bar || px >= free { px } else if free - px <= more { free } else { bar }
}

static MOVING: AtomicBool = AtomicBool::new(false);

/// The work area is another one for a moment: nothing is wrong with it.
pub(crate) fn moving() -> bool {
    MOVING.load(Relaxed)
}

/// Moves `w` while the work area reaches up to `top + frame`. On a thread of its own: it waits for the app.
unsafe fn shift_in_larger_area(w: HWND, r: RECT, top: i32, frame: i32) {
    let w = w as isize;
    crate::shared::spawn(move || {
        static ONE: Mutex<()> = Mutex::new(());
        let _one = ONE.lock().unwrap_or_else(|e| e.into_inner());
        let w = w as HWND;
        let (mut out, mut mi): (usize, MONITORINFO) = (0, zeroed());
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        if SendMessageTimeoutW(w, WM_NULL, 0, 0, SMTO_ABORTIFHUNG, 150, &mut out) == 0 || GetMonitorInfoW(MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST), &mut mi) == 0 {
            return; // it is busy: the next round tries again
        }
        let mut area = RECT { top: top + frame, ..mi.rcWork };
        MOVING.store(true, Relaxed);
        SystemParametersInfoW(SPI_SETWORKAREA, 0, &mut area as *mut _ as *mut _, 0); // told to nobody
        if IsZoomed(w) != 0 {
            SetWindowPos(w, null_mut(), r.left, top, r.right - r.left, r.bottom - top, SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOSENDCHANGING);
        }
        SystemParametersInfoW(SPI_SETWORKAREA, 0, &mut mi.rcWork as *mut _ as *mut _, 0);
        MOVING.store(false, Relaxed);
    });
}

/// `w` was moved up, and holds.
pub(crate) fn lifted(w: HWND) -> bool {
    LIFTS.with_borrow(|v| v.iter().any(|l| l.win == w as isize && l.up))
}

/// Whether the row of `w` is hidden now.
pub(super) unsafe fn hides(w: HWND) -> bool {
    measure(w).is_some_and(|(r, frame, _)| r.top < barmon::top() + height() - frame)
}

/// Its rectangle, how far its invisible frame hangs over the monitor's edges, and what of it is to be hidden. None: it does
/// not stand where a maximized window does.
unsafe fn measure(w: HWND) -> Option<(RECT, i32, i32)> {
    let (mut r, m): (RECT, _) = (zeroed(), barmon::rect());
    let mut c = POINT { x: 0, y: 0 };
    if GetWindowRect(w, &mut r) == 0 || ClientToScreen(w, &mut c) == 0 {
        return None;
    }
    let frame = m[0] - r.left;
    let base = m[1] + height() - frame;
    if !(0..=sc(16)).contains(&frame) || r.right != m[2] + frame || !(base - sc(TALLEST)..=base).contains(&r.top) {
        return None;
    }
    let exe = exe_name(w);
    let say = said(&exe);
    let own = || if say == Some(true) || PLAIN.contains(&exe.as_str()) { own_row(w, r, frame) } else { 0 };
    let px = hidden(c.y - r.top - frame, auto::row(w), say, sc(18), own);
    let free = height() - frame + GetSystemMetrics(SM_CYCAPTION);
    Some((r, frame, reach(px.clamp(0, sc(TALLEST)), height(), free, sc(5))))
}

/// Moves the maximized window `w` to where its title row is hidden, or back when it is not to be.
pub(super) unsafe fn fit(w: HWND) {
    let Some((r, frame, px)) = measure(w) else { return };
    let base = barmon::top() + height() - frame;
    let (mut top, now) = (base - px, now_ms());
    LIFTS.with_borrow_mut(|v| {
        v.retain(|l| IsWindow(l.win as HWND) != 0);
        if px == 0 && r.top == top && v.iter().all(|l| l.win != w as isize) {
            return; // nothing to do with it
        }
        let i = v.iter().position(|l| l.win == w as isize).unwrap_or_else(|| {
            v.push(Lift { win: w as isize, ..Default::default() });
            v.len() - 1
        });
        let l = &mut v[i];
        let moves = r.top != top && l.moves.may(now);
        let quiet = l.moves.quiet(now);
        l.up = px > 0 && !quiet;
        if quiet && r.top < base {
            top = base; // left alone, with its title in sight
        } else if !moves {
            return;
        }
        crate::liquid::note(&format!("title: {} from {} to {top}{}", exe_name(w), r.top, if quiet { ", left alone" } else { "" }));
        if px > 0 && px <= height() && !quiet { shift_in_larger_area(w, r, top, frame) } else { shift(w, r, top) }
    });
}

unsafe fn shift(w: HWND, r: RECT, top: i32) {
    SetWindowPos(w, null_mut(), r.left, top, r.right - r.left, r.bottom - top, SWP_NOZORDER | SWP_NOACTIVATE | SWP_NOSENDCHANGING | SWP_ASYNCWINDOWPOS);
}

/// Every window that was moved up stands again as Windows maximizes it.
pub(super) unsafe fn all_back() {
    for l in LIFTS.take() {
        let w = l.win as HWND;
        let mut r: RECT = zeroed();
        if IsWindow(w) == 0 || IsZoomed(w) == 0 || GetWindowRect(w, &mut r) == 0 {
            continue;
        }
        let m = barmon::rect();
        let base = m[1] + height() - (m[0] - r.left).clamp(0, sc(16));
        if r.top < base {
            shift(w, r, base);
        }
    }
}

/// The window right behind the middle of the top bar is one that was moved up.
pub(super) unsafe fn behind() -> bool {
    if LIFTS.with_borrow(Vec::is_empty) {
        return false;
    }
    let (x, y) = (barmon::left() + barmon::width() / 2, barmon::top() + height() / 2);
    let mut w = GetTopWindow(null_mut());
    for _ in 0..1000 {
        if w.is_null() {
            break;
        }
        let (mut r, mut pid, mut cloaked): (RECT, u32, u32) = (zeroed(), 0, 0);
        if IsWindowVisible(w) != 0 && IsIconic(w) == 0 && GetWindowRect(w, &mut r) != 0 && r.left <= x && x < r.right && r.top <= y && y < r.bottom {
            GetWindowThreadProcessId(w, &mut pid);
            DwmGetWindowAttribute(w, 14, &mut cloaked as *mut _ as _, 4);
            let through = GetWindowLongW(w, GWL_EXSTYLE) as u32 & (WS_EX_TRANSPARENT | WS_EX_NOACTIVATE | WS_EX_TOOLWINDOW) != 0; // an overlay
            if pid != std::process::id() && cloaked == 0 && !through {
                return lifted(w);
            }
        }
        w = GetWindow(w, GW_HWNDNEXT);
    }
    false
}

/// The height of the title row an app draws itself: as far down as the app calls that place its title. 0: there is none.
unsafe fn own_row(w: HWND, r: RECT, frame: i32) -> i32 {
    let wide = r.right - r.left;
    if let Some(px) = LIFTS.with_borrow(|v| v.iter().find(|l| l.win == w as isize).and_then(|l| l.own).filter(|o| o.0 == wide)) {
        return px.1;
    }
    let top = r.top + frame;
    let title = |x: i32, y: i32| {
        let mut hit = 0usize;
        let at = (y as u16 as isize) << 16 | x as u16 as isize;
        SendMessageTimeoutW(w, WM_NCHITTEST, 0, at, SMTO_ABORTIFHUNG, 60, &mut hit) != 0 && hit == HTCAPTION as usize
    };
    let px = row_height(sc(10), sc(64), |part, y| title(r.left + wide * part / 100, top + y));
    LIFTS.with_borrow_mut(|v| match v.iter_mut().find(|l| l.win == w as isize) {
        Some(l) => l.own = Some((wide, px)),
        None => v.push(Lift { win: w as isize, own: Some((wide, px)), ..Default::default() }),
    });
    px
}

/// `title(percent of the width, y)`: this place moves the window. Most of the row must, or there is something to use in it.
pub(super) fn row_height(from: i32, most: i32, title: impl Fn(i32, i32) -> bool) -> i32 {
    let parts = [20, 30, 40, 50, 60, 70];
    if parts.iter().filter(|&&p| title(p, from)).count() < 5 {
        return 0;
    }
    let middle = if title(50, from) { 50 } else { 40 };
    (from..most).step_by(2).find(|&y| !title(middle, y)).unwrap_or(0)
}
