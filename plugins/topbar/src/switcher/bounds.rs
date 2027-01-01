//! Alt+Tab switcher workspace bounds, pre-switcher foreground lookup, and topmost Z-order guard.

use super::*;
use crate::workarea::Edge;
use windows_sys::Win32::Graphics::Gdi::HMONITOR;

const MIN_SWITCHER_SPAN: i32 = 120;

/// Computes the unobstructed area on `mon` for laying out and centering the Alt+Tab grid.
///
/// Starts from `work` intersected with `mon` (falling back to `mon` only if `work` is corrupt or
/// smaller than `MIN_SWITCHER_SPAN`), then trims each standing non-auto-hidden bar on its explicit
/// edge. If trimming collapses an axis below `MIN_SWITCHER_SPAN`, that axis resets to `base_work`
/// rather than discarding Explorer/third-party `rcWork`.
pub(crate) fn switcher_area(mon: RECT, work: RECT, standing_bars: &[(Edge, RECT)]) -> RECT {
    let mw = mon.right - mon.left;
    let mh = mon.bottom - mon.top;
    if mw <= 0 || mh <= 0 {
        return mon;
    }
    let min_w = MIN_SWITCHER_SPAN.min(mw);
    let min_h = MIN_SWITCHER_SPAN.min(mh);
    let clipped_work = RECT {
        left: work.left.max(mon.left),
        top: work.top.max(mon.top),
        right: work.right.min(mon.right),
        bottom: work.bottom.min(mon.bottom),
    };
    let base_work = if clipped_work.right - clipped_work.left >= min_w
        && clipped_work.bottom - clipped_work.top >= min_h
    {
        clipped_work
    } else {
        mon
    };

    let mut area = base_work;
    for &(edge, raw) in standing_bars {
        let b = RECT {
            left: raw.left.max(mon.left),
            top: raw.top.max(mon.top),
            right: raw.right.min(mon.right),
            bottom: raw.bottom.min(mon.bottom),
        };
        if b.right <= b.left || b.bottom <= b.top {
            continue;
        }
        match edge {
            Edge::Left => area.left = area.left.max(b.right),
            Edge::Right => area.right = area.right.min(b.left),
            Edge::Top => area.top = area.top.max(b.bottom),
            Edge::Bottom => area.bottom = area.bottom.min(b.top),
        }
    }

    if area.right - area.left < min_w {
        area.left = base_work.left;
        area.right = base_work.right;
    }
    if area.bottom - area.top < min_h {
        area.top = base_work.top;
        area.bottom = base_work.bottom;
    }
    area
}

/// Resolves the logical foreground window for taskbar coverage/fullscreen checks while Alt+Tab is open.
///
/// Substitutes `origin_live` only while `sw` is visible and owns the foreground (or during transient
/// null-foreground activation churn). Never overrides a live external foreground transition and never
/// substitutes a highlighted card.
pub(crate) fn effective_fg_pick<W: Copy + PartialEq>(
    fg: Option<W>,
    sw: Option<W>,
    sw_visible: bool,
    origin_live: Option<W>,
) -> Option<W> {
    if sw_visible && sw.is_some() && (fg == sw || fg.is_none()) {
        origin_live
    } else {
        fg
    }
}

/// True when the Alt+Tab / Task View switcher grid is currently shown on screen.
pub(crate) unsafe fn is_open() -> bool {
    let sw = super::SWWND.get();
    !sw.is_null() && IsWindowVisible(sw) != 0
}

/// Returns the foreground window to evaluate for auto-hide and fullscreen coverage, preserving the
/// pre-switcher foreground app (`ORIGIN`) while the Alt+Tab grid owns focus.
pub(crate) unsafe fn effective_foreground() -> HWND {
    let fg = GetForegroundWindow();
    let sw = super::SWWND.get();
    let sw_vis = !sw.is_null() && IsWindowVisible(sw) != 0;
    let main_bar = BAR.load(Relaxed) as HWND;
    let live = |w: HWND| {
        (!w.is_null()
            && w != sw
            && w != main_bar
            && !second::is_bar(w)
            && IsWindow(w) != 0
            && (IsWindowVisible(w) != 0 || IsIconic(w) != 0))
        .then_some(w)
    };
    let origin_live = if sw_vis { live(super::ORIGIN.get()) } else { None };
    effective_fg_pick((!fg.is_null()).then_some(fg), (!sw.is_null()).then_some(sw), sw_vis, origin_live)
        .unwrap_or(null_mut())
}

