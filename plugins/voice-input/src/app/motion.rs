use std::time::{Duration, Instant};
use crate::theme::{BUTTON, EXPANDED};

const DURATION: Duration = Duration::from_millis(260);

pub(super) struct Motion {
    from: f32,
    target: f32,
    started: Option<Instant>,
}

impl Motion {
    pub(super) const fn new() -> Self {
        Self { from: BUTTON as f32, target: BUTTON as f32, started: None }
    }

    pub(super) fn aim(&mut self, expanded: bool, now: Instant) {
        let target = if expanded { EXPANDED } else { BUTTON } as f32;
        if self.target != target {
            self.from = self.width(now);
            self.target = target;
            self.started = Some(now);
        }
    }

    pub(super) fn width(&self, now: Instant) -> f32 {
        let Some(start) = self.started else { return self.target; };
        let t = (now.duration_since(start).as_secs_f32() / DURATION.as_secs_f32()).clamp(0.0, 1.0);
        let ease = t * t * (3.0 - 2.0 * t);
        self.from + (self.target - self.from) * ease
    }

    pub(super) fn running(&self, now: Instant) -> bool {
        self.started.is_some_and(|start| now.duration_since(start) < DURATION)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expands_and_reverses_without_jumping() {
        let now = Instant::now();
        let mut motion = Motion::new();
        motion.aim(true, now);
        assert_eq!(motion.width(now), BUTTON as f32);
        let mid = now + DURATION / 2;
        let width = motion.width(mid);
        assert!(width > BUTTON as f32 && width < EXPANDED as f32);
        motion.aim(false, mid);
        assert_eq!(motion.width(mid), width);
        assert_eq!(motion.width(mid + DURATION), BUTTON as f32);
        assert!(!motion.running(mid + DURATION));
    }
}
