//! Hot corners: a pure state machine fed by poll samples. No Win32 here, so the rules are host-tested.
//!
//! A corner dwell alone never opens anything: the pointer must stay inside the corner zone for `CORNER_DWELL_MS`
//! and then slide vertically towards the screen center (`SLIDE_DY_DIP`, 24 DIP) while it keeps hugging the edge.
//! That leaves the maximized window's close button at the top-right corner free: resting on the X never opens,
//! and neither does a mouse-down (a drag or a click through), a shared monitor edge, a fullscreen app,
//! a locked/remote session, or an idle user.

/// Milliseconds between corner polls while nothing happens (60 ms / 32 ms coalescing, per the contract).
pub const IDLE_POLL_MS: u32 = 60;
/// Coalescing tolerance for the idle poll: the caller may fire up to this much late.
pub const IDLE_TOLERANCE_MS: u32 = 32;
/// Milliseconds between corner polls once the pointer is inside a corner zone.
pub const ACTIVE_POLL_MS: u32 = 16;
/// The armed gesture gives up this long after the corner dwell was reached.
pub const ACTIVE_MAX_MS: u64 = 1500;
/// How long the pointer must rest in a corner before the slide gesture is armed.
pub const CORNER_DWELL_MS: u64 = 180;
/// Vertical travel towards the center (in DIP) that turns an armed corner into Charms.
pub const SLIDE_DY_DIP: i32 = 24;
/// How close to the vertical edge (in DIP) the pointer must stay while the gesture runs.
pub const EDGE_TOLERANCE_DIP: i32 = 16;
/// The corner zone: this many DIP from both edges at a screen corner.
pub const CORNER_ZONE_DIP: i32 = 4;

/// The three hot corners. The top-left keeps Windows' own thumbnails (and the Start corner), so it is not ours.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum CornerKind {
    TopRight,
    BottomRight,
    BottomLeft,
}

impl CornerKind {
    /// (horizontal sign, vertical sign) of the corner: right edges pull x towards the monitor right edge.
    pub fn side(self) -> (i32, i32) {
        match self {
            CornerKind::TopRight => (1, -1),
            CornerKind::BottomRight => (1, 1),
            CornerKind::BottomLeft => (-1, 1),
        }
    }
}

/// One sample of the pointer and the world, taken by the poller in wnd.rs.
#[derive(Clone, Copy, Debug)]
pub struct CornerSample {
    pub x: i32,
    pub y: i32,
    /// (left, top, right, bottom) of the monitor the pointer is on, in px.
    pub monitor_rect: (i32, i32, i32, i32),
    /// Another monitor shares the right edge: never fire there.
    pub has_right_neighbor: bool,
    /// Another monitor shares the left edge: never fire there.
    pub has_left_neighbor: bool,
    /// A button is down: clicks and drags go through, the gesture must not.
    pub lbutton_down: bool,
    /// A fullscreen app owns the screen.
    pub fullscreen_busy: bool,
    /// A remote session or a locked workstation: no corners.
    pub remote_or_locked: bool,
    /// How long no input has arrived.
    pub idle_ms: u64,
    pub now_ms: u64,
    /// DIP scale of the monitor.
    pub scale: f32,
}

impl CornerSample {
    fn dip(v: i32) -> i32 {
        (v as f32 * 1.0) as i32 // px of one DIP on this monitor; scale is applied by the caller's fields
    }

    /// DIP -> px on this monitor.
    pub fn px(&self, dip: i32) -> i32 {
        (dip as f32 * self.scale.max(0.01)).round() as i32
    }

