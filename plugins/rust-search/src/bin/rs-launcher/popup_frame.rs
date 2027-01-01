//! Companion popup window frame styling, Windows 10 rounded regions, and per-monitor DPI transitions.
use crate::*;

/// Companion popup corner radius in DIPs, matching Windows 11 `DWMWCP_ROUND`.
pub(crate) const POPUP_RADIUS_DIP: i32 = 8;

#[derive(Default, Clone, Copy)]
struct PopupFlags {
    was_iconic: bool,
    in_size_move: bool,
}

thread_local! {
    static POPUP_FLAGS: RefCell<HashMap<isize, PopupFlags>> = RefCell::new(HashMap::new());
}

pub(crate) fn popup_enter_size_move(h: HWND) {
    POPUP_FLAGS.with(|m| m.borrow_mut().entry(h as isize).or_default().in_size_move = true);
}

pub(crate) fn popup_exit_size_move(h: HWND) {
    POPUP_FLAGS.with(|m| m.borrow_mut().entry(h as isize).or_default().in_size_move = false);
}

/// Tracks minimized state and returns `true` only on a minimized-to-restored transition.
pub(crate) fn popup_on_size(h: HWND, wp: WPARAM) -> bool {
    POPUP_FLAGS.with(|m| {
        let mut map = m.borrow_mut();
        let f = map.entry(h as isize).or_default();
        if wp == SIZE_MINIMIZED as usize {
            f.was_iconic = true;
            false
        } else if wp == SIZE_RESTORED as usize && f.was_iconic {
            f.was_iconic = false;
            true
        } else {
            false
        }
    })
}

pub(crate) fn popup_destroyed(h: HWND) {
    POPUP_FLAGS.with(|m| { m.borrow_mut().remove(&(h as isize)); });
}

/// Sets dark title bar and DWM corner/border attributes, falling back to a rounded `SetWindowRgn` on Windows 10.
pub(crate) unsafe fn apply_popup_frame(h: HWND, scale: f32) {
    if scale <= 0.0 {
        return;
    }
    let (fallback, _) = apply_dwm_frame(h, c_border());
    if fallback {
        if IsIconic(h) != 0 {
            return; // minimized: keep any existing region intact; WM_SIZE(SIZE_RESTORED) re-applies on restore
        }
        let mut wr: RECT = zeroed();
        if GetWindowRect(h, &mut wr) != 0 {
            let (w, hgt) = (wr.right - wr.left, wr.bottom - wr.top);
            if w > 0 && hgt > 0 {
                let d = corner_diameter_px(POPUP_RADIUS_DIP, scale);
                let hrgn = CreateRoundRectRgn(0, 0, w + 1, hgt + 1, d, d);
                if !hrgn.is_null() && SetWindowRgn(h, hrgn, 1) == 0 {
                    DeleteObject(hrgn as _);
                }
            }
        }
    } else {
        let mut rgn_box: RECT = zeroed();
        if GetWindowRgnBox(h, &mut rgn_box) != 0 {
            SetWindowRgn(h, null_mut(), 1);
        }
    }
}

#[derive(Clone, Copy)]
pub(crate) enum DpiMove {
    Pos { x: i32, y: i32, w: i32, hgt: i32 },
    Iconic { w: i32, hgt: i32, work_ws: Option<RECT> },
}

/// Clamps a restored `WINDOWPLACEMENT.rcNormalPosition` inside workspace bounds `work_ws`.
pub(crate) fn clamp_normal_rect(cur: RECT, w: i32, hgt: i32, work_ws: Option<RECT>) -> RECT {
    let (mut x, mut y) = (cur.left, cur.top);
    if let Some(wa) = work_ws {
        x = x.clamp(wa.left, (wa.right - w).max(wa.left));
        y = y.clamp(wa.top, (wa.bottom - hgt).max(wa.top));
    }
    RECT { left: x, top: y, right: x + w, bottom: y + hgt }
}

