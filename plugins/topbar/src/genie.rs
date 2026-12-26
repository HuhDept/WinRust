//! App windows flow into the dock and out of it, as on a Mac. Windows tells of a minimized window only when it is gone, so
//! its picture is taken before: here when the dock minimizes it, else when the mouse goes down on its minimize button.

use super::*;
use crate::liquid::pop::genie::{self as run, Shot};
use std::rc::Rc;
use std::sync::Mutex;
use std::time::{Duration, Instant};

const FRESH: Duration = Duration::from_millis(1500); // a picture taken for a minimize is good for this long
const WHOLE: usize = 1; // the last windows whose picture is kept in full
const KEPT: usize = 5; // and all the pictures kept, the others in half size

struct Seen { win: isize, px: Vec<u32>, at: [i32; 4], round: bool, when: Instant }

static SEEN: Mutex<Option<Seen>> = Mutex::new(None);
thread_local! { static SHOTS: RefCell<Vec<(isize, Shot)>> = const { RefCell::new(Vec::new()) }; }

/// Windows' own shrinking of `w` off or on: both at once would be seen double.
unsafe fn own_motion(w: isize, on: bool) {
    let off = u32::from(!on);
    DwmSetWindowAttribute(w as HWND, 3, (&off as *const u32).cast(), 4); // DWMWA_TRANSITIONS_FORCEDISABLED
}

/// What is seen of the window `w`; None for one that does not fly: too small, another monitor's, filling the screen.
unsafe fn place(w: HWND) -> Option<[i32; 4]> {
    let mut r: RECT = zeroed();
    if DwmGetWindowAttribute(w, 9, (&raw mut r).cast(), size_of::<RECT>() as u32) != 0 { return None; } // DWMWA_EXTENDED_FRAME_BOUNDS
    flies([r.left, r.top, r.right, r.bottom], barmon::rect()).then_some([r.left, r.top, r.right, r.bottom])
}

fn flies(r: [i32; 4], screen: [i32; 4]) -> bool {
    let inside = r[0] >= screen[0] - 1 && r[1] >= screen[1] - 1 && r[2] <= screen[2] + 1 && r[3] <= screen[3] + 1;
    let fills = r[0] <= screen[0] && r[1] <= screen[1] && r[2] >= screen[2] && r[3] >= screen[3];
    inside && !fills && r[2] - r[0] >= 160 && r[3] - r[1] >= 100
}

fn wanted() -> bool { mac_dock() && !vert() && !at_top() && run::free() }

/// Takes the picture of the window in front, which is about to be minimized. Any thread.
unsafe fn look(w: HWND) -> bool {
    if w.is_null() || w != GetForegroundWindow() || IsIconic(w) != 0 { return false; }
    let mut pid = 0;
    GetWindowThreadProcessId(w, &mut pid);
    if pid == windows_sys::Win32::System::Threading::GetCurrentProcessId() { return false; }
    let Some(at) = place(w) else { return false };
    let mut px = liquid::grab_screen(at);
    if px.iter().step_by(997).all(|p| p & 0xFF_FFFF == 0) { return false; } // it does not let itself be copied
    px.iter_mut().for_each(|p| *p |= 0xFF00_0000);
    own_motion(w as isize, false);
    if let Some(old) = SEEN.lock().unwrap().replace(Seen { win: w as isize, px, at, round: IsZoomed(w) == 0, when: Instant::now() })
        && old.win != w as isize { own_motion(old.win, true); }
    true
}

/// Show desktop is about to minimize everything: the window in front flies.
pub(crate) fn before_desktop() {
    if !MAY.load(Relaxed) || !unsafe { look(GetForegroundWindow()) } { return; }
    // this press may bring windows back instead: then nobody asks for the picture
    std::thread::spawn(|| {
        std::thread::sleep(FRESH + Duration::from_millis(50));
        forget_old();
    });
}
static MAY: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false); // `wanted`, for other threads