    /// Whether the pointer rests in one of our corner zones (and which).
    pub fn corner(&self) -> Option<CornerKind> {
        let (l, t, r, b) = self.monitor_rect;
        if r <= l || b <= t {
            return None;
        }
        let z = self.px(CORNER_ZONE_DIP);
        let at_right = r - self.x <= z;
        let at_left = self.x - l <= z;
        let at_top = self.y - t <= z;
        let at_bottom = b - self.y <= z;
        if at_right && at_top {
            Some(CornerKind::TopRight)
        } else if at_right && at_bottom {
            Some(CornerKind::BottomRight)
        } else if at_left && at_bottom {
            Some(CornerKind::BottomLeft)
        } else {
            None
        }
    }

    /// Hard blockers: no corner may fire at all.
    pub fn blocked(&self) -> bool {
        self.fullscreen_busy || self.remote_or_locked || self.lbutton_down || self.idle_ms > 2000
    }
}

/// What one poll step wants the caller to do.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct GestureStep {
    /// When to poll again (`IDLE_POLL_MS` at rest, `ACTIVE_POLL_MS` inside the gesture).
    pub next_poll_ms: u32,
    /// Coalescing tolerance for that poll.
    pub tolerance_ms: u32,
    pub open_charms: bool,
    pub open_start_preview: bool,
}

impl GestureStep {
    const IDLE: GestureStep = GestureStep { next_poll_ms: IDLE_POLL_MS, tolerance_ms: IDLE_TOLERANCE_MS, open_charms: false, open_start_preview: false };
}

/// The gesture's state: nothing, resting in a corner, armed and waiting for the slide, or open.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum HotCornerState {
    Idle,
    CornerDwell { corner: CornerKind, entered_ms: u64, start_y: i32 },
    ArmedSlide { corner: CornerKind, armed_ms: u64, start_y: i32 },
    Open,
}

/// The whole state machine: feed it a sample, get the step. Pure, so tests run on the host.
pub fn step(state: HotCornerState, s: &CornerSample) -> (HotCornerState, GestureStep) {
    if s.blocked() {
        return (Idle_step(), GestureStep::IDLE);
    }
    let (sx, step) = match state {
        HotCornerState::Idle => {
            // An edge with a monitor on the other side never fires: the pointer crossing between screens
            // would flicker Charms open on both.
            let shared = match s.corner() {
                Some(CornerKind::BottomLeft) => s.has_left_neighbor,
                Some(c) if c.side().0 == 1 => s.has_right_neighbor,
                _ => false,
            };
            match (s.corner(), shared) {
                (Some(corner), false) => (
                    HotCornerState::CornerDwell { corner, entered_ms: s.now_ms, start_y: s.y },
                    GestureStep { next_poll_ms: ACTIVE_POLL_MS, tolerance_ms: IDLE_TOLERANCE_MS, open_charms: false, open_start_preview: false },
                ),
                _ => (HotCornerState::Idle, GestureStep::IDLE),
            }
        }
        HotCornerState::CornerDwell { corner, entered_ms, start_y } => {
            if dwell_expired(corner, s) {
                return (HotCornerState::Idle, GestureStep::IDLE);
            }
            if s.now_ms - entered_ms >= CORNER_DWELL_MS {
                (
                    HotCornerState::ArmedSlide { corner, armed_ms: s.now_ms, start_y },
                    GestureStep { next_poll_ms: ACTIVE_POLL_MS, tolerance_ms: IDLE_TOLERANCE_MS, open_charms: false, open_start_preview: false },
                )
            } else {
                (HotCornerState::CornerDwell { corner, entered_ms, start_y }, GestureStep { next_poll_ms: ACTIVE_POLL_MS, tolerance_ms: IDLE_TOLERANCE_MS, open_charms: false, open_start_preview: false })
            }
        }
        HotCornerState::ArmedSlide { corner, armed_ms, start_y } => {
            if slide_expired(corner, armed_ms, s) {
                return (HotCornerState::Idle, GestureStep::IDLE);
            }
            // The slide: from the top-right (the X button's corner) the pointer must travel down at least
            // SLIDE_DY_DIP towards the center; from a bottom corner it must travel up.
            let down = corner.side().1 > 0; // bottom corners slide up; the top corner slides down
            let dy = if down { start_y - s.y } else { s.y - start_y };
            let toward_center = if down { dy >= s.px(SLIDE_DY_DIP) } else { dy >= s.px(SLIDE_DY_DIP) };
            if toward_center && still_on_edge(corner, s) {
                let open_start_preview = corner == CornerKind::BottomRight || corner == CornerKind::TopRight;
                (
                    HotCornerState::Open,
                    GestureStep { next_poll_ms: ACTIVE_POLL_MS, tolerance_ms: IDLE_TOLERANCE_MS, open_charms: true, open_start_preview },
                )
            } else {
                (
                    HotCornerState::ArmedSlide { corner, armed_ms, start_y },
                    GestureStep { next_poll_ms: ACTIVE_POLL_MS, tolerance_ms: IDLE_TOLERANCE_MS, open_charms: false, open_start_preview: false },
                )
            }
        }
        HotCornerState::Open => {
            // While open, the poll only watches for the pointer leaving the bar; the window closes itself.
            (HotCornerState::Open, GestureStep::IDLE)
        }
    };
    (sx, step)
}

