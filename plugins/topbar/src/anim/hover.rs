//! Hover scale helpers for the macOS-like icon growth (`Opt::IconHover`): curve shaping, the icon scale, neighbour
//! magnification (the dock's falloff) and rectangles grown away from the bar's screen edge.

use super::*;

/// Raw 0..1 hover progress of one element (linear in time): glides toward `on` (1) / off (0) instead of jumping. Sets
/// BUSY while it moves, the painter then schedules another frame. With Windows' animation effects off it is there at once.
pub(crate) unsafe fn hv_progress(key: i32, on: bool) -> f32 {
    let target = if on { 1.0 } else { 0.0 };
    if !winrust_common::motion::enabled() {
        return target;
    }
    let now = now_ms();
    let v = HV.with_borrow_mut(|m| {
        let e = m.entry(key).or_insert((0.0, now));
        let dt = now.saturating_sub(e.1).min(50) as f32; // a long pause must not make the first frame jump
        e.1 = now;
        let (up, down) = if mac() { (85.0, 150.0) } else { (130.0, 180.0) };
        e.0 = if e.0 < target { (e.0 + dt / up).min(target) } else { (e.0 - dt / down).max(target) };
        e.0
    });
    if v != target {
        BUSY.set(true);
    }
    v
}

/// Eased 0..1 hover value (used for the background wash and every other highlight).
pub(crate) unsafe fn hv(key: i32, on: bool) -> f32 { ease(hv_progress(key, on)) }

/// Caps a growth factor so a rect grown from `edge` stays inside a `win_w` x `win_h` window.
pub(crate) fn cap_scale(r: RECT, s: f32, edge: GrowEdge, win_w: i32, win_h: i32) -> f32 {
    let (rw, rh) = ((r.right - r.left).max(1) as f32, (r.bottom - r.top).max(1) as f32);
    let room = match edge {
        GrowEdge::Bottom => r.bottom as f32 / rh,
        GrowEdge::Top => (win_h - r.top) as f32 / rh,
        GrowEdge::Left => (win_w - r.left) as f32 / rw,
        GrowEdge::Right => r.right as f32 / rw,
    };
    s.min(room.max(1.0))
}

/// Paints a compact app button's icon: lifts on hover, squeezes on click, grows from the bar's edge away from the
/// screen border (neighbour magnification comes from `dock_scale`), never past its own slot or the bar window.
/// `win_w` x `win_h` is the bar's client area the icon must stay inside.
pub(crate) unsafe fn paint_compact_app(dc: HDC, ic: HICON, x: i32, bw: i32, mid: i32, top: i32, bot: i32, iscale: f32, th: f32, tp: f32, att: bool, wins: &[HWND], win_w: i32, win_h: i32) {
    let want = crate::paint::bar_compact_icon();
    let b = want.min(bw - sc(6)).min(bot - top - sc(4)) as f32;
    let edge = bar_edge();
    let (bi, by) = (b as i32, mid - b as i32 / 2 - sc(2));
    let base_r = RECT { left: x + (bw - bi) / 2, top: by, right: x + (bw + bi) / 2, bottom: by + bi };
    // room to grow: the button's width, and the window edge the icon grows toward (48 px bars are only 48 px tall)
    let room = ((bw - sc(2)) as f32 / b.max(1.0)).max(1.0);
    let grow = cap_scale(base_r, iscale.min(room), edge, win_w, win_h);
    let isz = (b * grow * (1.0 - 0.10 * tp)) as i32;
    let rr = grow_rect_from_edge(base_r, grow, edge);
    let lift = (sc(1) as f32 * th).round() as i32 * if edge == GrowEdge::Top { 1 } else { -1 };
    crate::paint::task_icon(dc, ic, rr.left, rr.top + lift, isz, att, wins);
}

/// Which screen edge the bar sits on: a growing icon keeps the edge facing the bar fixed and moves toward the screen.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum GrowEdge {
    Bottom,
    Top,
    Left,
    Right,
}

/// The bar's own screen edge (the bottom of the screen for the usual bottom bar).
pub(crate) fn bar_edge() -> GrowEdge {
    if vert() {
        if winrust_common::style::side() == winrust_common::style::Side::Left { GrowEdge::Left } else { GrowEdge::Right }
    } else if at_top() {
        GrowEdge::Top
    } else {
        GrowEdge::Bottom
    }
}