/// Resolves the unobstructed Alt+Tab layout area for `mon_handle` (`None` if monitor info fails).
pub(crate) unsafe fn resolve_switcher_area(mon_handle: HMONITOR) -> Option<RECT> {
    if mon_handle.is_null() {
        return None;
    }
    let mut mi: MONITORINFO = zeroed();
    mi.cbSize = size_of::<MONITORINFO>() as u32;
    if GetMonitorInfoW(mon_handle, &mut mi) == 0 {
        return None;
    }
    let mon = mi.rcMonitor;
    let mon_arr = [mon.left, mon.top, mon.right, mon.bottom];
    let bmon = crate::barmon::hmon();
    let is_primary = (!bmon.is_null() && mon_handle == bmon) || (bmon.is_null() && mon_arr == crate::barmon::rect());
    let main_hide = i18n::style::autohide_mode();
    let mut bars = Vec::new();
    if is_primary && main_hide != i18n::style::AutoHide::Always {
        let bar = BAR.load(Relaxed) as HWND;
        if !bar.is_null() && IsWindowVisible(bar) != 0 && !fullscreen::primary_demoted() && bar_target() > 0.0 {
            bars.push((second::current_edge(), fullscreen::primary_bar_rect()));
        }
    }
    for (w, m) in second::bars() {
        if m != mon_arr {
            continue;
        }
        let sec_hide = if second::is_extra(w) || is_primary {
            main_hide
        } else {
            second::own_autohide_mode(m)
        };
        if sec_hide != i18n::style::AutoHide::Always
            && let Some(r) = second::standing_rect(w)
        {
            bars.push((second::edge_of(w), r));
        }
    }
    Some(switcher_area(mon, mi.rcWork, &bars))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ZOrderPlan {
    Direct,
    BehindSwitcher,
    PromoteThenBehind,
}

/// Decides how to place a bar in the topmost Z-band without rising above an open Alt+Tab switcher.
pub(crate) fn z_order_plan(no_zorder: bool, sw_visible: bool, bar_topmost: bool, sw_topmost: bool) -> ZOrderPlan {
    if no_zorder || !sw_visible || !sw_topmost {
        ZOrderPlan::Direct
    } else if bar_topmost {
        ZOrderPlan::BehindSwitcher
    } else {
        ZOrderPlan::PromoteThenBehind
    }
}

/// Places a taskbar window in the topmost Z-band without rising above an open Alt+Tab switcher.
pub(crate) unsafe fn place_bar_topmost(bar: HWND, x: i32, y: i32, cx: i32, cy: i32, flags: u32) {
    let sw = super::SWWND.get();
    if bar == sw || sw.is_null() {
        SetWindowPos(bar, HWND_TOPMOST, x, y, cx, cy, flags);
        return;
    }
    let sw_vis = IsWindowVisible(sw) != 0;
    let flags = if sw_vis { flags | SWP_NOACTIVATE } else { flags };
    let bar_top = GetWindowLongW(bar, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST != 0;
    let sw_top = sw_vis && GetWindowLongW(sw, GWL_EXSTYLE) as u32 & WS_EX_TOPMOST != 0;
    match z_order_plan(flags & SWP_NOZORDER != 0, sw_vis, bar_top, sw_top) {
        ZOrderPlan::Direct => {
            SetWindowPos(bar, HWND_TOPMOST, x, y, cx, cy, flags);
        }
        ZOrderPlan::BehindSwitcher => {
            SetWindowPos(bar, sw, x, y, cx, cy, flags);
        }
        ZOrderPlan::PromoteThenBehind => {
            // Promote bar into the topmost band, then place it directly behind `sw` without disturbing `sw`'s rank.
            SetWindowPos(bar, HWND_TOPMOST, x, y, cx, cy, flags);
            SetWindowPos(bar, sw, 0, 0, 0, 0, SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn rc(l: i32, t: i32, r: i32, b: i32) -> RECT {
        RECT { left: l, top: t, right: r, bottom: b }
    }

    fn arr(r: RECT) -> [i32; 4] {
        [r.left, r.top, r.right, r.bottom]
    }

    #[test]
    fn switcher_area_clears_wide_vertical_portrait_and_opposing_bars() {
        let mon = rc(0, 0, 3840, 2160);
        // Docked 220 DIP right bar @ 275% DPI = 605 px wide, full monitor height.
        let right_bar = rc(3235, 0, 3840, 2160);
        assert_eq!(arr(switcher_area(mon, rc(0, 0, 3235, 2160), &[(Edge::Right, right_bar)])), [0, 0, 3235, 2160]);
        // Smart auto-hide bar standing visible on right edge while rcWork == rcMonitor.
        assert_eq!(arr(switcher_area(mon, mon, &[(Edge::Right, right_bar)])), [0, 0, 3235, 2160]);
        // Portrait 1080x1920 @ 175% DPI with 385 px (> 1/3 width) Smart vertical right bar.
        let portrait = rc(0, 0, 1080, 1920);
        let wide_portrait_bar = rc(695, 0, 1080, 1920);
        assert_eq!(arr(switcher_area(portrait, portrait, &[(Edge::Right, wide_portrait_bar)])), [0, 0, 695, 1920]);
        // Opposing 330 px Left + Right panels on 1080 px width leave a valid 420 px center span.
        let left_330 = rc(0, 0, 330, 1920);
        let right_330 = rc(750, 0, 1080, 1920);
        assert_eq!(arr(switcher_area(portrait, portrait, &[(Edge::Left, left_330), (Edge::Right, right_330)])), [330, 0, 750, 1920]);
        // Left vertical bar on negative-coordinate secondary monitor.
        let neg_mon = rc(-1920, 0, 0, 1080);
        assert_eq!(arr(switcher_area(neg_mon, neg_mon, &[(Edge::Left, rc(-1920, 0, -1700, 1080))])), [-1700, 0, 0, 1080]);
    }

    #[test]
    fn switcher_area_handles_floating_dock_multipanel_autohide_and_work_fallback() {
        let mon = rc(0, 0, 3840, 2160);
        assert_eq!(arr(switcher_area(mon, mon, &[])), arr(mon));
        // Floating bottom dock with gap below it.
        let dock = rc(1200, 2010, 2640, 2138);
        assert_eq!(arr(switcher_area(mon, mon, &[(Edge::Bottom, dock)])), [0, 0, 3840, 2010]);
        // Multi-panel: top strip + right wide vertical bar.
        let top_bar = rc(0, 0, 3840, 110);
        let right_bar = rc(3235, 110, 3840, 2160);
        assert_eq!(arr(switcher_area(mon, mon, &[(Edge::Top, top_bar), (Edge::Right, right_bar)])), [0, 110, 3235, 2160]);
        // Corrupt tiny rcWork falls back safely to monitor bounds.
        assert_eq!(arr(switcher_area(mon, rc(0, 0, 80, 80), &[])), arr(mon));
        // Collapsing X axis resets X to base_work (preserving third-party/Explorer rcWork, not full mon).
        let work = rc(60, 40, 3780, 2120);
        let huge_right = rc(100, 0, 3840, 2160);
        assert_eq!(arr(switcher_area(mon, work, &[(Edge::Right, huge_right)])), [60, 40, 3780, 2120]);
    }

    #[test]
    fn effective_fg_pick_substitutes_only_when_switcher_visible_and_owns_focus() {
        // Switcher visible and owns foreground -> returns live origin (or None if origin died).
        assert_eq!(effective_fg_pick(Some(99), Some(99), true, Some(20)), Some(20));
        assert_eq!(effective_fg_pick(Some(99), Some(99), true, None), None);
        // Transient null foreground while switcher is visible -> preserves origin.
        assert_eq!(effective_fg_pick(None, Some(99), true, Some(20)), Some(20));
        // Genuine external foreground transition -> external window wins even if switcher still visible.
        assert_eq!(effective_fg_pick(Some(50), Some(99), true, Some(20)), Some(50));
        // Hidden switcher never substitutes even if it transiently retained focus.
        assert_eq!(effective_fg_pick(Some(99), Some(99), false, Some(20)), Some(99));
        assert_eq!(effective_fg_pick(Some(10), Some(99), false, Some(20)), Some(10));
    }

    #[test]
    fn z_order_plan_keeps_bars_below_visible_topmost_switcher() {
        use ZOrderPlan::*;
        assert_eq!(z_order_plan(true, true, true, true), Direct);
        assert_eq!(z_order_plan(false, false, true, true), Direct);
        assert_eq!(z_order_plan(false, true, true, false), Direct);
        assert_eq!(z_order_plan(false, true, true, true), BehindSwitcher);
        assert_eq!(z_order_plan(false, true, false, true), PromoteThenBehind);
    }
}