/// Where the dock's button of `w` is.
unsafe fn icon(w: HWND) -> [f32; 4] {
    let r = button_rect(w, BAR.load(Relaxed) as HWND);
    let (cx, half) = ((r.left + r.right) as f32 / 2.0, (r.right - r.left) as f32 / 2.0 * 0.8);
    [cx - half, r.top as f32, cx + half, r.bottom as f32]
}

/// The window `w` has gone: its picture flies after it, when there is one.
unsafe fn fly(w: HWND) -> bool {
    let Some(s) = SEEN.lock().unwrap().take_if(|s| s.win == w as isize && s.when.elapsed() < FRESH) else { return false };
    let shot = Shot { w: s.at[2] - s.at[0], h: s.at[3] - s.at[1], px: Rc::new(s.px), at: s.at, round: s.round };
    let ok = run::away(s.win, shot.clone(), icon(w));
    SHOTS.with_borrow_mut(|v| {
        v.retain(|(x, _)| *x != s.win && IsWindow(*x as HWND) != 0);
        v.insert(0, (s.win, shot));
        v.truncate(KEPT);
        for (_, s) in v.iter_mut().skip(WHOLE) { *s = half(s); }
    });
    if !ok { own_motion(s.win, true); }
    later();
    ok
}

/// `s` in half size; one that is already stays as it is.
fn half(s: &Shot) -> Shot {
    if s.w <= (s.at[2] - s.at[0]) / 2 { return s.clone(); }
    let (w, h) = ((s.w / 2) as usize, (s.h / 2) as usize);
    let mut px = Vec::with_capacity(w * h);
    let mean = |a: u32, b: u32| (a & b) + (((a ^ b) >> 1) & 0x7F7F_7F7F);
    for y in 0..h {
        let row = |y: usize| &s.px[y * s.w as usize..][..2 * w];
        px.extend(row(2 * y).chunks_exact(2).zip(row(2 * y + 1).chunks_exact(2)).map(|(a, b)| mean(mean(a[0], a[1]), mean(b[0], b[1]))));
    }
    Shot { px: Rc::new(px), w: w as i32, h: h as i32, ..s.clone() }
}

/// The dock is about to minimize `w`.
pub(crate) unsafe fn leaves(w: HWND) {
    if wanted() && look(w) { fly(w); }
}

/// The dock brings `w` up; `up` does it. With a picture of it, that one comes first.
pub(crate) unsafe fn comes(w: HWND, up: impl FnOnce() + 'static) {
    if run::flying().is_some_and(|f| f != w as isize) { run::settle(); } // what was on its way is up before this one
    let shot = SHOTS.with_borrow_mut(|v| v.iter().position(|(x, _)| *x == w as isize).map(|i| v.remove(i).1));
    let Some(shot) = shot.filter(|_| wanted() && (IsIconic(w) != 0 || run::flying() == Some(w as isize))) else { return up() };
    own_motion(w as isize, false);
    run::back(w as isize, shot, icon(w), Box::new(up));
    later();
}

/// Window events: a press of the mouse, a window minimized. True: nothing more is to be done with it.
pub(crate) unsafe fn event(ev: u32, w: HWND) -> bool {
    MAY.store(wanted(), Relaxed);
    if ev == 0x0008 {
        let mut p: POINT = zeroed();
        let fg = GetForegroundWindow();
        if wanted() && GetCursorPos(&mut p) != 0 && place(fg).is_some_and(|r| on_buttons(r, (p.x, p.y), sc(1).max(1))) {
            look(fg);
            later();
        }
        return true;
    }
    if ev == 0x0016 && wanted() && run::flying() != Some(w as isize) { fly(w); }
    if ev == 0x0017 {
        // it is up again: its picture is old, and one still on its way down goes
        if run::leaving() == Some(w as isize) { run::settle(); }
        SHOTS.with_borrow_mut(|v| v.retain(|(x, _)| *x != w as isize));
    }
    false
}

