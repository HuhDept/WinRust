//! topbar: the Oxid dock's icons grow under the pointer, as on a Mac: they come up, their neighbours move aside and the
//! glass gets wider.
//!
//! The dock's window keeps its size. While the pointer is on it, a window over it (over.rs) shows the same dock with every
//! place moved along by `Wave::x`. The wave leaves the point under the pointer where it is, so what is drawn there is what
//! stands there on the dock at rest: hit testing goes on with the layout at rest.
use super::*;

mod over;
pub(super) use over::Stage;
pub(crate) use over::{cover, hide, holds, onto};

pub(super) const MOST: f32 = 1.75; // how far the dock spreads right under the pointer
const REACH: f32 = 2.6; // cells to each side that still grow
const FOLLOW_MS: f32 = 14.0; // the wave trails the pointer by about this much
const RISE_MS: f32 = 42.0; // how fast it comes up and goes (the spring's time)
const REST_MS: u64 = 90; // it stands still this long: whole pixels then
pub(super) const PARGB: i32 = 0x000E_200B;

/// The wave for one frame: where its top is, how far it reaches, how much it adds there (0: none), and the stretches of
/// the dock that grow (Start; the apps; the bin). What lies between them only moves.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
pub(crate) struct Wave {
    pub still: bool,
    at: f32,
    reach: f32,
    add: f32,
    grows: [(f32, f32); 3],
}

impl Wave {
    /// How much of the growth lies left of `u`.
    fn left_of(&self, u: f32) -> f32 {
        let part = |x: f32| {
            let v = (x - self.at).clamp(-self.reach, self.reach);
            v / 2.0 + self.reach / std::f32::consts::TAU * (std::f32::consts::PI * v / self.reach).sin() // the integral of cos²
        };
        self.grows.iter().map(|&(a, b)| part(u.clamp(a, b)) - part(a)).sum()
    }

    /// How far the glass has risen at `u`, 0..1.
    pub(super) fn rise(&self, u: f32) -> f32 {
        let v = (u - self.at) / self.reach;
        if v.abs() >= 1.0 { 0.0 } else { (std::f32::consts::FRAC_PI_2 * v).cos().powi(2) * self.add / (MOST - 1.0) }
    }

    /// Where the point `u` of the dock at rest is drawn.
    pub(super) fn x(&self, u: f32) -> f32 {
        if self.add <= 0.0 { u } else { u + self.add * (self.left_of(u) - self.left_of(self.at)) }
    }

    /// The middle of the cell from `a` to `b`, and how many times its resting width it is.
    pub(super) fn cell(&self, a: f32, b: f32) -> (f32, f32) {
        let (l, r) = (self.x(a), self.x(b));
        ((l + r) / 2.0, if b > a { (r - l) / (b - a) } else { 1.0 })
    }

    /// `v` on a whole pixel once the wave stands still; while it moves, steps of a pixel would show.
    pub(super) fn snap(&self, v: f32) -> f32 {
        if self.still { v.round() } else { v }
    }

    pub(super) fn up(&self) -> bool {
        self.add > 0.0
    }
}

/// How much the dock may spread at most, with `room` px of the monitor free beside it.
fn most(room: f32, reach: f32) -> f32 {
    (room / reach.max(1.0)).clamp(0.0, MOST - 1.0)
}

/// A step of the wave's top toward the pointer.
fn follow(at: f32, to: f32, dt: f32) -> f32 {
    let next = to + (at - to) * (-dt / FOLLOW_MS).exp();
    if (next - to).abs() < 0.3 { to } else { next }
}

/// A step of a spring that does not swing past `to`: (where it is, its speed) after `dt` ms, exact for any `dt`.
fn spring((v, speed): (f32, f32), to: f32, dt: f32) -> (f32, f32) {
    let k = 1.0 / RISE_MS;
    let (d, e) = (v - to, (-k * dt).exp());
    let j = speed + k * d;
    let (v, speed) = (to + (d + j * dt) * e, (speed - k * j * dt) * e);
    if (v - to).abs() < 0.003 && speed.abs() < 0.0003 { (to, 0.0) } else { (v.clamp(0.0, 1.0), speed) }
}

/// How far an icon `s` px large sticks out over a dock `h` px high whose icons are `icon` px at rest.
fn over(h: f32, icon: f32, s: f32) -> f32 {
    (s - (h + icon) / 2.0 + sc(1) as f32).max(0.0)
}

struct State {
    on: bool,       // the pointer is on the dock
    to: f32,        // where
    at: f32,        // the wave's top
    up: (f32, f32), // how far it has come up (0..1), and how fast
    last: u64,      // the last frame
    moved: u64,     // the last one that differed from the one before
    wave: Wave,
}

