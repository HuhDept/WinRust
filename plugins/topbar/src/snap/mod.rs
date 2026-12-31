//! topbar: snapping, sticking and tiling windows.
//! (split out of main.rs; shares its items through `super::*`).

use super::*;

pub(super) static STICK: std::sync::atomic::AtomicU8 = std::sync::atomic::AtomicU8::new(0xFF); // 0 off, 1 on, 0xFF not read yet
thread_local! {
    pub(super) static DRAG_SIZE: Cell<(i32, i32)> = const { Cell::new((0, 0)) };
}

/// A window dropped with the pointer on the screen edge snaps (Windows 11 style): left / right half on landscape monitors
/// (top / bottom half on portrait monitors), top edge = maximized; on a side edge shared with another monitor the pointer
/// has to rest first. Only resizable windows; without Explorer nothing else does this. While the window is dragged,
/// snapview shows where it will land (the same rule, snapview::edge_target).
pub(super) unsafe extern "system" fn snap_proc(_: windows_sys::Win32::UI::Accessibility::HWINEVENTHOOK, ev: u32, w: HWND, id: i32, _: i32, _: u32, _: u32) {
    if id != 0 || w.is_null() {
        return;
    }
    drag_watch(ev == 0x000A);
    let _aware = tiler::Aware::new(); // real pixels on every monitor, for the whole of the drag's handling
    if ev == 0x000A {
        unsnap::taken(w);
        // the drag starts: its size, so that the end can tell a move (magnet) from a resize (left alone)
        let r = frame(w);
        DRAG_SIZE.set((r.right - r.left, r.bottom - r.top));
        tiler::grabbed(w);
        snapview::start(w);
        return;
    }
    snapview::stop(); // the preview goes before the snap
    tiler::released();
    if tiler::owns(w) && IsZoomed(w) == 0 {
        let r = frame(w);
        tiler::dropped(w, DRAG_SIZE.get() == (r.right - r.left, r.bottom - r.top));
        return;
    }
    if IsWindowVisible(w) == 0 || IsZoomed(w) != 0 {
        return;
    }
    let r = frame(w);
    let moved = DRAG_SIZE.get() == (r.right - r.left, r.bottom - r.top);
    // resizable, pointer on an edge
    match snapview::edge_target(w) {
        Some((snapview::Edge::Max, to)) => {
            // Windows maximizes on the monitor that holds most of the window: the preview showed the pointer's
            if MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST) != MonitorFromRect(&to, MONITOR_DEFAULTTONEAREST) {
                SetWindowPos(w, null_mut(), to.left, to.top, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
            }
            ShowWindow(w, SW_MAXIMIZE);
        }
        Some((_, to)) => {
            arrow::remember_drag(w);
            unsnap::remember(w, to);
            tiler::put(w, [to.left, to.top, to.right, to.bottom]); // the frame you see fills the half, no gaps
        }
        None if moved && tiler::adopt(w) => {}
        None if moved && unsnap::restore(w) => {}
        None if moved && stick() => magnet_window(w, r),
        None => {}
    }
    snapview::refresh_later();
}

pub(super) fn stick_file() -> PathBuf {
    appdata_file("topbar-stick.txt")
}

pub(crate) fn stick() -> bool {
    if STICK.load(Relaxed) == 0xFF {
        STICK.store(std::fs::read_to_string(stick_file()).is_ok_and(|s| s.trim() == "1") as u8, Relaxed);
    }
    STICK.load(Relaxed) == 1
}

pub(crate) fn reload_stick() { STICK.store(0xFF, Relaxed); }

pub(crate) fn set_stick(on: bool) {
    STICK.store(on as u8, Relaxed);
    let _ = winrust_common::user_fs::write(stick_file(), if on { "1" } else { "0" });
}

/// The window's visible frame (without the invisible resize borders Windows 10/11 add around it).
pub(super) unsafe fn frame(w: HWND) -> RECT {
    let mut r: RECT = zeroed();
    if DwmGetWindowAttribute(w, 9, &mut r as *mut _ as *mut _, size_of::<RECT>() as u32) != 0 {
        GetWindowRect(w, &mut r); // DWMWA_EXTENDED_FRAME_BOUNDS failed
    }
    r
}

/// How far to move `r` so that its nearest edge within `d` px lands on one of the edges (0 when none is that close).
/// `xs`/`ys`: the vertical / horizontal lines it may stick to.
pub(super) fn magnet(r: RECT, xs: &[i32], ys: &[i32], d: i32) -> (i32, i32) {
    let best = |a: i32, b: i32, es: &[i32]| es.iter().flat_map(|&e| [e - a, e - b]).filter(|v| v.abs() <= d).min_by_key(|v| v.abs()).unwrap_or(0);
    (best(r.left, r.right, xs), best(r.top, r.bottom, ys))
}

pub(super) unsafe fn magnet_window(w: HWND, r: RECT) {
    let mut mi: MONITORINFO = zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    if GetMonitorInfoW(MonitorFromWindow(w, MONITOR_DEFAULTTONEAREST), &mut mi) == 0 {
        return;
    }
    let a = mi.rcWork;
    let (mut xs, mut ys) = (vec![a.left, a.right], vec![a.top, a.bottom]);
    // the other windows' edges: only those beside this one (overlapping along the other axis), so a far window does not pull
    let mut v: Vec<HWND> = Vec::new();
    EnumWindows(Some(collect), &mut v as *mut _ as LPARAM);
    for o in v.into_iter().filter(|&o| o != w && IsIconic(o) == 0 && IsZoomed(o) == 0) {
        let f = frame(o);
        if f.top < r.bottom && f.bottom > r.top {
            xs.extend([f.left, f.right]);
        }
        if f.left < r.right && f.right > r.left {
            ys.extend([f.top, f.bottom]);
        }
    }
    let (dx, dy) = magnet(r, &xs, &ys, sc(24));
    if (dx, dy) != (0, 0) {
        let mut wr: RECT = zeroed();
        GetWindowRect(w, &mut wr);
        tiler::glide(w, [wr.left + dx, wr.top + dy, wr.right + dx, wr.bottom + dy]);
    }
}