/// Whether `p` is where a window at `r` has its minimize button: the upper right corner. `s`: the scale.
fn on_buttons(r: [i32; 4], p: (i32, i32), s: i32) -> bool {
    (r[2] - 230 * s..r[2] - 40 * s).contains(&p.0) && (r[1]..r[1] + 52 * s).contains(&p.1)
}

/// Looks after the windows that Windows is not to animate: they get their own motion back.
unsafe fn later() {
    SetTimer(BAR.load(Relaxed) as HWND, 47, 700, Some(clean));
}

/// A picture nobody asked for goes, and its window moves on its own again.
fn forget_old() {
    let old = SEEN.lock().unwrap().take_if(|s| s.when.elapsed() >= FRESH);
    if let Some(s) = &old { unsafe { own_motion(s.win, true); } }
}

unsafe extern "system" fn clean(bar: HWND, _: u32, id: usize, _: u32) {
    for w in run::ended() { own_motion(w, true); }
    forget_old();
    if run::flying().is_none() && SEEN.lock().unwrap().is_none() { KillTimer(bar, id); }
}

/// `--preview genie`: a drawn window flies down and comes back, again and again.
pub(crate) unsafe fn preview() {
    unsafe extern "system" fn next(_: HWND, _: u32, _: usize, _: u32) {
        thread_local! { static N: Cell<u32> = const { Cell::new(0) }; }
        let n = N.replace(N.get() + 1);
        let at = if n % 4 < 2 { [360, 140, 1460, 860] } else { [0, 28, 1920, 1000] };
        let (w, h) = (at[2] - at[0], at[3] - at[1]);
        let px = (0..w * h).map(|i| {
            let (x, y) = (i % w, i / w);
            let line = y > 90 && y % 28 < 9 && x > 280 && x < 300 + (y * 7919 / 28 * 37) % (w - 340).max(1);
            if y < 40 { if x > w - 40 && y > 12 && y < 28 { 0xFFE0_4040 } else { 0xFF2B_3A55 } } else if x < 240 { 0xFFE4_E9F2 } else if line { 0xFF50_5866 } else { 0xFFFB_FCFE }
        }).collect();
        let (shot, icon) = (Shot { px: Rc::new(px), w, h, at, round: n % 4 < 2 }, [1000.0, 1018.0, 1044.0, 1062.0]);
        if n.is_multiple_of(2) { run::away(1, shot, icon); } else { run::back(1, half(&shot), icon, Box::new(|| ())); }
    }
    SetTimer(null_mut(), 0, 900, Some(next));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_ordinary_windows_fly() {
        let screen = [0, 0, 1920, 1080];
        assert!(flies([200, 100, 1400, 900], screen));
        assert!(flies([0, 28, 1920, 1010], screen)); // maximized
        assert!(!flies([0, 0, 1920, 1080], screen)); // a game
        assert!(!flies([1800, 100, 2600, 700], screen)); // on two monitors
        assert!(!flies([10, 10, 110, 60], screen));
    }

    #[test]
    fn a_press_counts_only_near_the_minimize_button() {
        let r = [200, 100, 1400, 900];
        assert!(on_buttons(r, (1290, 115), 1));
        assert!(!on_buttons(r, (1390, 115), 1)); // the cross
        assert!(!on_buttons(r, (1290, 400), 1) && !on_buttons(r, (400, 115), 1));
    }

    #[test]
    fn older_pictures_take_a_quarter_of_the_room() {
        let s = Shot { px: Rc::new(vec![0xFF80_8080; 400 * 200]), w: 400, h: 200, at: [0, 0, 400, 200], round: true };
        let h = half(&s);
        assert_eq!((h.w, h.h, h.px.len(), h.px[0], h.at), (200, 100, 20_000, 0xFF80_8080, s.at));
        assert_eq!(half(&h).w, 200); // once only
    }
}
