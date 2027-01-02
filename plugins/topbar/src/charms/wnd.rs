//! The Charms bar and Clock Toast windows: creation, timers, and the public API the rest of topbar calls.
//!
//! The visible windows are plain `WS_POPUP` overlays; the hidden owner is a `WS_EX_TOOLWINDOW`, because visible
//! toolwindows hit the Windows 11 `WM_DPICHANGED` bug. Timers are `SetCoalescableTimer` so the corner poll
//! batches with other wake-ups instead of waking the thread on its own.

#![allow(unsafe_op_in_unsafe_fn)]

use super::*;
use std::sync::atomic::AtomicUsize;
use windows_sys::core::BOOL;
use windows_sys::Win32::UI::WindowsAndMessaging::HWND_NOTOPMOST;

const CHARMS_TIMER: usize = 4;
const TOAST_TIMER: usize = 5;

static HWND_BAR: AtomicIsize = AtomicIsize::new(0);
static HWND_TOAST: AtomicIsize = AtomicIsize::new(0);
static HWND_OWNER: AtomicIsize = AtomicIsize::new(0);
static MONITOR: Mutex<Option<(i32, i32, i32, i32)>> = Mutex::new(None);
static HOT: AtomicUsize = AtomicUsize::new(usize::MAX); // CharmAction under the pointer, usize::MAX = none
static GESTURE: Mutex<gesture::HotCornerState> = Mutex::new(gesture::HotCornerState::Idle);

/// The bar's height in px for the current monitor scale.
fn bar_h_px(monitor: (i32, i32, i32, i32), scale: f32) -> i32 {
    let (_, t, _, b) = monitor;
    (b - t).max((actions::BAR_W_DIP * 3) * scale.round() as i32)
}

/// A hidden owner window: the visible panes hang off it, so they keep the DPI path working.
unsafe fn ensure_owner() -> HWND {
    let existing = HWND_OWNER.load(Relaxed) as HWND;
    if !existing.is_null() {
        return existing;
    }
    let cls = "WinRustCharmsOwner\0".encode_utf16().collect::<Vec<u16>>();
    let wc = WNDCLASSW {
        lpfnWndProc: Some(owner_proc),
        lpszClassName: cls.as_ptr(),
        hInstance: GetModuleHandleW(null()),
        ..zeroed()
    };
    RegisterClassW(&wc);
    let h = CreateWindowExW(
        WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE,
        cls.as_ptr(), null(),
        WS_POPUP,
        0, 0, 0, 0,
        null_mut(), null_mut(), GetModuleHandleW(null()), null(),
    );
    HWND_OWNER.store(h as isize, Relaxed);
    h
}

unsafe extern "system" fn owner_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_DISPLAYCHANGE | WM_DPICHANGED => {
            if is_open() {
                let m = MONITOR.lock().map(|g| *g).unwrap_or(None);
                if let Some(m) = m {
                    place_bar(m);
                }
            }
            0
        }
        _ => DefWindowProcW(h, msg, wp, lp),
    }
}

/// Whether the Windows 8 Charms bar or clock toast may be shown or raised to `HWND_TOPMOST`.
pub(crate) fn should_raise_charms_topmost(fullscreen: bool, metro_full: bool) -> bool {
    !fullscreen && !metro_full
}

fn charms_allowed_now() -> bool {
    should_raise_charms_topmost(crate::FULLSCREEN.load(Relaxed), crate::fly::metro_fullscreen_open())
}

/// Creates (or moves) the Charms bar window on `monitor`.
unsafe fn place_bar(monitor: (i32, i32, i32, i32)) -> HWND {
    let scale = crate::startup::main_bar_scale();
    let w = (actions::BAR_W_DIP as f32 * scale).round() as i32;
    let h = bar_h_px(monitor, scale);
    let (_, t, r, _) = monitor;
    let owner = ensure_owner();
    let existing = HWND_BAR.load(Relaxed) as HWND;
    if existing.is_null() {
        let cls = "WinRustCharms\0".encode_utf16().collect::<Vec<u16>>();
        let wc = WNDCLASSW {
            lpfnWndProc: Some(bar_proc),
            lpszClassName: cls.as_ptr(),
            hInstance: GetModuleHandleW(null()),
            ..zeroed()
        };
        RegisterClassW(&wc);
        let bar = CreateWindowExW(
            WS_EX_TOPMOST | WS_EX_NOACTIVATE,
            cls.as_ptr(), null(),
            WS_POPUP,
            r - w, t, w, h,
            owner, null_mut(), GetModuleHandleW(null()), null(),
        );
        HWND_BAR.store(bar as isize, Relaxed);
        bar
    } else {
        let after = if charms_allowed_now() { HWND_TOPMOST } else { HWND_NOTOPMOST };
        SetWindowPos(existing, after, r - w, t, w, h, SWP_NOACTIVATE);
        existing
    }
}