/// Hover progress (0..1) shaped by the chosen curve: 0 dynamic (ease-out with a springy overshoot), 1 smooth (strong
/// ease-in-out), 2 linear, 3 bouncy (decaying wobble). Values may exceed 1 for the overshooting curves.
pub(crate) fn hover_curve(t: f32, curve: u32) -> f32 {
    let t = t.clamp(0.0, 1.0);
    match curve {
        0 => {
            // dynamic: ease-out-back, overshoots near the end and settles at 1
            let (c1, c3) = (1.70158f32, 2.70158f32);
            let x = t - 1.0;
            1.0 + c3 * x * x * x + c1 * x * x
        }
        1 => t * t * t * (t * (t * 6.0 - 15.0) + 10.0), // smooth: quintic ease-in-out
        3 => {
            // bouncy: ease-out with a decaying wobble
            let e = 1.0 - (1.0 - t) * (1.0 - t);
            e + 0.13 * (t * std::f32::consts::PI * 4.0).sin() * (1.0 - t)
        }
        _ => t, // linear
    }
}

/// Peak scale over 1.0 from `Opt::HoverSize` (0 and unknown values mean 130 %).
unsafe fn hover_peak() -> f32 {
    (match opt(Opt::HoverSize) { 0 => 130, v => v.clamp(100, 200) }) as f32 / 100.0
}

/// The macOS-like icon scale for a hovered bar icon: 1.0 when off or not hovered, up to `HoverSize`% (default 130%)
/// under the pointer. `disabled_bit` is this icon's bit in `Opt::HoverIcons` (set = this icon stays put). Returns the
/// scale and the eased hover amount for the button's background wash.
pub(crate) unsafe fn icon_scale(key: i32, on: bool, disabled_bit: u32) -> (f32, f32) {
    let h = hv_progress(key, on);
    let wash = ease(h);
    if opt(Opt::IconHover) == 0 || opt(Opt::HoverIcons) & disabled_bit != 0 || h <= 0.0 {
        return (1.0, wash);
    }
    let pct = hover_peak();
    let e = hover_curve(h, opt(Opt::HoverCurve));
    (1.0 + (pct - 1.0) * e, wash)
}

/// macOS dock magnification for compact app button `i` (1..`n`): besides its own hover, the closest neighbours grow
/// too, with a falloff by distance. Returns the scale and the button's own wash. `hot` is the bar's hot key (-1: none).
pub(crate) unsafe fn dock_scale(i: i32, hot: i32, n: i32, disabled_bit: u32) -> (f32, f32) {
    let own = hv_progress(i, hot == i);
    let wash = ease(own);
    if opt(Opt::IconHover) == 0 || opt(Opt::HoverIcons) & disabled_bit != 0 {
        return (1.0, wash);
    }
    let mut field = own;
    for (d, w) in [(1, 0.58f32), (2, 0.24f32)] {
        if i - d >= 1 { field = field.max(hv_progress(i - d, hot == i - d) * w); }
        if i + d < n { field = field.max(hv_progress(i + d, hot == i + d) * w); }
    }
    if field <= 0.0 {
        return (1.0, wash);
    }
    let e = hover_curve(field.clamp(0.0, 1.0), opt(Opt::HoverCurve));
    (1.0 + (hover_peak() - 1.0) * e, wash)
}

/// A rectangle scaled by `s` while keeping the edge that faces the bar fixed: a bottom bar's icon grows upward, a top
/// bar's downward, a left bar's to the right and a right bar's to the left. The other axis grows about the centre.
pub(crate) fn grow_rect_from_edge(r: RECT, s: f32, edge: GrowEdge) -> RECT {
    if (s - 1.0).abs() < 0.001 {
        return r;
    }
    let (w, h) = ((r.right - r.left) as f32, (r.bottom - r.top) as f32);
    let (nw, nh) = ((w * s).round() as i32, (h * s).round() as i32);
    match edge {
        GrowEdge::Bottom => RECT { left: r.left + (w as i32 - nw) / 2, top: r.bottom - nh, right: r.left + (w as i32 + nw) / 2, bottom: r.bottom },
        GrowEdge::Top => RECT { left: r.left + (w as i32 - nw) / 2, top: r.top, right: r.left + (w as i32 + nw) / 2, bottom: r.top + nh },
        GrowEdge::Left => RECT { left: r.left, top: r.top + (h as i32 - nh) / 2, right: r.left + nw, bottom: r.top + (h as i32 + nh) / 2 },
        GrowEdge::Right => RECT { left: r.right - nw, top: r.top + (h as i32 - nh) / 2, right: r.right, bottom: r.top + (h as i32 + nh) / 2 },
    }
}