/// The same target used by Shift-click, including a pin's arguments and unpinned app groups.
fn numbered_instance(n: usize) -> Option<DragButton> {
    if n >= 10 { return None; }
    buttons::button_key((n + 1) as i32)
}

/// Win+1..9,0 switches to an app button (or opens an idle pin), with Shift requesting a new instance.
pub(super) unsafe fn win_num(n: usize, new_instance: bool) {
    if n >= 10 { return; }
    if new_instance {
        if let Some(button) = numbered_instance(n) { launch_instance(button); }
        return;
    }
    let Some((wins, pin)) = BTNS.with_borrow(|b| b.get(n + 1).map(|b| (b.wins.clone(), b.pin))) else { return };
    if wins.is_empty() {
        if let Some(l) = pin.and_then(|p| PINS.with_borrow(|p2| p2.get(p).map(|x| x.lnk.clone()))) {
            open(&l);
        }
        return;
    }
    let fg = GetForegroundWindow();
    let Some(w) = buttons::next_in_group(&wins, fg) else { return };
    if wins.len() == 1 && w == fg {
        minimize(w);
    } else {
        bring(w);
    }
}

#[test]
fn numbered_new_instance_uses_the_same_target_as_shift_click() {
    let btn = |pin, wins| Btn { pin, wins, icon: null_mut(), mon: 0, title: String::new() };
    PINS.set(vec![Pin { lnk: wide("fixture.lnk"), target: String::new(), args: String::new(),
        aumid: String::new(), icon: null_mut(), file_manager: false }]);
    let mut entries = vec![btn(None, vec![99usize as HWND]), btn(Some(0), vec![1usize as HWND, 2usize as HWND])];
    entries.extend((2..=10).map(|n| btn(None, vec![n as HWND])));
    BTNS.set(entries);
    assert!(matches!(numbered_instance(0), Some(DragButton::Pin(p)) if p == wide("fixture.lnk")));
    assert!(matches!(numbered_instance(9), Some(DragButton::Window(10))));
    assert!(numbered_instance(10).is_none());
    assert!(numbered_instance(usize::MAX).is_none());
    BTNS.with_borrow_mut(|b| { b[1].wins.clear(); b.truncate(2); });
    assert!(matches!(numbered_instance(0), Some(DragButton::Pin(_))), "idle pin");
    assert!(numbered_instance(1).is_none(), "absent button");
    BTNS.set(Vec::new());
    PINS.set(Vec::new());
}

thread_local! {
    static BEFORE_TILE: RefCell<Vec<(HWND, u32, WINDOWPLACEMENT)>> = const { RefCell::new(Vec::new()) };
}

unsafe fn restore_tiling() -> bool {
    let mut restored = false;
    for (hw, pid, placement) in BEFORE_TILE.take() {
        let mut current = 0;
        if GetWindowThreadProcessId(hw, &mut current) != 0 && current == pid {
            restored |= SetWindowPlacement(hw, &placement) != 0;
        }
    }
    restored
}

/// A second invocation restores the normal rectangle and the show state from before tiling.
pub(super) unsafe fn tile_windows() {
    if restore_tiling() { return; }
    let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..zeroed() };
    if GetMonitorInfoW(crate::barmon::hmon(), &mut mi) == 0 { return; }
    let saved: Vec<_> = BTNS.with_borrow(|buttons| buttons.iter().flat_map(|b| &b.wins).filter_map(|&hw| {
        let mut pid = 0;
        let mut place = WINDOWPLACEMENT { length: size_of::<WINDOWPLACEMENT>() as u32, ..zeroed() };
        (IsIconic(hw) == 0 && IsHungAppWindow(hw) == 0 && GetWindowThreadProcessId(hw, &mut pid) != 0 && GetWindowPlacement(hw, &mut place) != 0)
            .then_some((hw, pid, place))
    }).collect());
    if saved.is_empty() { return; }
    let wins: Vec<_> = saved.iter().map(|v| v.0).collect();
    BEFORE_TILE.set(saved);
    for &hw in &wins {
        if IsZoomed(hw) != 0 { ShowWindow(hw, SW_RESTORE); }
    }
    if TileWindows(null_mut(), MDITILE_VERTICAL, &mi.rcWork, wins.len() as u32, wins.as_ptr()) == 0 {
        restore_tiling();
    }
}

/// The end of what was typed (the pill is narrow), with a caret.
pub(super) fn pill_text(q: &str) -> String {
    let skip = q.chars().count().saturating_sub(16);
    format!("{}|", q.chars().skip(skip).collect::<String>())
}

// ---------- Win+arrow keys, Win+M, Win+Shift+M, Win+Home without Explorer (Explorer's shell does these itself) ----------

thread_local! {
    static BEFORE_SNAP: RefCell<Vec<(HWND, RECT)>> = const { RefCell::new(Vec::new()) }; // a window's rectangle before Win+arrow snapped or maximized it
    static MINIMIZED_ALL: RefCell<Vec<HWND>> = const { RefCell::new(Vec::new()) }; // what Win+M minimized, front first (Win+Shift+M)
    static MINIMIZED_OTHERS: RefCell<Vec<HWND>> = const { RefCell::new(Vec::new()) }; // what Win+Home minimized (its second press)
}


mod arrow;

pub(crate) use arrow::{win_arrow, min_windows};
