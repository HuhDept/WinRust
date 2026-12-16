//! Win+Left/Right/Up/Down: keyboard window snapping. Explorer does this when it is the shell; without it the keys still
//! belong to the system (RegisterHotKey fails with 1409) but nothing acts on them. The keyboard hook (run.rs) swallows the
//! chord and posts WIN_SNAP; this module moves the window in front, Windows 11 style: halves, quarters, maximize, minimize,
//! and on to the next monitor from a half on the same side.
use super::*;
use windows_sys::{core::BOOL, Win32::UI::HiDpi::{DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2, SetThreadDpiAwarenessContext}};

/// RECT as a tuple: windows-sys gives it neither PartialEq nor Debug.
fn t(r: RECT) -> (i32, i32, i32, i32) {
    (r.left, r.top, r.right, r.bottom)
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Dir {
    Left,
    Right,
    Up,
    Down,
}

impl Dir {
    pub(crate) fn from_vk(vk: u32) -> Option<Dir> {
        match vk as u16 {
            VK_LEFT => Some(Dir::Left),
            VK_RIGHT => Some(Dir::Right),
            VK_UP => Some(Dir::Up),
            VK_DOWN => Some(Dir::Down),
            _ => None,
        }
    }
    pub(crate) fn from_wp(wp: usize) -> Option<Dir> {
        [Dir::Left, Dir::Right, Dir::Up, Dir::Down].get(wp).copied()
    }
    pub(crate) fn wp(self) -> usize {
        self as usize
    }
}

/// Where a (not maximized) window sits in its monitor's work area.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Place {
    Free,
    Left,
    Right,
    TopLeft,
    TopRight,
    BottomLeft,
    BottomRight,
}