thread_local! {
    static ST: RefCell<State> = const { RefCell::new(State { on: false, to: 0.0, at: 0.0, up: (0.0, 0.0), last: 0, moved: 0, wave: Wave { still: true, at: 0.0, reach: 1.0, add: 0.0, grows: [(0.0, 0.0); 3] } }) };
}

/// The pointer moved to `x` on the dock: the wave follows, at the screen's rate.
pub(crate) unsafe fn moved(bar: HWND, x: i32) {
    let changed = ST.with_borrow_mut(|s| !std::mem::replace(&mut s.on, true) | (std::mem::replace(&mut s.to, x as f32) != x as f32));
    if changed && winrust_common::motion::enabled() {
        winrust_common::frames::next(bar, 4);
    }
}

/// The pointer left the dock and what stands out of it.
pub(crate) fn left() {
    ST.with_borrow_mut(|s| s.on = false);
}

fn grows(l: &Layout) -> [(f32, f32); 3] {
    let (a, n) = (apps_x0(), primary_n() as i32 - 1);
    let end = (a + n.max(0) * l.bw).min(apps_limit(l).max(a));
    [(l.start_x as f32, (l.start_x + l.btn_width(0)) as f32), (a as f32, end as f32), bin::at(l).map_or((0.0, 0.0), |(a, b)| (a as f32, b as f32))]
}

/// The wave for the frame being drawn on a dock `w` px wide. Only the main dock has one, and only while it stands still at
/// the bottom.
pub(super) unsafe fn wave(l: &Layout, w: i32) -> Wave {
    if second::lent() {
        return Wave { still: true, reach: 1.0, ..Wave::default() };
    }
    let flat = at_top() || BAR_P.get() < 1.0 || !winrust_common::motion::enabled();
    let dragging = BUTTON_DRAG.with_borrow(|d| d.as_ref().is_some_and(|d| d.moved));
    let (busy, now, grows) = (dragging || fly::any_open(), now_ms(), grows(l));
    let reach = cell() as f32 * REACH;
    let most = most((crate::barmon::width() - w - sc(16)) as f32, reach);
    ST.with_borrow_mut(|s| {
        let dt = now.saturating_sub(std::mem::replace(&mut s.last, now)).min(34) as f32; // after a rest the first step is a frame's
        let on = s.on && !busy && s.to < grows[1].1.max(grows[2].1) + pad() as f32;
        // coming up: right where the pointer is, not from where it left last time
        s.at = if s.up.0 > 0.0 { follow(s.at, s.to, dt) } else { s.to };
        s.up = if flat { (0.0, 0.0) } else { spring(s.up, on as i32 as f32, dt) };
        let next = Wave { still: true, at: s.at, reach, add: most * s.up.0, grows };
        if next != (Wave { still: true, ..s.wave }) {
            s.moved = now;
        }
        let still = now.saturating_sub(s.moved) >= REST_MS;
        if next.up() && !still || s.at != s.to && next.up() || s.up.0 != on as i32 as f32 && !flat {
            BUSY.set(true);
        }
        s.wave = Wave { still: still || !next.up(), ..next };
        s.wave
    })
}

/// Where a point `x` of the main dock is drawn now (labels and previews stand over it).
pub(crate) fn place(x: i32) -> i32 {
    if second::lent() || !mac_dock() { x } else { ST.with_borrow(|s| s.wave.x(x as f32)).round() as i32 }
}

/// How much higher than usual a label or a preview has to stand to clear the icon under the pointer.
pub(crate) unsafe fn headroom() -> i32 {
    if !mac_dock() || at_top() || HOT.get() < 0 && HOT.get() != TRASH || !winrust_common::motion::enabled() {
        return 0;
    }
    let (icon, c, w) = (icon_rest(), cell() as f32, target_w());
    let reach = c * REACH;
    let top = Wave { still: true, at: 0.0, reach, add: most((crate::barmon::width() - w - sc(16)) as f32, reach), grows: [(-9e4, 9e4), (0.0, 0.0), (0.0, 0.0)] };
    over(bar_height() as f32, icon, icon * top.cell(-c / 2.0, c / 2.0).1).ceil() as i32
}

/// The dock's `frame` with what is staged over it, as on the screen: (the pixels, width, height).
#[cfg(test)]
pub(super) unsafe fn picture(frame: &[u32], (w, h): (i32, i32)) -> (Vec<u32>, i32, i32) {
    let (side, up) = over::margins(h);
    let mut out = vec![0u32; ((w + 2 * side) * (h + up)) as usize];
    over::compose(frame, (w, h), &ST.with_borrow(|s| s.wave), &over::staged(), out.as_mut_ptr());
    out.iter_mut().filter(|p| **p >> 24 == 0).for_each(|p| *p = 0xFF20_3040);
    (out, w + 2 * side, h + up)
}

#[cfg(test)]
mod tests;
