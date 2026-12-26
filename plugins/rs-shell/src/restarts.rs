//! How often a program that keeps dying is started again.
use std::time::{Duration, Instant};

/// So many starts are allowed within `WINDOW`; rare crashes do not add up.
const MAX: u32 = 3;
const WINDOW: Duration = Duration::from_secs(120);
/// How long the desktop is left alone after that.
pub(crate) const PAUSE: Duration = Duration::from_secs(300);
/// How long a surface (topbar or desktop) must stay continuously absent before a respawn is attempted.
/// Measuring elapsed time instead of loop ticks keeps the 1 s pre-handoff poll from burning through
/// `Restarts` in 8 s while a freshly installed unsigned exe is scanned on first start.
pub(crate) const MISS_WAIT: Duration = Duration::from_secs(6);

pub(crate) struct MissTimer { since: Option<Instant> }

impl MissTimer {
    pub(crate) fn new() -> Self { Self { since: None } }

    /// Records whether the surface is currently missing at `now`. Returns `true` once it has stayed
    /// continuously absent for at least `MISS_WAIT` and resets the timer for the next attempt.
    pub(crate) fn due(&mut self, missing: bool, now: Instant) -> bool {
        if !missing {
            self.since = None;
            return false;
        }
        let first = *self.since.get_or_insert(now);
        if now.duration_since(first) >= MISS_WAIT {
            self.since = None;
            true
        } else {
            false
        }
    }

    pub(crate) fn reset(&mut self) { self.since = None; }
}

pub(crate) struct Restarts { starts: u32, since: Instant }

impl Restarts {
    pub(crate) fn new(now: Instant) -> Self { Self { starts: 0, since: now } }

    /// Counts one more start, failed ones too; false = it keeps dying, do not start it.
    pub(crate) fn allow(&mut self, now: Instant) -> bool {
        if now.duration_since(self.since) > WINDOW { *self = Self::new(now); }
        self.starts += 1;
        self.starts <= MAX
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn three_starts_in_two_minutes_and_then_no_more() {
        let t = Instant::now();
        let at = |s| t + Duration::from_secs(s);
        let mut r = Restarts::new(t);
        assert!([6, 12, 18].into_iter().all(|s| r.allow(at(s))));
        assert!(!r.allow(at(24)));
        assert!(r.allow(at(121)), "a new window: counted from the start");
    }

    #[test]
    fn rare_crashes_never_stop_it() {
        let t = Instant::now();
        let mut r = Restarts::new(t);
        assert!((1..20).all(|i| r.allow(t + Duration::from_secs(i * 60 * 10))));
    }

    #[test]
    fn miss_timer_waits_full_grace_even_at_one_second_poll() {
        let t = Instant::now();
        let at = |s| t + Duration::from_secs(s);
        let mut m = MissTimer::new();
        // 1 s pre-handoff ticks: must not fire before MISS_WAIT (6 s) has elapsed since first miss.
        for s in 1..=6 {
            assert!(!m.due(true, at(s)), "must not trigger at {s}s");
        }
        assert!(m.due(true, at(7)), "triggers after 6 s continuous absence");
        // Resets after firing so the next attempt waits another full window.
        assert!(!m.due(true, at(8)));
        // Returning briefly clears the absence window.
        assert!(!m.due(false, at(9)));
        for s in 10..=15 {
            assert!(!m.due(true, at(s)));
        }
        assert!(m.due(true, at(16)));
    }
}