impl Place {
    fn left_side(self) -> bool {
        matches!(self, Place::Left | Place::TopLeft | Place::BottomLeft)
    }
    fn right_side(self) -> bool {
        matches!(self, Place::Right | Place::TopRight | Place::BottomRight)
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Action {
    None,
    Snap(Place),
    /// the half of the next monitor in this direction that faces this one (Left: that monitor's right half)
    NextMonitor(Dir),
    /// back to the size and place it had before it was snapped
    Restore,
    Maximize,
    /// a maximized window back to its normal size
    Unmaximize,
    Minimize,
}

/// The rectangle a place takes in the work area `a` (visible frame, no invisible borders).
pub(crate) fn place_rect(p: Place, a: RECT) -> RECT {
    let (mx, my) = (a.left + (a.right - a.left) / 2, a.top + (a.bottom - a.top) / 2);
    let r = |left, top, right, bottom| RECT { left, top, right, bottom };
    match p {
        Place::Free => a,
        Place::Left => r(a.left, a.top, mx, a.bottom),
        Place::Right => r(mx, a.top, a.right, a.bottom),
        Place::TopLeft => r(a.left, a.top, mx, my),
        Place::TopRight => r(mx, a.top, a.right, my),
        Place::BottomLeft => r(a.left, my, mx, a.bottom),
        Place::BottomRight => r(mx, my, a.right, a.bottom),
    }
}

/// Which snapped place the visible frame `f` fills in work area `a` (within `tol` px on every edge), else Free.
pub(crate) fn classify(f: RECT, a: RECT, tol: i32) -> Place {
    let near = |x: RECT, y: RECT| (x.left - y.left).abs() <= tol && (x.top - y.top).abs() <= tol && (x.right - y.right).abs() <= tol && (x.bottom - y.bottom).abs() <= tol;
    [Place::Left, Place::Right, Place::TopLeft, Place::TopRight, Place::BottomLeft, Place::BottomRight].into_iter().find(|&p| near(f, place_rect(p, a))).unwrap_or(Place::Free)
}

/// The snapped place of a window from its visible frame `f` or its full rectangle `wr` (the drag-to-edge snap in
/// main.rs places the full rectangle, so its frame sits a border's width inside the half).
pub(crate) fn classify_window(f: RECT, wr: RECT, a: RECT) -> Place {
    match classify(f, a, 8) {
        Place::Free => classify(wr, a, 8),
        p => p,
    }
}

/// What one Win+arrow press does to a window at `p` (`max`: maximized; `p` is then ignored).
pub(crate) fn step(p: Place, max: bool, d: Dir) -> Action {
    match d {
        Dir::Left if max => Action::Snap(Place::Left),
        Dir::Right if max => Action::Snap(Place::Right),
        Dir::Up if max => Action::None,
        Dir::Down if max => Action::Unmaximize,
        Dir::Left if p.right_side() => Action::Restore,
        Dir::Right if p.left_side() => Action::Restore,
        Dir::Left if p.left_side() => Action::NextMonitor(Dir::Left),
        Dir::Right if p.right_side() => Action::NextMonitor(Dir::Right),
        Dir::Left => Action::Snap(Place::Left),
        Dir::Right => Action::Snap(Place::Right),
        Dir::Up => match p {
            Place::Left => Action::Snap(Place::TopLeft),
            Place::Right => Action::Snap(Place::TopRight),
            Place::BottomLeft => Action::Snap(Place::Left),
            Place::BottomRight => Action::Snap(Place::Right),
            _ => Action::Maximize,
        },
        Dir::Down => match p {
            Place::Left => Action::Snap(Place::BottomLeft),
            Place::Right => Action::Snap(Place::BottomRight),
            Place::TopLeft => Action::Snap(Place::Left),
            Place::TopRight => Action::Snap(Place::Right),
            _ => Action::Minimize,
        },
    }
}

/// Index of the monitor (by its rectangle) next to `cur` in direction `d` (Left/Right only): the nearest one whose centre
/// lies that way, else the farthest the other way (wraps around, as Windows does). None with one monitor.
pub(crate) fn next_monitor(mons: &[RECT], cur: usize, d: Dir) -> Option<usize> {
    let cx = |r: &RECT| (r.left + r.right) / 2;
    let me = cx(mons.get(cur)?);
    let others = mons.iter().enumerate().filter(|&(i, _)| i != cur);
    let ahead = others.clone().filter(|(_, r)| if d == Dir::Left { cx(r) < me } else { cx(r) > me });
    let near = if d == Dir::Left { ahead.max_by_key(|(_, r)| cx(r)) } else { ahead.min_by_key(|(_, r)| cx(r)) };
    near.or_else(|| if d == Dir::Left { others.max_by_key(|(_, r)| cx(r)) } else { others.min_by_key(|(_, r)| cx(r)) }).map(|(i, _)| i)
}

/// The visible frame each window had before its first snap, for Restore (HWND -> left, top, right, bottom).
static BEFORE: Mutex<Option<HashMap<isize, (i32, i32, i32, i32)>>> = Mutex::new(None);

/// One snap at a time: a second press while the first still moves the window (two passes, the app's DPI resize) would
/// read a half-moved frame and take the wrong step or remember the wrong size.
static BUSY: Mutex<()> = Mutex::new(());

/// Remote-desktop clients forward Win+arrow to the remote PC: they keep the keys.
const REMOTE: [&str; 7] = ["anydesk.exe", "mstsc.exe", "msrdc.exe", "rustdesk.exe", "teamviewer.exe", "vmconnect.exe", "parsecd.exe"];

/// Asked by the keyboard hook before it swallows Win+arrow: not for a fullscreen app (a game) or a remote-desktop client
/// in front; those get the keys as before.
pub(crate) unsafe fn wanted() -> bool {
    if FULLSCREEN.load(Relaxed) {
        return false;
    }
    let exe = exe_of(GetForegroundWindow());
    let name = exe.rsplit('\\').next().unwrap_or("");
    !REMOTE.contains(&name)
}

/// The window Win+arrow acts on: the one in front, unless it is the shell's own (desktop, bars, our flyouts).
unsafe fn target() -> HWND {
    let w = GetAncestor(GetForegroundWindow(), GA_ROOT);
    if w.is_null() || IsWindowVisible(w) == 0 {
        return null_mut();
    }
    let mut pid = 0;
    GetWindowThreadProcessId(w, &mut pid);
    if pid == std::process::id() {
        return null_mut();
    }
    let mut cls = [0u16; 64];
    let n = GetClassNameW(w, cls.as_mut_ptr(), cls.len() as i32).max(0) as usize;
    let cls = String::from_utf16_lossy(&cls[..n]);
    if matches!(cls.as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd" | "Shell_SecondaryTrayWnd") {
        return null_mut();
    }
    if GetWindowLongW(w, GWL_EXSTYLE) as u32 & WS_EX_TOOLWINDOW != 0 {
        return null_mut();
    }
    // a frozen app would block the move (and the caller) until it answers
    if IsHungAppWindow(w) != 0 {
        return null_mut();
    }
    w
}

unsafe fn work_area(m: HMONITOR) -> Option<(RECT, RECT)> {
    let mut mi: MONITORINFO = zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    (GetMonitorInfoW(m, &mut mi) != 0).then_some((mi.rcMonitor, mi.rcWork))
}

unsafe extern "system" fn collect_mon(m: HMONITOR, _: HDC, _: *mut RECT, l: LPARAM) -> BOOL {
    (*(l as *mut Vec<HMONITOR>)).push(m);
    1
}

/// Puts window `w` so that its visible frame is `f` (the invisible resize borders go outside it).
/// Twice when it lands on another monitor: the app may resize itself for the new DPI on the way (WM_DPICHANGED).
unsafe fn put(w: HWND, f: RECT) {
    for _ in 0..2 {
        let (mut wr, fr) = (zeroed::<RECT>(), frame(w));
        GetWindowRect(w, &mut wr);
        let (bl, bt, br, bb) = (fr.left - wr.left, fr.top - wr.top, wr.right - fr.right, wr.bottom - fr.bottom);
        SetWindowPos(w, null_mut(), f.left - bl, f.top - bt, f.right - f.left + bl + br, f.bottom - f.top + bt + bb, SWP_NOZORDER | SWP_NOACTIVATE);
        if t(frame(w)) == t(f) {
            break;
        }
    }
}

/// Handles one Win+arrow press (posted by the keyboard hook as WIN_SNAP). On its own short thread: moving another app's
/// window waits for that app, and the bar must never wait; the thread is per-monitor DPI aware (topbar is only system
/// aware), so every rectangle here is in physical pixels.
pub(crate) unsafe fn on_key(d: Dir) {
    let w = target();
    if w.is_null() {
        return;
    }
    let w = w as isize;
    std::thread::spawn(move || unsafe {
        let _one = BUSY.lock().unwrap_or_else(|e| e.into_inner());
        SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
        snap(w as HWND, d);
    });
}

unsafe fn window_rect(w: HWND) -> RECT {
    let mut r: RECT = zeroed();
    GetWindowRect(w, &mut r);
    r
}

unsafe fn snap(w: HWND, d: Dir) {
    if IsIconic(w) != 0 {
        // a minimized window still in front: Up brings it back, the other keys leave it alone
        if d == Dir::Up {
            ShowWindow(w, SW_RESTORE);
        }
        return;
    }
    let style = GetWindowLongW(w, GWL_STYLE) as u32;
    let max = IsZoomed(w) != 0;
    let mon = MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST);
    let Some((_, work)) = work_area(mon) else { return };
    let place = if max { Place::Free } else { classify_window(frame(w), window_rect(w), work) };
    let resizable = style & WS_THICKFRAME != 0;
    let act = step(place, max, d);
    match act {
        Action::None => {}
        Action::Minimize if style & WS_MINIMIZEBOX != 0 => _ = ShowWindow(w, SW_MINIMIZE),
        Action::Maximize if style & WS_MAXIMIZEBOX != 0 => _ = ShowWindow(w, SW_MAXIMIZE),
        Action::Unmaximize => _ = ShowWindow(w, SW_RESTORE),
        Action::Minimize | Action::Maximize => {}
        _ if !resizable => {} // like Windows: a fixed-size window does not snap
        Action::Restore => {
            let back = BEFORE.lock().ok().and_then(|mut m| m.get_or_insert_default().remove(&(w as isize)));
            let back = back.map(|(left, top, right, bottom)| RECT { left, top, right, bottom });
            // never snapped by us (or snapped by the mouse): the middle of the work area at two thirds of its size
            let back = back.unwrap_or_else(|| {
                let (ww, wh) = ((work.right - work.left) * 2 / 3, (work.bottom - work.top) * 2 / 3);
                let (x, y) = (work.left + (work.right - work.left - ww) / 2, work.top + (work.bottom - work.top - wh) / 2);
                RECT { left: x, top: y, right: x + ww, bottom: y + wh }
            });
            put(w, back);
        }
        Action::Snap(p) => {
            if max {
                ShowWindow(w, SW_RESTORE);
            }
            if place == Place::Free {
                // remember where it was (a maximized one: where SW_RESTORE just put it; its placement rectangle is in
                // workspace coordinates, off by the bar's height)
                let f = t(frame(w));
                if let Ok(mut m) = BEFORE.lock() {
                    let m = m.get_or_insert_default();
                    m.retain(|&h, _| unsafe { IsWindow(h as HWND) } != 0);
                    m.insert(w as isize, f);
                }
            }
            put(w, place_rect(p, work));
        }
        Action::NextMonitor(dir) => {
            let mut mons: Vec<HMONITOR> = Vec::new();
            EnumDisplayMonitors(null_mut(), null(), Some(collect_mon), &mut mons as *mut _ as LPARAM);
            let rects: Vec<RECT> = mons.iter().map(|&m| work_area(m).map_or(zeroed(), |(r, _)| r)).collect();
            let Some(cur) = mons.iter().position(|&m| m == mon) else { return };
            let Some(next) = next_monitor(&rects, cur, dir) else { return };
            let Some((_, a)) = work_area(mons[next]) else { return };
            // it keeps moving the same way: leaving to the left it lands on the right half of the monitor on the left
            let p = if dir == Dir::Left { Place::Right } else { Place::Left };
            put(w, place_rect(p, a));
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn r(left: i32, top: i32, right: i32, bottom: i32) -> RECT {
        RECT { left, top, right, bottom }
    }
    const A: RECT = RECT { left: 0, top: 48, right: 3840, bottom: 2160 };

    #[test]
    fn places_split_the_work_area() {
        assert_eq!(t(place_rect(Place::Left, A)), (0, 48, 1920, 2160));
        assert_eq!(t(place_rect(Place::Right, A)), (1920, 48, 3840, 2160));
        assert_eq!(t(place_rect(Place::TopRight, A)), (1920, 48, 3840, 1104));
        assert_eq!(t(place_rect(Place::BottomLeft, A)), (0, 1104, 1920, 2160));
    }

    #[test]
    fn classify_finds_the_snapped_place() {
        for p in [Place::Left, Place::Right, Place::TopLeft, Place::TopRight, Place::BottomLeft, Place::BottomRight] {
            let mut f = place_rect(p, A);
            f.left += 3; // an app that rounds its size a little
            assert_eq!(classify(f, A, 8), p);
        }
        assert_eq!(classify(r(100, 100, 900, 700), A, 8), Place::Free);
        assert_eq!(classify(A, A, 8), Place::Free); // the whole area is not a half
    }

    #[test]
    fn a_window_snapped_by_dragging_counts_as_snapped() {
        // snap_proc puts the full window rectangle on the half: the visible frame is 11 px (7 px border at 150 %) inside
        let wr = place_rect(Place::Right, A);
        let f = r(wr.left + 11, wr.top, wr.right - 11, wr.bottom - 11);
        assert_eq!(classify(f, A, 8), Place::Free);
        assert_eq!(classify_window(f, wr, A), Place::Right);
        assert_eq!(classify_window(r(100, 100, 900, 700), r(89, 100, 911, 711), A), Place::Free);
    }

    #[test]
    fn left_and_right_walk_halves_then_monitors() {
        assert_eq!(step(Place::Free, false, Dir::Left), Action::Snap(Place::Left));
        assert_eq!(step(Place::Free, true, Dir::Right), Action::Snap(Place::Right));
        assert_eq!(step(Place::Right, false, Dir::Left), Action::Restore);
        assert_eq!(step(Place::TopLeft, false, Dir::Right), Action::Restore);
        assert_eq!(step(Place::Left, false, Dir::Left), Action::NextMonitor(Dir::Left));
        assert_eq!(step(Place::BottomRight, false, Dir::Right), Action::NextMonitor(Dir::Right));
    }

    #[test]
    fn up_and_down_walk_quarters_maximize_and_minimize() {
        assert_eq!(step(Place::Left, false, Dir::Up), Action::Snap(Place::TopLeft));
        assert_eq!(step(Place::BottomRight, false, Dir::Up), Action::Snap(Place::Right));
        assert_eq!(step(Place::Free, false, Dir::Up), Action::Maximize);
        assert_eq!(step(Place::Free, true, Dir::Up), Action::None);
        assert_eq!(step(Place::Free, true, Dir::Down), Action::Unmaximize);
        assert_eq!(step(Place::Right, false, Dir::Down), Action::Snap(Place::BottomRight));
        assert_eq!(step(Place::TopLeft, false, Dir::Down), Action::Snap(Place::Left));
        assert_eq!(step(Place::BottomLeft, false, Dir::Down), Action::Minimize);
        assert_eq!(step(Place::Free, false, Dir::Down), Action::Minimize);
    }

    #[test]
    fn next_monitor_goes_that_way_and_wraps() {
        // a portrait monitor left of the main one and a third on the right
        let mons = [r(0, 0, 3840, 2160), r(-1440, -400, 0, 2160), r(3840, 0, 5760, 1080)];
        assert_eq!(next_monitor(&mons, 0, Dir::Left), Some(1));
        assert_eq!(next_monitor(&mons, 0, Dir::Right), Some(2));
        assert_eq!(next_monitor(&mons, 1, Dir::Left), Some(2)); // leftmost: wraps to the rightmost
        assert_eq!(next_monitor(&mons, 2, Dir::Right), Some(1));
        assert_eq!(next_monitor(&mons[..1], 0, Dir::Left), None);
    }

    /// Live: walks a window through every step and prints where it ended. WINSNAP_HWND = a scratch window of another app
    /// (decimal handle), else a scratch window of this test. Only ever a scratch window: the maximize, restore and
    /// minimize steps (ShowWindow) can activate it.
    /// cargo test -p topbar --release live_walk -- --ignored --nocapture
    #[test]
    #[ignore]
    fn live_walk() {
        unsafe {
            let old = SetThreadDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
            let ext = std::env::var("WINSNAP_HWND").ok().and_then(|v| v.parse::<isize>().ok());
            let w = match ext {
                Some(h) => h as HWND,
                None => {
                    let cls: Vec<u16> = "winsnap_test\0".encode_utf16().collect();
                    let wc = WNDCLASSW { lpfnWndProc: Some(DefWindowProcW), hInstance: GetModuleHandleW(null()), lpszClassName: cls.as_ptr(), ..zeroed() };
                    RegisterClassW(&wc);
                    let w = CreateWindowExW(0, cls.as_ptr(), cls.as_ptr(), WS_OVERLAPPEDWINDOW, 300, 300, 900, 600, null_mut(), null_mut(), wc.hInstance, null());
                    ShowWindow(w, SW_SHOWNOACTIVATE);
                    w
                }
            };
            assert!(IsWindow(w) != 0);
            let start = t(frame(w));
            let show = |what: &str| {
                let mon = MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST);
                let (_, a) = work_area(mon).unwrap();
                println!("{what:>22}: frame {:?} max {} min {} place {:?} work {:?}", t(frame(w)), IsZoomed(w), IsIconic(w), classify(frame(w), a, 8), t(a));
            };
            show("start");
            // WINSNAP_QUIET=1: only the SetWindowPos steps (no ShowWindow, so the window is never activated)
            let quiet = std::env::var("WINSNAP_QUIET").is_ok_and(|v| v == "1");
            let steps = [
                (Dir::Left, "Left: left half"), (Dir::Up, "Up: top-left"), (Dir::Down, "Down: left half"), (Dir::Down, "Down: bottom-left"),
                (Dir::Up, "Up: left half"), (Dir::Right, "Right: restored"), (Dir::Right, "Right: right half"), (Dir::Right, "Right: next monitor"),
                (Dir::Left, "Left: back, right half"), (Dir::Left, "Left: restored"), (Dir::Up, "Up: maximized"), (Dir::Up, "Up: stays"),
                (Dir::Left, "Left: left half"), (Dir::Right, "Right: restored"), (Dir::Up, "Up: maximized"), (Dir::Down, "Down: unmaximized"),
                (Dir::Down, "Down: minimized"),
            ];
            for &(d, what) in &steps[..if quiet { 10 } else { steps.len() }] {
                snap(w, d);
                std::thread::sleep(std::time::Duration::from_millis(400));
                show(what);
            }
            if !quiet {
                ShowWindow(w, SW_SHOWNOACTIVATE); // back from minimized for the end check
                std::thread::sleep(std::time::Duration::from_millis(400));
            }
            println!("start {start:?}, end {:?}", t(frame(w)));
            if ext.is_none() {
                DestroyWindow(w);
            }
            SetThreadDpiAwarenessContext(old);
        }
    }

    #[test]
    fn keys_and_message_ids_round_trip() {
        for d in [Dir::Left, Dir::Right, Dir::Up, Dir::Down] {
            assert_eq!(Dir::from_wp(d.wp()), Some(d));
        }
        assert_eq!(Dir::from_vk(VK_UP as u32), Some(Dir::Up));
        assert_eq!(Dir::from_vk(b'A' as u32), None);
    }
}