/// Idle fallback used by the blocked branch.
fn Idle_step() -> HotCornerState {
    HotCornerState::Idle
}

/// The dwell holds only while the pointer stays inside the corner zone.
fn dwell_expired(corner: CornerKind, s: &CornerSample) -> bool {
    s.corner() != Some(corner) || !still_on_edge(corner, s)
}

/// The armed slide keeps its target only while the pointer hugs the edge and the gesture is young.
fn slide_expired(corner: CornerKind, armed_ms: u64, s: &CornerSample) -> bool {
    s.now_ms - armed_ms >= ACTIVE_MAX_MS || !still_on_edge(corner, s)
}

/// Whether the pointer is still within `EDGE_TOLERANCE_DIP` of the corner's vertical edge.
fn still_on_edge(corner: CornerKind, s: &CornerSample) -> bool {
    let (l, _, r, _) = s.monitor_rect;
    let tol = s.px(EDGE_TOLERANCE_DIP);
    match corner.side().0 {
        1 => r - s.x <= tol,
        _ => s.x - l <= tol,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A 1920x1080 monitor at scale 1.0 with the pointer free.
    fn sample(x: i32, y: i32) -> CornerSample {
        CornerSample {
            x,
            y,
            monitor_rect: (0, 0, 1920, 1080),
            has_right_neighbor: false,
            has_left_neighbor: false,
            lbutton_down: false,
            fullscreen_busy: false,
            remote_or_locked: false,
            idle_ms: 0,
            now_ms: 1000,
            scale: 1.0,
        }
    }

    #[test]
    fn dwell_without_slide_never_opens_the_x_corner() {
        // Resting on the maximized window's X button: dwell reaches armed, but without a vertical
        // slide it expires back to Idle and nothing opens.
        let mut st = HotCornerState::Idle;
        let mut t = 1000u64;
        for _ in 0..40 {
            let (next, g) = step(st, &sample(1919, 0, ).with_time(t));
            st = next;
            assert!(!g.open_charms, "a plain dwell on the X must not open Charms");
            t += ACTIVE_POLL_MS as u64;
        }
        assert_eq!(st, HotCornerState::ArmedSlide { corner: CornerKind::TopRight, armed_ms: 1192, start_y: 0 });
        // No slide: the 1500 ms guard returns it to Idle.
        let (st2, g2) = step(st, &sample(1919, 0).with_time(2700));
        assert_eq!(st2, HotCornerState::Idle);
        assert!(!g2.open_charms);
    }

    #[test]
    fn vertical_slide_from_the_x_corner_opens_charms() {
        let mut st = HotCornerState::Idle;
        let mut t = 1000u64;
        for _ in 0..13 {
            let (next, _) = step(st, &sample(1919, 0).with_time(t));
            st = next;
            t += ACTIVE_POLL_MS as u64;
        }
        assert!(matches!(st, HotCornerState::ArmedSlide { .. }));
        // The user slides down 30 px, more than the 24 DIP the gesture wants.
        let (st2, g2) = step(st, &sample(1912, 30).with_time(t));
        assert!(g2.open_charms, "the slide opens Charms");
        assert_eq!(st2, HotCornerState::Open);
    }

    #[test]
    fn lbutton_down_blocks_the_gesture() {
        let mut s = sample(1919, 0);
        s.lbutton_down = true;
        let (st, g) = step(HotCornerState::Idle, &s);
        assert_eq!(st, HotCornerState::Idle);
        assert!(!g.open_charms);
    }

    #[test]
    fn shared_right_edge_blocks_the_right_corners() {
        let mut s = sample(1919, 0);
        s.has_right_neighbor = true;
        let (st, g) = step(HotCornerState::Idle, &s);
        assert_eq!(st, HotCornerState::Idle);
        assert!(!g.open_charms);
    }

    #[test]
    fn fullscreen_busy_blocks_everything() {
        let mut s = sample(1919, 0);
        s.fullscreen_busy = true;
        let (st, g) = step(HotCornerState::Idle, &s);
        assert_eq!(st, HotCornerState::Idle);
        assert!(!g.open_charms);
    }

    #[test]
    fn idle_user_blocks_the_gesture() {
        let mut s = sample(1919, 0);
        s.idle_ms = 3000;
        let (st, g) = step(HotCornerState::Idle, &s);
        assert_eq!(st, HotCornerState::Idle);
        assert!(!g.open_charms);
    }

    #[test]
    fn remote_or_locked_blocks_the_gesture() {
        let mut s = sample(1919, 0);
        s.remote_or_locked = true;
        let (st, g) = step(HotCornerState::Idle, &s);
        assert_eq!(st, HotCornerState::Idle);
        assert!(!g.open_charms);
    }

    #[test]
    fn timeout_returns_to_the_idle_poll() {
        let mut st = HotCornerState::Idle;
        let mut t = 1000u64;
        for _ in 0..13 {
            let (next, _) = step(st, &sample(1919, 0).with_time(t));
            st = next;
            t += ACTIVE_POLL_MS as u64;
        }
        let (st2, g2) = step(st, &sample(1919, 0).with_time(1192 + ACTIVE_MAX_MS + 1));
        assert_eq!(st2, HotCornerState::Idle);
        assert_eq!(g2.next_poll_ms, IDLE_POLL_MS);
        assert_eq!(g2.tolerance_ms, IDLE_TOLERANCE_MS);
    }

    #[test]
    fn bottom_left_corner_uses_the_left_edge() {
        let s = sample(0, 1079);
        assert_eq!(s.corner(), Some(CornerKind::BottomLeft));
        let mut s2 = sample(0, 1079);
        s2.has_left_neighbor = true;
        let (st, g) = step(HotCornerState::Idle, &s2);
        assert_eq!(st, HotCornerState::Idle);
        assert!(!g.open_charms);
    }

    #[test]
    fn sliding_up_from_bottom_right_opens_too() {
        let mut st = HotCornerState::Idle;
        let mut t = 1000u64;
        for _ in 0..13 {
            let (next, _) = step(st, &sample(1919, 1079).with_time(t));
            st = next;
            t += ACTIVE_POLL_MS as u64;
        }
        let (st2, g2) = step(st, &sample(1910, 1049).with_time(t));
        assert!(g2.open_charms);
        assert_eq!(st2, HotCornerState::Open);
    }
}

/// Test helper: rewrite the timestamp of a sample.
trait WithTime {
    fn with_time(self, t: u64) -> CornerSample;
}

impl WithTime for CornerSample {
    fn with_time(mut self, t: u64) -> CornerSample {
        self.now_ms = t;
        self
    }
}