/// Computes the fitted scale and target move for `WM_DPICHANGED` before any `SetWindowPos` call so callers
/// can publish `scale` before synchronous `WM_SIZE` / repaint callbacks run.
pub(crate) unsafe fn plan_dpi_change(h: HWND, wp: WPARAM, lp: LPARAM, logical: (i32, i32)) -> (f32, DpiMove) {
    let raw = winrust_common::dpi::scale_from_dpi((wp & 0xffff) as u32);
    let sug = (lp != 0).then(|| *(lp as *const RECT));
    let mon = match &sug {
        Some(r) => MonitorFromRect(r, MONITOR_DEFAULTTONEAREST),
        None => MonitorFromWindow(h, MONITOR_DEFAULTTONEAREST),
    };
    let mut mi: MONITORINFO = zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    let has_wa = !mon.is_null() && GetMonitorInfoW(mon, &mut mi) != 0;
    let sc = if has_wa { store_scroll::fit(raw, logical, &mi.rcWork) } else { raw };
    let (mut w, mut hgt) = ((logical.0 as f32 * sc) as i32, (logical.1 as f32 * sc) as i32);
    if has_wa {
        w = w.min(mi.rcWork.right - mi.rcWork.left);
        hgt = hgt.min(mi.rcWork.bottom - mi.rcWork.top);
    }
    if IsIconic(h) != 0 {
        // WINDOWPLACEMENT.rcNormalPosition uses workspace coordinates offset by the primary monitor's work-area origin.
        let pmon = MonitorFromPoint(POINT { x: 0, y: 0 }, MONITOR_DEFAULTTOPRIMARY);
        let mut pmi: MONITORINFO = zeroed();
        pmi.cbSize = size_of::<MONITORINFO>() as u32;
        let (ox, oy) = if !pmon.is_null() && GetMonitorInfoW(pmon, &mut pmi) != 0 {
            (pmi.rcWork.left, pmi.rcWork.top)
        } else {
            (0, 0)
        };
        let mut pl: WINDOWPLACEMENT = zeroed();
        pl.length = size_of::<WINDOWPLACEMENT>() as u32;
        let (mut sc, mut w, mut hgt, mut work_ws) = (sc, w, hgt, None);
        let imon = if GetWindowPlacement(h, &mut pl) != 0 {
            let normal_screen = RECT {
                left: pl.rcNormalPosition.left + ox,
                top: pl.rcNormalPosition.top + oy,
                right: pl.rcNormalPosition.right + ox,
                bottom: pl.rcNormalPosition.bottom + oy,
            };
            MonitorFromRect(&normal_screen, MONITOR_DEFAULTTONEAREST)
        } else {
            mon
        };
        let mut imi: MONITORINFO = zeroed();
        imi.cbSize = size_of::<MONITORINFO>() as u32;
        if !imon.is_null() && GetMonitorInfoW(imon, &mut imi) != 0 {
            sc = store_scroll::fit(raw, logical, &imi.rcWork);
            w = ((logical.0 as f32 * sc) as i32).min(imi.rcWork.right - imi.rcWork.left);
            hgt = ((logical.1 as f32 * sc) as i32).min(imi.rcWork.bottom - imi.rcWork.top);
            work_ws = Some(RECT {
                left: imi.rcWork.left - ox,
                top: imi.rcWork.top - oy,
                right: imi.rcWork.right - ox,
                bottom: imi.rcWork.bottom - oy,
            });
        }
        return (sc, DpiMove::Iconic { w, hgt, work_ws });
    }
    let dragging = POPUP_FLAGS.with(|m| m.borrow().get(&(h as isize)).is_some_and(|f| f.in_size_move));
    let (mut x, mut y) = match sug {
        Some(r) => (r.left, r.top),
        None => {
            let mut wr: RECT = zeroed();
            GetWindowRect(h, &mut wr);
            (wr.left, wr.top)
        }
    };
    // Honor Windows's suggested origin while dragging so the title bar stays under the cursor; clamp otherwise.
    if has_wa && !(dragging && sug.is_some()) {
        let wa = mi.rcWork;
        x = x.clamp(wa.left, (wa.right - w).max(wa.left));
        y = y.clamp(wa.top, (wa.bottom - hgt).max(wa.top));
    }
    (sc, DpiMove::Pos { x, y, w, hgt })
}

pub(crate) unsafe fn apply_dpi_move(h: HWND, mv: DpiMove) {
    match mv {
        DpiMove::Pos { x, y, w, hgt } => {
            SetWindowPos(h, null_mut(), x, y, w, hgt, SWP_NOZORDER | SWP_NOACTIVATE);
        }
        DpiMove::Iconic { w, hgt, work_ws } => {
            let mut pl: WINDOWPLACEMENT = zeroed();
            pl.length = size_of::<WINDOWPLACEMENT>() as u32;
            if GetWindowPlacement(h, &mut pl) != 0 {
                pl.rcNormalPosition = clamp_normal_rect(pl.rcNormalPosition, w, hgt, work_ws);
                SetWindowPlacement(h, &pl);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn popup_restore_and_iconic_clamp_behave_cleanly() {
        let h = 0x1234usize as HWND;
        // Ordinary SIZE_RESTORED during resize/DPI change does not trigger restore-only frame reapply.
        assert!(!popup_on_size(h, SIZE_RESTORED as usize));
        // Minimize -> Restore triggers exactly once.
        assert!(!popup_on_size(h, SIZE_MINIMIZED as usize));
        assert!(popup_on_size(h, SIZE_RESTORED as usize));
        assert!(!popup_on_size(h, SIZE_RESTORED as usize));
        popup_destroyed(h);

        // Minimized 940x700 window at (980,340) resized to 1396x1040 on 1920x1040 work area clamps inside.
        let wa = RECT { left: 0, top: 0, right: 1920, bottom: 1040 };
        let cur = RECT { left: 980, top: 340, right: 1920, bottom: 1040 };
        let clamped = clamp_normal_rect(cur, 1396, 1040, Some(wa));
        assert_eq!((clamped.left, clamped.top, clamped.right, clamped.bottom), (524, 0, 1920, 1040));
    }
}
