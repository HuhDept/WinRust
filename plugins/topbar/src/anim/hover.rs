//! Hover scale helpers for the icon magnify effect (`Opt::IconHover`): smooth motion, neighbour falloff and
//! rectangles grown away from the bar's screen edge.

use super::*;

/// Enter and leave use the same duration so crossing icons never speeds up one side or lags the other.
const SMOOTH_MS: f32 = 140.0;
const SNAPPY_MS: f32 = 90.0;
/// How much an adjacent / next-adjacent icon grows while another app icon is hovered.
const SMOOTH_NEIGHBOURS: [(i32, f32); 2] = [(1, 0.25), (2, 0.09)];
const SNAPPY_NEIGHBOURS: [(i32, f32); 2] = [(1, 0.22), (2, 0.07)];

const HOVER_SIZES: [u32; 3] = [110, 120, 130];
const HOVER_DEFAULT: u32 = 120;

struct HoverMotion {
    ms: f32,
    neighbours: [(i32, f32); 2],
}

unsafe fn hover_motion_style() -> HoverMotion {
    match opt(Opt::HoverMotion) {
        1 => HoverMotion { ms: SNAPPY_MS, neighbours: SNAPPY_NEIGHBOURS },
        _ => HoverMotion { ms: SMOOTH_MS, neighbours: SMOOTH_NEIGHBOURS },
    }
}

/// Normalises `Opt::HoverSize` to one of the three offered percentages (default 120 %, legacy values clamp to 110..=130).
pub(crate) fn hover_pct(raw: u32) -> u32 {
    match raw {
        0 => HOVER_DEFAULT,
        v if v <= 115 => HOVER_SIZES[0],
        v if v >= 125 => HOVER_SIZES[2],
        _ => HOVER_SIZES[1],
    }
}

/// Raw 0..1 hover progress of one element (linear in time): glides toward `on` (1) / off (0) instead of jumping. Sets
/// BUSY while it moves, the painter then schedules another frame. With animations off it is there at once.
pub(crate) unsafe fn hv_progress(key: i32, on: bool) -> f32 {
    let target = if on { 1.0 } else { 0.0 };
    if !winrust_common::motion::enabled() {
        return target;
    }
    let now = now_ms();
    let (up, down) = if opt(Opt::IconHover) != 0 {
        let ms = hover_motion_style().ms;
        (ms, ms)
    } else if mac() {
        (85.0, 150.0)
    } else {
        (130.0, 180.0)
    };
    let v = HV.with_borrow_mut(|m| {
        let e = m.entry(key).or_insert((0.0, now));
        let dt = now.saturating_sub(e.1).min(50) as f32; // a long pause must not make the first frame jump
        e.1 = now;
        let duration = if e.0 < target { up } else { down };
        e.0 = winrust_common::motion::toward(e.0, target, dt, duration);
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
pub(crate) unsafe fn paint_compact_app(dc: HDC, ic: HICON, x: i32, bw: i32, mid: i32, top: i32, bot: i32, iscale: f32, tp: f32, att: bool, wins: &[HWND], win_w: i32, win_h: i32) {
    let want = crate::paint::bar_compact_icon();
    let b = want.min(bw - sc(6)).min(bot - top - sc(4)) as f32;
    let edge = bar_edge();
    let (bi, by) = (b as i32, mid - b as i32 / 2 - sc(2));
    let base_r = RECT { left: x + (bw - bi) / 2, top: by, right: x + (bw + bi) / 2, bottom: by + bi };
    // room to grow: the button's width, and the window edge the icon grows toward (48 px bars are only 48 px tall)
    let room = ((bw - sc(2)) as f32 / b.max(1.0)).max(1.0);
    let grow = cap_scale(base_r, iscale.min(room), edge, win_w, win_h);
    let isz = (b * grow * (1.0 - 0.10 * tp)).round() as i32;
    let rr = grow_rect_from_edge(base_r, grow, edge);
    crate::paint::task_icon(dc, ic, rr.left, rr.top, isz, att, wins);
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

/// Peak scale over 1.0 from `Opt::HoverSize`.
unsafe fn hover_peak() -> f32 {
    hover_pct(opt(Opt::HoverSize)) as f32 / 100.0
}

/// The icon scale for a hovered center button: 1.0 when off or not hovered, up to `HoverSize`% under the pointer.
/// Returns the scale and the eased hover amount for the button's background wash.
pub(crate) unsafe fn icon_scale(key: i32, on: bool) -> (f32, f32) {
    let h = hv_progress(key, on);
    let wash = ease(h);
    if opt(Opt::IconHover) == 0 || h <= 0.0 {
        return (1.0, wash);
    }
    let pct = hover_peak();
    let e = winrust_common::motion::ease_out(h);
    (1.0 + (pct - 1.0) * e, wash)
}

/// Magnification for compact app button `i` (1..`n`): the hovered icon plus its closest neighbours, summed so moving
/// between two icons never dips (a `max` of a fading neighbour and a rising own hover did). `hot` is the bar's hot key.
pub(crate) unsafe fn dock_scale(i: i32, hot: i32, n: i32) -> (f32, f32) {
    let own = hv_progress(i, hot == i);
    let wash = ease(own);
    if opt(Opt::IconHover) == 0 {
        return (1.0, wash);
    }
    let motion = hover_motion_style();
    let mut field = own;
    for (d, w) in motion.neighbours {
        if i - d >= 1 { field += hv_progress(i - d, hot == i - d) * w; }
        if i + d < n { field += hv_progress(i + d, hot == i + d) * w; }
    }
    let field = field.clamp(0.0, 1.0);
    if field <= 0.0 {
        return (1.0, wash);
    }
    let e = winrust_common::motion::ease_out(field);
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

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hover_ease_stays_within_range_and_never_overshoots() {
        let mut prev = 0.0;
        for step in 0..=100 {
            let t = step as f32 / 100.0;
            let v = winrust_common::motion::ease_out(t);
            assert!((0.0..=1.0).contains(&v), "t={t}, v={v}");
            assert!(v >= prev, "t={t} went backwards: {prev} -> {v}");
            prev = v;
        }
        assert!(winrust_common::motion::ease_out(0.0).abs() < 1e-6);
        assert!((winrust_common::motion::ease_out(1.0) - 1.0).abs() < 1e-6);
        assert!((winrust_common::motion::ease_out(0.25) - 0.578125).abs() < 1e-5);
    }

    #[test]
    fn hover_size_maps_to_three_honest_steps() {
        assert_eq!(hover_pct(0), 120);
        assert_eq!(hover_pct(110), 110);
        assert_eq!(hover_pct(120), 120);
        assert_eq!(hover_pct(130), 130);
        assert_eq!(hover_pct(100), 110);
        assert_eq!(hover_pct(175), 130);
        assert_eq!(hover_pct(200), 130);
    }

    #[test]
    fn crossing_between_two_app_icons_never_dips() {
        // Moving from icon A to neighbour B: B's own progress rises while A's neighbour weight fades out.
        let w = SMOOTH_NEIGHBOURS[0].1;
        let mut prev = 0.0;
        for step in 0..=100 {
            let t = step as f32 / 100.0;
            let field = (t + (1.0 - t) * w).clamp(0.0, 1.0);
            let scale = winrust_common::motion::ease_out(field);
            assert!(scale >= prev, "step {step}: {prev} -> {scale}");
            prev = scale;
        }
        assert!((prev - 1.0).abs() < 1e-5);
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