unsafe extern "system" fn bar_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = zeroed();
            let hdc = BeginPaint(h, &mut ps);
            EndPaint(h, &ps);
            let _ = hdc;
            let scale = crate::startup::main_bar_scale();
            let hpx = client_height(h);
            let hot = hot_action();
            paint::paint_charms(h, &ps, hpx, scale, hot);
            0
        }
        WM_MOUSEMOVE => {
            let (x, y) = ((lp & 0xFFFF) as i16 as i32, (lp >> 16 & 0xFFFF) as i16 as i32);
            let scale = crate::startup::main_bar_scale();
            let hpx = client_height(h);
            let new = actions::charm_at(hpx, scale, x, y);
            let old = hot_action();
            if new != old {
                set_hot(new);
                InvalidateRect(h, null(), 0);
            }
            0
        }
        WM_MOUSELEAVE => {
            if hot_action().is_some() {
                set_hot(None);
                InvalidateRect(h, null(), 0);
            }
            0
        }
        WM_LBUTTONUP => {
            let (x, y) = ((lp & 0xFFFF) as i16 as i32, (lp >> 16 & 0xFFFF) as i16 as i32);
            let scale = crate::startup::main_bar_scale();
            let hpx = client_height(h);
            if let Some(a) = actions::charm_at(hpx, scale, x, y) {
                run(a);
                hide();
            }
            0
        }
        WM_TIMER if wp == CHARMS_TIMER => {
            KillTimer(h, CHARMS_TIMER);
            on_hot_corner_timer();
            0
        }
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        _ => DefWindowProcW(h, msg, wp, lp),
    }
}

unsafe extern "system" fn toast_proc(h: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    match msg {
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = zeroed();
            let _ = BeginPaint(h, &mut ps);
            let mut t: SYSTEMTIME = zeroed();
            GetLocalTime(&mut t);
            paint::paint_toast(h, &ps, &t);
            EndPaint(h, &ps);
            0
        }
        WM_TIMER if wp == TOAST_TIMER => {
            KillTimer(h, TOAST_TIMER);
            hide_toast();
            0
        }
        WM_MOUSEACTIVATE => MA_NOACTIVATE as LRESULT,
        _ => DefWindowProcW(h, msg, wp, lp),
    }
}

fn client_height(h: HWND) -> i32 {
    unsafe {
        let mut r: RECT = zeroed();
        GetClientRect(h, &mut r);
        r.bottom
    }
}

fn hot_action() -> Option<CharmAction> {
    let v = HOT.load(Relaxed);
    (v != usize::MAX).then(|| CHARMS[v])
}

fn set_hot(a: Option<CharmAction>) {
    HOT.store(a.map_or(usize::MAX, |a| a as usize), Relaxed);
}

/// Runs one charm's action with the rest of topbar's own paths.
fn run(a: CharmAction) {
    unsafe {
        match a {
            CharmAction::Search => {
                let bar = crate::BAR.load(Relaxed) as HWND;
                if !bar.is_null() {
                    PostMessageW(bar, crate::bar::state::WIN_START, 0, 0);
                }
            }
            CharmAction::Share => {
                let bar = crate::BAR.load(Relaxed) as HWND;
                if !bar.is_null() {
                    PostMessageW(bar, crate::bar::state::WIN_V, 0, 0);
                }
            }
            CharmAction::Start => {
                let bar = crate::BAR.load(Relaxed) as HWND;
                if !bar.is_null() {
                    PostMessageW(bar, crate::bar::state::WIN_START, 0, 0);
                }
            }
            CharmAction::Devices => {
                let bar = crate::BAR.load(Relaxed) as HWND;
                if !bar.is_null() {
                    PostMessageW(bar, crate::bar::state::WIN_PANEL, b'N' as usize, 0);
                }
            }
            CharmAction::Settings => { crate::shared::spawn(|| { winrust_common::settings::open_shortcut("ms-settings:"); }); }
        }
    }
}