/// Moves a glyph's centre away from the bar's edge by the extra size `s` gives it, so centred glyphs also drift up /
/// down / sideways instead of only growing in place.
pub(crate) fn nudge_rect(r: RECT, s: f32, edge: GrowEdge) -> RECT {
    if (s - 1.0).abs() < 0.001 {
        return r;
    }
    let (dx, dy) = nudge_xy(r.right - r.left, r.bottom - r.top, s, edge);
    RECT { left: r.left + dx, top: r.top + dy, right: r.right + dx, bottom: r.bottom + dy }
}

/// The (dx, dy) shift for a centred glyph of `w` x `h` growing by `s` away from `edge`.
pub(crate) fn nudge_xy(w: i32, h: i32, s: f32, edge: GrowEdge) -> (i32, i32) {
    let k = (s - 1.0).max(0.0) * 0.5;
    match edge {
        GrowEdge::Bottom => (0, -(h as f32 * k).round() as i32),
        GrowEdge::Top => (0, (h as f32 * k).round() as i32),
        GrowEdge::Left => ((w as f32 * k).round() as i32, 0),
        GrowEdge::Right => (-(w as f32 * k).round() as i32, 0),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hover_curves_start_at_zero_and_end_at_one() {
        for curve in 0..=3u32 {
            assert!(hover_curve(0.0, curve).abs() < 1e-4, "curve {curve} start");
            assert!((hover_curve(1.0, curve) - 1.0).abs() < 1e-4, "curve {curve} end");
        }
        assert!((hover_curve(0.37, 2) - 0.37).abs() < 1e-5);
        assert!(hover_curve(0.25, 0) > 0.25); // ease-out-back starts faster than linear
        assert!(hover_curve(0.25, 1) < 0.25); // smooth eases in
        assert!(hover_curve(-1.0, 3).is_finite() && hover_curve(2.0, 3).is_finite());
    }

    #[test]
    fn growth_keeps_the_bar_edge_fixed() {
        let r = RECT { left: 10, top: 10, right: 30, bottom: 30 };
        let up = grow_rect_from_edge(r, 1.5, GrowEdge::Bottom);
        assert_eq!((up.left, up.top, up.right, up.bottom), (5, 0, 35, 30));
        let down = grow_rect_from_edge(r, 1.5, GrowEdge::Top);
        assert_eq!((down.left, down.top, down.right, down.bottom), (5, 10, 35, 40));
        let right = grow_rect_from_edge(r, 1.5, GrowEdge::Left);
        assert_eq!((right.left, right.top, right.right, right.bottom), (10, 5, 40, 35));
        let left = grow_rect_from_edge(r, 1.5, GrowEdge::Right);
        assert_eq!((left.left, left.top, left.right, left.bottom), (0, 5, 30, 35));
        assert_eq!(nudge_xy(20, 20, 1.5, GrowEdge::Bottom), (0, -5));
        assert_eq!(nudge_xy(20, 20, 1.5, GrowEdge::Left), (5, 0));
    }

    #[test]
    fn growth_is_capped_to_the_window() {
        // 24 px icon near the top of a 48 px bottom bar: growing upward can only reach y = 0
        let r = RECT { left: 10, top: 10, right: 34, bottom: 34 };
        assert!((cap_scale(r, 2.0, GrowEdge::Bottom, 1920, 48) - 34.0 / 24.0).abs() < 1e-4);
        assert_eq!(cap_scale(r, 1.2, GrowEdge::Bottom, 1920, 48), 1.2);
        // top bar: downward room only
        let r2 = RECT { left: 10, top: 4, right: 34, bottom: 28 };
        assert!((cap_scale(r2, 2.0, GrowEdge::Top, 1920, 48) - 44.0 / 24.0).abs() < 1e-4);
        // a window smaller than the icon never shrinks it below 1.0
        assert_eq!(cap_scale(r, 1.2, GrowEdge::Bottom, 1920, 4), 1.2);
    }
}
