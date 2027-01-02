//! AppBar strip geometry shared by the legacy and direct Explorer paths.

use super::*;

/// Work area on `mon` excluding the applied AppBar strip `rc` on `edge`.
pub(crate) fn work_excluding_bar([mx, my, mr, mb]: [i32; 4], edge: workarea::Edge, rc: [i32; 4]) -> [i32; 4] {
    match edge {
        workarea::Edge::Left => [rc[2], my, mr, mb],
        workarea::Edge::Right => [mx, my, rc[0], mb],
        workarea::Edge::Top => [mx, rc[3], mr, mb],
        workarea::Edge::Bottom => [mx, my, mr, rc[1]],
    }
}

/// True when `cur_work` still respects every edge that `own_work` carved out of `mon`
/// (third-party AppBars may shrink `cur_work` further without counting as drift).
pub(crate) fn strip_intact(mon: [i32; 4], own_work: [i32; 4], cur_work: [i32; 4]) -> bool {
    (own_work[0] <= mon[0] || cur_work[0] >= own_work[0])
        && (own_work[1] <= mon[1] || cur_work[1] >= own_work[1])
        && (own_work[2] >= mon[2] || cur_work[2] <= own_work[2])
        && (own_work[3] >= mon[3] || cur_work[3] <= own_work[3])
}

/// Initial requested AppBar strip rectangle on `mon` for `edge` and thickness `strip`.
pub(crate) fn edge_rect([mx, my, mr, mb]: [i32; 4], edge: workarea::Edge, strip: i32) -> [i32; 4] {
    let s = strip.max(0);
    match edge {
        workarea::Edge::Left => [mx, my, (mx + s).min(mr), mb],
        workarea::Edge::Right => [(mr - s).max(mx), my, mr, mb],
        workarea::Edge::Top => [mx, my, mr, (my + s).min(mb)],
        workarea::Edge::Bottom => [mx, (mb - s).max(my), mr, mb],
    }
}

/// Applies `sane_edge` clamping to Explorer's `ABM_QUERYPOS` reply and restores exact `strip` thickness.
pub(crate) fn clamp_queried_rect([mx, my, mr, mb]: [i32; 4], edge: workarea::Edge, strip: i32, q: [i32; 4]) -> [i32; 4] {
    let (cx, cy, s) = ((mr - mx).max(0), (mb - my).max(0), strip.max(0));
    match edge {
        workarea::Edge::Left => { let l = mx + sane_edge(q[0] - mx, cx); [l, my, (l + s).min(mr), mb] }
        workarea::Edge::Right => { let r = mr - sane_edge(mr - q[2], cx); [(r - s).max(mx), my, r, mb] }
        workarea::Edge::Top => { let t = my + sane_edge(q[1] - my, cy); [mx, t, mr, (t + s).min(mb)] }
        workarea::Edge::Bottom => { let b = mb - sane_edge(mb - q[3], cy); [mx, (b - s).max(my), mr, b] }
    }
}

/// Thickness of a hidden Explorer taskbar (primary or secondary) on `edge` of `mon`, 0 when none is hidden there.
pub(crate) unsafe fn hidden_stock_strip(mon: [i32; 4], edge: workarea::Edge) -> i32 {
    let [mx, my, mr, mb] = mon;
    let mut thick = 0;
    for h in crate::tray::tray() {
        if h.is_null() || IsWindowVisible(h) != 0 { continue; }
        let mut r: RECT = zeroed();
        if GetWindowRect(h, &mut r) == 0 { continue; }
        let t = match edge {
            workarea::Edge::Bottom if r.bottom == mb && r.right > mx && r.left < mr => (mb - r.top).max(0),
            workarea::Edge::Top if r.top == my && r.right > mx && r.left < mr => (r.bottom - my).max(0),
            workarea::Edge::Left if r.left == mx && r.bottom > my && r.top < mb => (r.right - mx).max(0),
            workarea::Edge::Right if r.right == mr && r.bottom > my && r.top < mb => (mr - r.left).max(0),
            _ => 0,
        };
        thick = thick.max(t.min(if edge.is_vert() { mr - mx } else { mb - my }));
    }
    thick
}

/// Edge-offset bar rect after ABM_QUERYPOS with only the hidden stock taskbar's strip removed. Other AppBars keep their offset.
/// The same rect is what `ABM_SETPOS` sends and what the work area excludes, so Explorer and the bar agree.
pub(crate) fn strip_after_queried(mon: [i32; 4], edge: workarea::Edge, strip: i32, queried: [i32; 4], hidden_stock: i32) -> [i32; 4] {
    let c = clamp_queried_rect(mon, edge, strip, queried);
    let ([mx, my, mr, mb], s) = (mon, strip.max(0));
    let offset = match edge {
        workarea::Edge::Left => c[0] - mx,
        workarea::Edge::Right => mr - c[2],
        workarea::Edge::Top => c[1] - my,
        workarea::Edge::Bottom => mb - c[3],
    };
    let eff = (offset - hidden_stock.max(0)).max(0);
    match edge {
        workarea::Edge::Left => [mx + eff, my, (mx + eff + s).min(mr), mb],
        workarea::Edge::Right => [(mr - eff - s).max(mx), my, mr - eff, mb],
        workarea::Edge::Top => [mx, my + eff, mr, (my + eff + s).min(mb)],
        workarea::Edge::Bottom => [mx, (mb - eff - s).max(my), mr, mb - eff],
    }
}