/// One poll tick of the hot corners: reads the world, feeds the state machine, opens what it asks for.
pub fn on_hot_corner_timer() {
    unsafe {
        let s = sample();
        let (next, g) = gesture::step(GESTURE.lock().map(|g| *g).unwrap_or(gesture::HotCornerState::Idle), &s);
        if let Ok(mut g0) = GESTURE.lock() {
            *g0 = next;
        }
        if g.open_charms {
            show();
        } else if g.open_start_preview {
            show_toast();
        }
        if next != gesture::HotCornerState::Idle || s.corner().is_some() {
            arm_poll();
        }
    }
}

/// The world as one `CornerSample` for the state machine.
unsafe fn sample() -> gesture::CornerSample {
    let mut p: POINT = zeroed();
    GetCursorPos(&mut p);
    let mon = monitor_of_point(p.x, p.y);
    let (l, t, r, b) = mon;
    gesture::CornerSample {
        x: p.x,
        y: p.y,
        monitor_rect: (l, t, r, b),
        has_right_neighbor: neighbor(r, true),
        has_left_neighbor: neighbor(l, false),
        lbutton_down: GetAsyncKeyState(1) < 0,
        fullscreen_busy: crate::fullscreen::fullscreen_now(HWND_BAR.load(Relaxed) as HWND),
        remote_or_locked: remote_or_locked(),
        idle_ms: idle_ms(),
        now_ms: GetTickCount64(),
        scale: crate::startup::main_bar_scale(),
    }
}

/// The monitor (left, top, right, bottom) whose rect contains the point, or the primary's.
fn monitor_of_point(x: i32, y: i32) -> (i32, i32, i32, i32) {
    unsafe {
        let pt = POINT { x, y };
        let hmon = MonitorFromPoint(pt, MONITOR_DEFAULTTOPRIMARY);
        let mut mi: MONITORINFO = zeroed();
        mi.cbSize = size_of::<MONITORINFO>() as u32;
        if GetMonitorInfoW(hmon, &mut mi) != 0 {
            let r = mi.rcMonitor;
            (r.left, r.top, r.right, r.bottom)
        } else {
            (0, 0, 0, 0)
        }
    }
}

/// Whether any monitor's right (or left) edge lies at `edge` besides the pointer's own monitor:
/// monitors on both sides of a shared edge make the corner zones ambiguous, so they never fire.
fn neighbor(edge: i32, right: bool) -> bool {
    unsafe {
        let mut data: Vec<(i32, i32)> = Vec::new(); // (edge_x, left_or_right)
        EnumDisplayMonitors(
            null_mut(),
            null(),
            Some(enum_cb),
            &mut data as *mut _ as LPARAM,
        );
        data.iter().any(|&(x, side)| x == edge && side == if right { 0 } else { 1 })
    }
}

unsafe extern "system" fn enum_cb(_: HDC, _: HDC, rect: *mut RECT, lp: LPARAM) -> BOOL {
    let data = &mut *(lp as *mut Vec<(i32, i32)>);
    let r = &*rect;
    data.push((r.left, 0));
    data.push((r.right, 1));
    1
}

fn remote_or_locked() -> bool {
    unsafe {
        // WTSQuerySessionInformationW needs the WTS API; the remote flag alone covers the common case
        // (a remote desktop session). The lock screen is covered by the idle rule instead.
        GetSystemMetrics(SM_REMOTESESSION) != 0
    }
}

fn idle_ms() -> u64 {
    unsafe {
        let mut li: LASTINPUTINFO = zeroed();
        li.cbSize = size_of::<LASTINPUTINFO>() as u32;
        if GetLastInputInfo(&mut li) != 0 {
            GetTickCount64().saturating_sub(li.dwTime as u64)
        } else {
            0
        }
    }
}

