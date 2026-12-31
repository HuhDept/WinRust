//! Transfer speed for the progress dialog: bytes over the last few seconds, smoothed, instead of the average since the
//! job began (which lags far behind a network link that speeds up or slows down).
use std::collections::VecDeque;

const WINDOW: f64 = 4.0; // seconds of history the speed is read from
const SMOOTH: f64 = 0.35; // weight of the newest reading

#[derive(Default)]
pub(super) struct Rate {
    samples: VecDeque<(f64, u64)>, // (active seconds, bytes done)
    smooth: f64,
}

impl Rate {
    /// Records the reading at `secs` / `bytes` and returns the speed in bytes per second.
    pub(super) fn update(&mut self, secs: f64, bytes: u64) -> u64 {
        if self.samples.back().is_some_and(|&(t, _)| secs <= t) { return self.smooth as u64; } // a second reader got here first
        if self.samples.back().is_some_and(|&(_, b)| bytes < b) {
            *self = Rate::default(); // the counter went back (a retried file): start over
        }
        self.samples.push_back((secs, bytes));
        while self.samples.len() > 2 && self.samples[1].0 <= secs - WINDOW {
            self.samples.pop_front();
        }
        let (t0, b0) = self.samples[0];
        if secs - t0 < 0.3 { return self.smooth as u64; }
        let now = (bytes - b0) as f64 / (secs - t0);
        self.smooth = if self.smooth == 0.0 { now } else { self.smooth + (now - self.smooth) * SMOOTH };
        self.smooth as u64
    }
}

#[cfg(test)]
mod tests {
    use super::Rate;

    #[test]
    fn follows_a_change_of_speed_not_the_lifetime_average() {
        let mut r = Rate::default();
        let mut bytes = 0u64;
        for s in 1..=20 { bytes += 100_000_000; r.update(s as f64 * 0.5, bytes); } // 200 MB/s for 10 s
        let mut last = 0;
        for s in 1..=20 { bytes += 1_000_000; last = r.update(5.0 + 5.0 + s as f64 * 0.5, bytes); } // then 2 MB/s
        let average = bytes as f64 / 20.0;
        assert!(last < 10_000_000, "speed {last} should have fallen to about 2 MB/s");
        assert!((last as f64) < average / 5.0);
    }

    #[test]
    fn steady_speed_is_read_exactly_and_a_stall_reads_zero() {
        let mut r = Rate::default();
        let mut last = 0;
        for s in 1..=10 { last = r.update(s as f64, s * 5_000_000); }
        assert!((4_900_000..=5_100_000).contains(&last), "{last}");
        for s in 11..=40 { last = r.update(s as f64, 50_000_000); }
        assert!(last < 100_000, "{last}");
    }

    #[test]
    fn counters_going_back_start_over() {
        let mut r = Rate::default();
        r.update(1.0, 1000);
        r.update(2.0, 2000);
        assert_eq!(r.update(3.0, 500), 0);
    }
}
