//! Tray overflow flyout window procedure.

use super::*;
use super::overflow::*;
use super::vol_osd::hint_font;

pub(crate) unsafe fn tray_flyout_on_primary() -> bool {
    let w = TRAYFLY.get();
    !w.is_null() && IsWindowVisible(w) != 0 && FLY_OVER.get().0.is_null()
}

pub(crate) unsafe fn tray_flyout_on_bar(bar: HWND) -> bool {
    let w = TRAYFLY.get();
    !bar.is_null() && !w.is_null() && IsWindowVisible(w) != 0 && FLY_OVER.get().0 == bar
}

const TRAY_MENU_GRACE_MS: u64 = 700;

thread_local! {
    static FLY_RPRESS: Cell<Option<(HWND, u32, [u8; 16])>> = const { Cell::new(None) }; // overflow icon awaiting WM_RBUTTONUP
}

unsafe fn cancel_fly_rpress(hwnd: HWND) {
    if FLY_RPRESS.take().is_some() && GetCapture() == hwnd {
        ReleaseCapture();
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct TrayMenuState {
    owner: u32,
    until: u64,
}

fn tray_menu_grace(pid: u32, now: u64) -> TrayMenuState {
    if pid == 0 { TrayMenuState { owner: 0, until: 0 } } else { TrayMenuState { owner: pid, until: now.saturating_add(TRAY_MENU_GRACE_MS) } }
}

/// Updates tray-menu ownership when a window takes foreground. Keeps `until` intact when `owner`
/// itself takes focus (e.g. Qt's hidden message window before a helper menu appears, #5127) and when
/// our own chrome activates, so the #1001 helper grace window is not consumed early.
fn advance_tray_menu_fg(state: TrayMenuState, pid: u32, is_flyout: bool, is_own_chrome: bool, now: u64) -> (TrayMenuState, bool, bool) {
    let same_owner = pid != 0 && pid == state.owner;
    if is_flyout || is_own_chrome || pid == 0 {
        return (state, false, same_owner);
    }
    if same_owner {
        return (state, false, true);
    }
    if now < state.until {
        return (TrayMenuState { owner: pid, until: 0 }, true, false);
    }
    (state, false, false)
}

pub(crate) fn note_tray_menu(pid: u32) {
    let st = tray_menu_grace(pid, unsafe { now_ms() });
    TRAY_MENU_OWNER.set(st.owner);
    TRAY_MENU_UNTIL.set(st.until);
}

pub(crate) fn clear_tray_menu() {
    TRAY_MENU_OWNER.set(0);
    TRAY_MENU_UNTIL.set(0);
}

#[cfg(test)]
pub(crate) fn tray_menu_state() -> (u32, u64) {
    (TRAY_MENU_OWNER.get(), TRAY_MENU_UNTIL.get())
}

pub(super) unsafe fn hide_tray_flyout(window: HWND) {
    let prev_bar = FLY_OVER.replace((null_mut(), 0)).0;
    cancel_fly_press(window);
    cancel_fly_rpress(window);
    tray::hover::leave(window);
    FHOT.set(-1);
    clear_tray_menu();
    KillTimer(window, 1);
    ShowWindow(window, SW_HIDE);
    if prev_bar.is_null() { crate::fullscreen::keep_bar_awake(); } else { crate::second::keep_bar_awake(prev_bar); }
    let bar = BAR.load(Relaxed) as HWND;
    if !bar.is_null() {
        InvalidateRect(bar, null(), 0); // the bar's chevron turns with it
        second::invalidate();
    }
}

unsafe fn is_hidden_explorer_taskbar(w: HWND) -> bool {
    if IsWindowVisible(w) != 0 { return false; }
    let mut cls = [0u16; 32];
    let n = GetClassNameW(w, cls.as_mut_ptr(), cls.len() as i32).max(0) as usize;
    matches!(String::from_utf16_lossy(&cls[..n]).as_str(), "Shell_TrayWnd" | "Shell_SecondaryTrayWnd")
}

pub(crate) unsafe fn tray_foreground_changed(window: HWND, pid: u32) {
    let flyout = TRAYFLY.get();
    if window.is_null() || IsWindowVisible(flyout) == 0 { return; }
    let own_chrome = window == BAR.load(Relaxed) as HWND || second::is_bar(window) || window == HOST.get() || window == TIPWND.get() || window == thumbs::PVWND.get();
    let is_flyout = window == flyout;
    let hidden_explorer = !is_flyout && !own_chrome && is_hidden_explorer_taskbar(window);
    let cur = TrayMenuState { owner: TRAY_MENU_OWNER.get(), until: TRAY_MENU_UNTIL.get() };
    // some apps show their tray menu from a helper process, not the one that owns the icon (#1001)
    let (next, grace, same_owner) = advance_tray_menu_fg(cur, pid, is_flyout, own_chrome || hidden_explorer, now_ms());
    TRAY_MENU_OWNER.set(next.owner);
    TRAY_MENU_UNTIL.set(next.until);
    if grace {
        return;
    }
    let same_owner = same_owner || (pid != 0 && tray::hover::active_pid(flyout) == Some(pid));
    if fullscreen::should_dismiss_tray_flyout(true, is_flyout, own_chrome, hidden_explorer, grace, same_owner) {
        hide_tray_flyout(flyout);
    }
}

pub(crate) unsafe extern "system" fn fly_proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    if msg == winrust_common::fg::WM_FORCE {
        winrust_common::fg::take_foreground(hwnd);
        return 0;
    }
    if matches!(msg, WM_DISPLAYCHANGE | WM_DPICHANGED | WM_SETTINGCHANGE) && IsWindowVisible(hwnd) != 0 {
        fly_refresh();
    }
    match msg {
        WM_PAINT => {
            let mut ps: PAINTSTRUCT = zeroed();
            let wdc = BeginPaint(hwnd, &mut ps);
            let mut r: RECT = zeroed();
            GetClientRect(hwnd, &mut r);
            // drawn off screen first: painting every animation frame straight to the window flickered (#199)
            let (dc, bmp) = (CreateCompatibleDC(wdc), CreateCompatibleBitmap(wdc, r.right, r.bottom));
            let screen_bmp = SelectObject(dc, bmp);
            fill(dc, r, pal().line, fly_px(12));
            let inner = RECT { left: 1, top: 1, right: r.right - 1, bottom: r.bottom - 1 };
            fill(dc, inner, pal().bg, fly_px(12));
            crate::paint::atmosphere::paper(dc, inner, fly_px(12));
            let over = over_idx();
            let cols = fly_cols(over.len());
            let f = hint_font(fly_px(12));
            let of = SelectObject(dc, f);
            SetBkMode(dc, TRANSPARENT as i32);
            let tip = fly_hint(over.is_empty());
            TAPPS.with_borrow(|t| {
                for (n, &ix) in over.iter().enumerate() {
                    let ti = &t[ix];
                    let (x, y) = (fly_px(8) + (n % cols) as i32 * fly_px(FCELL), fly_px(8) + (n / cols) as i32 * fly_px(FCELL));
                    if FHOT.get() == n as i32 {
                        fill(dc, RECT { left: x, top: y, right: x + fly_px(FCELL), bottom: y + fly_px(FCELL) }, tray::hover::color(), fly_px(6));
                    }
                    if !ti.icon.is_null() {
                        // 16 logical px, the small-icon size apps make theirs for: any other size gets resampled and blurs
                        let r = tray::overflow_icon_bounds(n, cols);
                        let size = r.right - r.left;
                        icon_contrast::draw_tray(dc, r.left, r.top, ti.icon, size);
                        tray_attention(dc, ix, r.left, r.top, size);
                    }
                }
            });
            // the same footer band fly_size measured the hint wrapped into: below the icon grid (plus its pad gap), above the bottom pad (#677)
            let tr = if over.is_empty() {
                RECT { left: fly_px(10), top: fly_px(4), right: r.right - fly_px(10), bottom: r.bottom - fly_px(4) }
            } else {
                RECT { left: fly_px(10), top: fly_px(8) + over.len().div_ceil(cols) as i32 * fly_px(FCELL) + fly_px(8), right: r.right - fly_px(10), bottom: r.bottom - fly_px(4) }
            };
            if !tip.is_empty() { winrust_common::dwrite::draw_text(dc, tip, tr, pal().dim, DT_LEFT | DT_NOPREFIX | DT_WORDBREAK); }
            SelectObject(dc, of);
            DeleteObject(f);
            BitBlt(wdc, 0, 0, r.right, r.bottom, dc, 0, 0, SRCCOPY);
            SelectObject(dc, screen_bmp);
            DeleteObject(bmp);
            DeleteDC(dc);
            EndPaint(hwnd, &ps);
            0
        }
        WM_ERASEBKGND => 1,
        WM_MOUSEMOVE => {
            let n = fly_cell_at(lp, over_idx().len());
            let dragging = if let Some(mut press) = FLY_PRESS.get() {
                press.dragged = press.moved(lp);
                FLY_PRESS.set(Some(press));
                true
            } else if FLY_RPRESS.get().is_some() {
                true
            } else {
                let mut tme = TRACKMOUSEEVENT { cbSize: size_of::<TRACKMOUSEEVENT>() as u32, dwFlags: TME_LEAVE, hwndTrack: hwnd, dwHoverTime: 0 };
                TrackMouseEvent(&mut tme);
                false
            };
            if FHOT.replace(n) != n {
                tray::hover::leave(hwnd);
                if n >= 0 && !dragging {
                    let icons = over_idx();
                    let cell = tray::overflow_icon_bounds(n as usize, icons.len().min(6));
                    tray::hover::start(hwnd, icons.get(n as usize).copied(), NONE, cell);
                }
                InvalidateRect(hwnd, null(), 0);
            } else if !dragging { tray::hover::moved(hwnd); }
            0
        }
        WM_MOUSELEAVE => {
            tray::hover::leave(hwnd);
            FHOT.set(-1);
            InvalidateRect(hwnd, null(), 0);
            0
        }
        WM_CAPTURECHANGED | WM_CANCELMODE => { cancel_fly_press(hwnd); cancel_fly_rpress(hwnd); 0 }
        WM_LBUTTONUP => {
            if let Some(press) = FLY_PRESS.take() { release_fly_press(hwnd, lp, press); }
            0
        }
        WM_RBUTTONUP => {
            if let Some(pressed) = FLY_RPRESS.take() {
                if GetCapture() == hwnd { ReleaseCapture(); }
                let hidden = over_idx();
                if let Some(&i) = hidden.get(fly_cell_at(lp, hidden.len()) as usize) {
                    let (owner, cb, ver) = TAPPS.with_borrow(|icons| {
                        let t = &icons[i]; ((t.hwnd, t.uid, t.guid), t.cb, t.ver)
                    });
                    if owner == pressed {
                        tray_click((owner.0, owner.1, cb, ver), false);
                    }
                }
            }
            0
        }
        WM_LBUTTONDOWN | WM_RBUTTONDOWN | WM_MBUTTONDOWN => {
            tray::hover::leave(hwnd);
            cancel_fly_press(hwnd);
            cancel_fly_rpress(hwnd);
            let hidden = over_idx();
            let cell = hidden.get(fly_cell_at(lp, hidden.len()) as usize).copied();
            if cell.is_none() && msg == WM_RBUTTONDOWN {
                hide_tray_flyout(hwnd);
                choose_shown();
                return 0;
            }
            if let Some(i) = cell {
                let (owner, key) = TAPPS.with_borrow(|icons| {
                    let t = &icons[i]; ((t.hwnd, t.uid, t.guid), t.key.clone())
                });
                // middle-click, or Ctrl+left for touchpads without a middle button
                if msg == WM_MBUTTONDOWN || (msg == WM_LBUTTONDOWN && GetAsyncKeyState(VK_CONTROL as i32) < 0) {
                    toggle_shown(&key);
                    fly_refresh();
                } else if msg == WM_LBUTTONDOWN {
                    clear_tray_menu();
                    SetCapture(hwnd);
                    FLY_PRESS.set(Some(FlyPress { owner, origin: lp, dragged: false }));
                } else {
                    // Defer tray_click until WM_RBUTTONUP so the physical right button is released first (#5127).
                    SetCapture(hwnd);
                    FLY_RPRESS.set(Some(owner));
                }
            }
            0
        }
        WM_KEYDOWN if wp == VK_ESCAPE as usize => {
            hide_tray_flyout(hwnd);
            0
        }
        WM_TIMER => {
            let (_, x, y) = TF_ANIM.get();
            let e = tf_progress(0);
            SetLayeredWindowAttributes(hwnd, 0, crate::paint::atmosphere::fade(e), LWA_ALPHA);
            SetWindowPos(hwnd, null_mut(), x, y + tf_slide(e), 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
            InvalidateRect(hwnd, null(), 0);
            if e >= 1.0 {
                KillTimer(hwnd, 1);
            } else {
                winrust_common::frames::next(hwnd, 1);
            }
            0
        }
        _ => DefWindowProcW(hwnd, msg, wp, lp),
    }
}

#[cfg(test)]
mod tests {
    use super::{TRAY_MENU_GRACE_MS, TrayMenuState, advance_tray_menu_fg, tray_menu_grace};

    #[test]
    fn tray_menu_grace_sets_window_for_live_pid_and_clears_for_zero() {
        assert_eq!(tray_menu_grace(0, 1_000), TrayMenuState { owner: 0, until: 0 });
        assert_eq!(tray_menu_grace(42, 1_000), TrayMenuState { owner: 42, until: 1_000 + TRAY_MENU_GRACE_MS });
        assert_eq!(tray_menu_grace(42, u64::MAX - 5), TrayMenuState { owner: 42, until: u64::MAX });
    }

    #[test]
    fn owner_and_own_chrome_preserve_helper_grace_while_helper_adopts_it() {
        let initial = tray_menu_grace(100, 1_000);
        // Hidden tray owner taking foreground keeps the grace deadline intact for a helper menu (#1001, #5127).
        assert_eq!(advance_tray_menu_fg(initial, 100, false, false, 1_020), (initial, false, true));
        // Our own bar/tip chrome, hidden Explorer taskbars, or the flyout itself never clobbers the owner or grace deadline.
        assert_eq!(advance_tray_menu_fg(initial, 999, true, false, 1_030), (initial, false, false));
        assert_eq!(advance_tray_menu_fg(initial, 999, false, true, 1_040), (initial, false, false));
        // Rapid right-click on icon B replaces owner A and refreshes the deadline.
        let icon_b = tray_menu_grace(150, 1_200);
        assert_eq!(advance_tray_menu_fg(icon_b, 150, false, false, 1_210), (icon_b, false, true));
        // A helper process arriving within the grace window adopts ownership and consumes the deadline.
        let adopted = TrayMenuState { owner: 200, until: 0 };
        assert_eq!(advance_tray_menu_fg(icon_b, 200, false, false, 1_300), (adopted, true, false));
        // After adoption, a third process (e.g. desktop click) has neither grace nor matching owner.
        assert_eq!(advance_tray_menu_fg(adopted, 300, false, false, 1_350), (adopted, false, false));
        // After expiry, an unrelated foreground process neither gets grace nor matches owner.
        assert_eq!(advance_tray_menu_fg(icon_b, 300, false, false, 1_200 + TRAY_MENU_GRACE_MS), (icon_b, false, false));
    }
}