/// Arms the adaptive poll: active steps at 16 ms, idle steps at 60 ms, both coalesced.
pub fn arm_poll() {
    unsafe {
        let h = HWND_BAR.load(Relaxed) as HWND;
        let target = if h.is_null() { HWND_OWNER.load(Relaxed) as HWND } else { h };
        if target.is_null() {
            return;
        }
        let active = GESTURE.lock().map(|g| *g != gesture::HotCornerState::Idle).unwrap_or(false);
        let (ms, tol) = if active { (gesture::ACTIVE_POLL_MS, 8) } else { (gesture::IDLE_POLL_MS, gesture::IDLE_TOLERANCE_MS) };
        SetCoalescableTimer(target, CHARMS_TIMER, ms, None, tol);
    }
}

// ---- public API ----

/// Opens the Charms bar on the remembered monitor (or the one under the pointer).
pub fn show() {
    if !charms_allowed_now() {
        hide();
        return;
    }
    unsafe {
        let mut p: POINT = zeroed();
        GetCursorPos(&mut p);
        let mon = monitor_of_point(p.x, p.y);
        if let Ok(mut m) = MONITOR.lock() {
            *m = Some(mon);
        }
        let bar = place_bar(mon);
        ShowWindow(bar, SW_SHOWNOACTIVATE);
        arm_poll();
    }
}

/// Hides the Charms bar.
pub fn hide() {
    unsafe {
        let bar = HWND_BAR.load(Relaxed) as HWND;
        if !bar.is_null() {
            SetWindowPos(bar, HWND_NOTOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            ShowWindow(bar, SW_HIDE);
        }
        set_hot(None);
        if let Ok(mut g) = GESTURE.lock() {
            *g = gesture::HotCornerState::Idle;
        }
    }
}

/// Opens the bar, or closes it when it is already open.
pub fn toggle() {
    if is_open() {
        hide();
    } else {
        show();
    }
}

pub fn is_open() -> bool {
    unsafe {
        let bar = HWND_BAR.load(Relaxed) as HWND;
        !bar.is_null() && IsWindowVisible(bar) != 0
    }
}

/// Shows the clock toast in the bottom-left corner for a few seconds.
pub fn show_toast() {
    if !charms_allowed_now() {
        hide_toast();
        return;
    }
    unsafe {
        let mut p: POINT = zeroed();
        GetCursorPos(&mut p);
        let mon = monitor_of_point(p.x, p.y);
        let scale = crate::startup::main_bar_scale();
        let (l, t, r, b) = clock_toast::toast_rect(mon, scale);
        let owner = ensure_owner();
        let existing = HWND_TOAST.load(Relaxed) as HWND;
        let toast = if existing.is_null() {
            let cls = "WinRustClockToast\0".encode_utf16().collect::<Vec<u16>>();
            let wc = WNDCLASSW { lpfnWndProc: Some(toast_proc), lpszClassName: cls.as_ptr(), hInstance: GetModuleHandleW(null()), ..zeroed() };
            RegisterClassW(&wc);
            let w = CreateWindowExW(WS_EX_TOPMOST | WS_EX_NOACTIVATE, cls.as_ptr(), null(), WS_POPUP, l, t, r - l, b - t, owner, null_mut(), GetModuleHandleW(null()), null());
            HWND_TOAST.store(w as isize, Relaxed);
            w
        } else {
            let after = if charms_allowed_now() { HWND_TOPMOST } else { HWND_NOTOPMOST };
            SetWindowPos(existing, after, l, t, r - l, b - t, SWP_NOACTIVATE);
            existing
        };
        ShowWindow(toast, SW_SHOWNOACTIVATE);
        SetCoalescableTimer(toast, TOAST_TIMER, 4000, None, 500);
    }
}

fn hide_toast() {
    unsafe {
        let t = HWND_TOAST.load(Relaxed) as HWND;
        if !t.is_null() {
            SetWindowPos(t, HWND_NOTOPMOST, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
            ShowWindow(t, SW_HIDE);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::should_raise_charms_topmost;

    #[test]
    fn should_raise_charms_topmost_respects_fullscreen_and_metro_full() {
        assert!(should_raise_charms_topmost(false, false));
        assert!(!should_raise_charms_topmost(true, false));
        assert!(!should_raise_charms_topmost(false, true));
        assert!(!should_raise_charms_topmost(true, true));
    }
}
