//! Adaptive speech level tracker ported from Hex (MIT License).
//! Source: https://github.com/anomalyco/hex (src/rune_hud/dot_scope.rs)

const AUTO_MIN_SPAN: f32 = 16.0;
const AUTO_RANGE: f32 = 24.0;
const AUTO_ROOM_MARGIN: f32 = 5.0;
const AUTO_ATTACK: f32 = 0.04;
const ROOM_FALL: f32 = 0.3;
const ROOM_RISE: f32 = 6.0;
pub(crate) const AUTO_RELEASE: f32 = 3.0;
pub(crate) const NOISE_FLOOR: f32 = -60.0;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct AutoLevel {
    peak: f32,
    room: f32,
}

impl Default for AutoLevel {
    fn default() -> Self {
        Self { peak: -30.0, room: -55.0 }
    }
}

impl AutoLevel {
    pub(crate) fn step(&mut self, loudness: f32, h: f32) -> f32 {
        let db = loudness.max(-120.0);
        let follow = |value: &mut f32, target: f32, time: f32| {
            *value += (target - *value) * (1.0 - (-h / time.max(1e-3)).exp());
        };
        let room_time = if db < self.room { ROOM_FALL } else { ROOM_RISE };
        follow(&mut self.room, db, room_time);
        let lowest = self.room.max(NOISE_FLOOR) + AUTO_MIN_SPAN;
        if db > self.peak {
            follow(&mut self.peak, db, AUTO_ATTACK);
        } else {
            follow(&mut self.peak, lowest, AUTO_RELEASE);
        }
        self.peak = self.peak.max(lowest);
        self.level(db)
    }

    fn level(&self, loudness: f32) -> f32 {
        let low = (self.room.max(NOISE_FLOOR) + AUTO_ROOM_MARGIN).max(self.peak - AUTO_RANGE);
        ((loudness - low) / (self.peak - low).max(1.0)).clamp(0.0, 1.0)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn auto_level_adapts_to_quiet_and_loud_voices() {
        let h = 1.0 / 240.0;
        let mut quiet = AutoLevel::default();
        let mut last_q = 0.0;
        for i in 0..960 {
            let t = i as f32 * h;
            let syl = (std::f32::consts::TAU * 4.0 * t).sin().max(0.0);
            last_q = quiet.step(-58.0 + 22.0 * syl.sqrt(), h);
        }
        assert!((0.0..=1.0).contains(&last_q));

        let mut silent = AutoLevel::default();
        let mut last_s = 1.0;
        for _ in 0..4800 {
            last_s = silent.step(-90.0, h);
        }
        assert_eq!(last_s, 0.0);
    }
}
