//! Scheduler-driven coalesced animation timeline with 0% CPU at rest.

use super::curve::Easing;

/// Motion brakes: when any is true, every animation collapses to `0 ms`.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct MotionGate {
    pub reduced_motion: bool,
    pub battery_saver: bool,
    pub remote_session: bool,
    pub high_contrast: bool,
    pub instant_override: bool,
}

/// Effective duration in ms. Guaranteed `0 ms` when any brake of `gate` is `true`.
pub fn effective_duration_ms(base_ms: u32, gate: &MotionGate) -> u32 {
    if gate.reduced_motion || gate.battery_saver || gate.remote_session || gate.high_contrast || gate.instant_override {
        0
    } else {
        base_ms
    }
}

/// Opaque animation track identifier.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Hash, Default)]
pub struct TrackId(pub u32);

/// One in-flight interpolation segment.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct TimelineTrack {
    pub id: TrackId,
    pub from: f32,
    pub to: f32,
    pub start_ms: u64,
    pub duration_ms: u32,
}

/// Coalesced timeline. Zero active tracks ⇒ timer fully disarmed → 0% CPU at rest.
#[derive(Clone, Default)]
pub struct CoalescedTimeline {
    tracks: Vec<TimelineTrack>,
}

impl CoalescedTimeline {
    /// Returns `true` while at least one track is in flight.
    pub fn is_armed(&self) -> bool {
        !self.tracks.is_empty()
    }

    /// Starts (or replaces) the track for `id`. When effective duration is `0`, completes
    /// instantly and returns `to` without inserting an active track.
    pub fn start_track(&mut self, id: TrackId, from: f32, to: f32, now_ms: u64, base_ms: u32, gate: &MotionGate) -> f32 {
        let duration = effective_duration_ms(base_ms, gate);
        self.tracks.retain(|t| t.id != id);
        if duration == 0 {
            return to;
        }
        self.tracks.push(TimelineTrack { id, from, to, start_ms: now_ms, duration_ms: duration });
        from
    }

    /// Evaluates easing at `now_ms`, removes finished tracks, returns updated `(id, value)` pairs.
    pub fn step(&mut self, now_ms: u64) -> Vec<(TrackId, f32)> {
        let mut out: Vec<(TrackId, f32)> = Vec::new();
        self.tracks.retain_mut(|t| {
            let elapsed = now_ms.saturating_sub(t.start_ms);
            let progress = if elapsed >= t.duration_ms as u64 { 1.0f32 } else {
                Easing::Linear.sample(elapsed as f32 / t.duration_ms as f32)
            };
            let value = t.from + (t.to - t.from) * progress;
            out.push((t.id, value));
            elapsed < t.duration_ms as u64
        });
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn gate(flags: (bool, bool, bool, bool, bool)) -> MotionGate {
        MotionGate { reduced_motion: flags.0, battery_saver: flags.1, remote_session: flags.2, high_contrast: flags.3, instant_override: flags.4 }
    }

    #[test]
    fn starts_unarmed_and_disarms_after_completion() {
        let tl = CoalescedTimeline::default();
        assert!(!tl.is_armed());
        let mut tl = tl;
        assert!(!tl.is_armed());
        tl.start_track(TrackId(1), 0.0, 1.0, 0, 200, &gate((false, false, false, false, false)));
        assert!(tl.is_armed());
        tl.step(300);
        assert!(!tl.is_armed());
    }

    #[test]
    fn any_gate_flag_collapses_to_zero_ms() {
        for gate in [
            gate((true, false, false, false, false)),
            gate((false, true, false, false, false)),
            gate((false, false, true, false, false)),
            gate((false, false, false, true, false)),
            gate((false, false, false, false, true)),
        ] {
            assert_eq!(effective_duration_ms(500, &gate), 0);
            let mut tl = CoalescedTimeline::default();
            let v = tl.start_track(TrackId(1), 0.0, 1.0, 0, 500, &gate);
            assert_eq!(v, 1.0, "instant completion returns target");
            assert!(!tl.is_armed(), "no active track when duration is 0");
        }
    }

    #[test]
    fn step_evaluates_and_removes_finished_tracks() {
        let mut tl = CoalescedTimeline::default();
        tl.start_track(TrackId(1), 0.0, 10.0, 0, 100, &gate((false, false, false, false, false)));
        let v0 = tl.step(0);
        assert_eq!(v0, vec![(TrackId(1), 0.0)]);
        let v50 = tl.step(50);
        assert!((v50[0].1 - 5.0).abs() < 1e-4, "mid={:?}", v50);
        let v100 = tl.step(100);
        assert_eq!(v100, vec![(TrackId(1), 10.0)]);
        assert!(!tl.is_armed());
        let empty = tl.step(200);
        assert!(empty.is_empty());
    }
}
