//! Pure animation policy and a single coalesced timer scheduler for Live Tiles (host-testable).

/// Current phase of a tile's flip/peek animation.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TileAnimPhase {
    Idle,
    FlipOut(f32),
    FlipIn(f32),
    PeekSlide(f32),
}

/// Global animation policy. Any brake active disables animations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TileAnimPolicy {
    pub enabled: bool,
    pub reduced_motion: bool,
    pub battery_saver: bool,
    pub remote_session: bool,
    pub high_contrast: bool,
    pub fullscreen_busy: bool,
    pub visible: bool,
}

/// Returns false when any brake is active or when `!enabled || !visible`.
pub fn animations_allowed(p: &TileAnimPolicy) -> bool {
    p.enabled
        && p.visible
        && !p.reduced_motion
        && !p.battery_saver
        && !p.remote_session
        && !p.high_contrast
        && !p.fullscreen_busy
}

/// Single coalesced timer for the whole grid. Staggered flips >= 5000 ms apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct TileScheduler {
    last_flip_ms: i64,
    next_index: usize,
    interval_ms: i64,
}

impl Default for TileScheduler {
    fn default() -> Self {
        Self::new()
    }
}

impl TileScheduler {
    pub fn new() -> Self {
        Self { last_flip_ms: 0, next_index: 0, interval_ms: 5000 }
    }

    /// Call when the menu is hidden: forget pending animation state.
    pub fn reset(&mut self) {
        self.last_flip_ms = 0;
        self.next_index = 0;
    }

    /// Advance one tick. Returns (needs_repaint, animating_tile_index).
    pub fn step(&mut self, now_ms: i64, policy: &TileAnimPolicy, tile_count: usize) -> (bool, Option<usize>) {
        if tile_count == 0 || !animations_allowed(policy) {
            return (false, None);
        }
        let due = now_ms.saturating_sub(self.last_flip_ms) >= self.interval_ms;
        if !due {
            return (false, None);
        }
        let idx = self.next_index % tile_count;
        self.next_index = (self.next_index + 1) % tile_count;
        self.last_flip_ms = now_ms;
        (true, Some(idx))
    }

    pub fn interval_ms(self) -> i64 {
        self.interval_ms
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn blocked() -> TileAnimPolicy {
        TileAnimPolicy { enabled: true, reduced_motion: true, battery_saver: false, remote_session: false, high_contrast: false, fullscreen_busy: false, visible: true }
    }

    #[test]
    fn animations_disallowed_for_each_brake() {
        let bases = [
            ("reduced_motion", TileAnimPolicy { reduced_motion: true, ..default_policy() }),
            ("battery_saver", TileAnimPolicy { battery_saver: true, ..default_policy() }),
            ("remote_session", TileAnimPolicy { remote_session: true, ..default_policy() }),
            ("high_contrast", TileAnimPolicy { high_contrast: true, ..default_policy() }),
            ("fullscreen_busy", TileAnimPolicy { fullscreen_busy: true, ..default_policy() }),
            ("!visible", TileAnimPolicy { visible: false, ..default_policy() }),
            ("!enabled", TileAnimPolicy { enabled: false, ..default_policy() }),
        ];
        for (name, p) in bases {
            assert!(!animations_allowed(&p), "animations must be disallowed for {name}");
        }
        assert!(animations_allowed(&default_policy()));
    }

    #[test]
    fn scheduler_staggers_flips_at_least_5000_ms() {
        let mut s = TileScheduler::new();
        let p = default_policy();
        let (r0, i0) = s.step(0, &p, 3);
        assert!(r0);
        assert_eq!(i0, Some(0));
        let (r1, _) = s.step(4999, &p, 3);
        assert!(!r1, "flip too soon after previous");
        let (r2, i2) = s.step(5000, &p, 3);
        assert!(r2);
        assert_eq!(i2, Some(1));
    }

    #[test]
    fn reset_forgets_pending_animation() {
        let mut s = TileScheduler::new();
        let p = default_policy();
        let (r, _) = s.step(0, &p, 3);
        assert!(r);
        s.reset();
        let (r2, _) = s.step(100, &p, 3);
        assert!(!r2, "after reset at 100ms no flip should be due yet");
    }

    fn default_policy() -> TileAnimPolicy {
        TileAnimPolicy { enabled: true, reduced_motion: false, battery_saver: false, remote_session: false, high_contrast: false, fullscreen_busy: false, visible: true }
    }
}
