//! Braided phosphor dot-matrix oscilloscope ported from Hex (MIT License).
//! Source: https://github.com/anomalyco/hex (src/rune_hud/dot_scope.rs, scope.rs)

mod auto_level;
pub(crate) mod spring;
mod trace;

use std::f32::consts::TAU;

use auto_level::AutoLevel;
use spring::{FADE, MORPH, Spring};
use trace::{Envelope, SPATIAL, STEP, Scan, Trace, Voice, pass_position, smoothstep};

pub(crate) const COLS: usize = 43;
pub(crate) const ROWS: usize = 9;
pub(crate) const PITCH: f32 = 2.6;
pub(crate) const RECORDING_W: f32 = 112.0;
pub(crate) const PROCESSING_W: f32 = 76.0;
pub(crate) const PILL_H: f32 = 26.0;

const SAMPLES_PER_COLUMN: usize = 3;
const SAMPLES: usize = (COLS - 1) * SAMPLES_PER_COLUMN + 1;
const START_WIDTH: f32 = 30.0;
const ENTER: f32 = 0.42;
const PHOSPHOR_HEAD: f32 = 0.15;
const PHOSPHOR: f32 = 0.6;
const BREATH_PERIOD: f32 = 5.5;
const WORK_HELIX: f32 = 2.6;
const FLOW_SPACING: f32 = 0.7;
const CARRIER_REST: f32 = 0.14;
const HELIX_CYCLES: f32 = 1.6;
const HISTORY_SPEED: f32 = 150.0;
const SHIMMER_PASS: f32 = 0.55;
const SHIMMER: f32 = 1.0;

/// Warm amber-orange phosphor palette (sRGB 0..1).
pub(crate) const RECORDING_BASE: [f32; 3] = [1.0, 0.54, 0.08];
pub(crate) const RECORDING_CORE: [f32; 3] = [1.0, 0.80, 0.36];
pub(crate) const PROCESSING_BASE: [f32; 3] = [0.95, 0.46, 0.10];
pub(crate) const PROCESSING_CORE: [f32; 3] = [1.0, 0.72, 0.30];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum Phase {
    Idle,
    Recording,
    Processing,
}

#[derive(Debug, Clone, Copy)]
pub(crate) struct Frame {
    pub(crate) width: f32,
    pub(crate) presence: f32,
    pub(crate) processing: f32,
    pub(crate) glow: f32,
}

pub(crate) struct Scope {
    phase: Phase,
    elapsed: f32,
    flow_offset: f32,
    flow_turn: f32,
    auto: AutoLevel,
    voices: [Voice; 2],
    traces: [Trace; 2],
    live: f32,
    carrier: f32,
    time: f32,
    steps: u64,
    pending: f32,
    head: [[f32; COLS * ROWS]; 2],
    tail: [[f32; COLS * ROWS]; 2],
    ys: [[f32; SAMPLES]; 2],
    brightness: [[f32; SAMPLES]; 2],
    grid: f32,
    width: Spring,
    cool: Spring,
    pub(crate) dots: [[f32; 2]; COLS * ROWS],
}

impl Scope {
    pub(crate) fn new() -> Self {
        Self::with_auto(AutoLevel::default())
    }

    fn with_auto(auto: AutoLevel) -> Self {
        Self {
            phase: Phase::Idle,
            elapsed: 0.0,
            flow_offset: 0.0,
            flow_turn: 0.0,
            auto,
            voices: [Voice::default(); 2],
            traces: [Trace::new([0.1, 1.7, 3.3, 4.6]), Trace::new([2.4, 0.6, 5.1, 1.9])],
            live: 0.0,
            carrier: 0.0,
            time: 0.0,
            steps: 0,
            pending: 0.0,
            head: [[0.0; COLS * ROWS]; 2],
            tail: [[0.0; COLS * ROWS]; 2],
            ys: [[0.0; SAMPLES]; 2],
            brightness: [[0.0; SAMPLES]; 2],
            grid: 0.0,
            width: Spring::at(START_WIDTH),
            cool: Spring::at(0.0),
            dots: [[0.0, 0.0]; COLS * ROWS],
        }
    }

    pub(crate) fn set_phase(&mut self, next: Phase) {
        if self.phase == next {
            return;
        }
        match next {
            Phase::Recording => {
                if self.phase == Phase::Idle {
                    let auto = self.auto;
                    *self = Self::with_auto(auto);
                }
                self.phase = Phase::Recording;
                self.elapsed = 0.0;
            }
            Phase::Processing => {
                self.flow_offset = -self.width.x / 2.0 - 4.0;
                self.phase = Phase::Processing;
                self.elapsed = 0.0;
            }
            Phase::Idle => {
                let auto = self.auto;
                *self = Self::with_auto(auto);
            }
        }
    }

    pub(crate) fn step(&mut self, dt: f32, loudness_db: f32) -> Frame {
        if self.phase == Phase::Idle {
            return Frame { width: RECORDING_W, presence: 0.0, processing: 0.0, glow: 0.0 };
        }
        self.pending += dt.clamp(0.0, 0.25);
        while self.pending >= STEP {
            self.pending -= STEP;
            self.step_fixed(loudness_db);
        }
        Frame {
            width: self.width.x.max(PILL_H),
            presence: self.grid,
            processing: self.cool.x.clamp(0.0, 1.0),
            glow: (self.traces[0].glow + self.traces[1].glow) * 0.5,
        }
    }

    fn flow_spacing() -> f32 { FLOW_SPACING * PROCESSING_W }
    fn flow_speed() -> f32 { Self::flow_spacing() / (2.0 * SHIMMER_PASS) }
    fn flow_turn_hz(&self) -> f32 { Self::flow_speed() * HELIX_CYCLES / self.width.x.max(1.0) }

    fn step_fixed(&mut self, loudness_db: f32) {
        let h = STEP;
        let recording = self.phase == Phase::Recording;
        let level = if recording { self.auto.step(loudness_db, h).clamp(0.0, 1.0) } else { 0.0 };
        self.voices[0].step(level, h);
        self.voices[1].step(level * 0.85, h);
        let live_target = if recording { 1.0 } else { 0.0 };
        self.live += (live_target - self.live) * (1.0 - (-h / 0.55).exp());
        for (trace, voice) in self.traces.iter_mut().zip(&self.voices) {
            trace.tick(voice, self.live, h);
        }
        let energy = self.voices[0].energy.max(self.voices[1].energy);
        let working = self.phase == Phase::Processing;
        self.flow_turn += ((if working { 1.0 } else { 0.0 }) - self.flow_turn) * (1.0 - (-h / 0.25).exp());
        if working {
            self.flow_offset += Self::flow_speed() * h;
        }
        let rest = CARRIER_REST + 0.22 * energy;
        let turn = rest + (self.flow_turn_hz() - rest) * self.flow_turn;
        self.carrier = (self.carrier + h * TAU * turn) % TAU;

        let target_w = if recording { RECORDING_W } else { PROCESSING_W };
        let target_cool = if working { 1.0 } else { 0.0 };
        self.width.step_to(target_w, MORPH, h);
        self.cool.step_to(target_cool, FADE, h);

        self.elapsed += h;
        self.time += h;
        self.steps += 1;
        if self.steps.is_multiple_of(2) {
            self.beam(2.0 * h);
        }
    }

    fn scan(&self, width: f32) -> Scan {
        let e = self.elapsed;
        if self.phase == Phase::Processing {
            let enter = smoothstep(0.0, 0.35, e);
            Scan {
                helix: 1.0 + (WORK_HELIX - 1.0) * enter,
                grid: 1.0,
                envelope: Envelope::Work {
                    offset: self.flow_offset,
                    spacing: Self::flow_spacing(),
                    head: 2.5 * smoothstep(0.05, 0.3, e) * SHIMMER,
                    swell: 0.9 * enter,
                },
            }
        } else {
            Scan {
                helix: 1.0,
                grid: (e / 0.3).min(1.0),
                envelope: Envelope::Enter {
                    reach: (width / 2.0 + 12.0) * pass_position(e / ENTER),
                    head: 2.8 * (1.0 - smoothstep(0.08, ENTER, e)),
                    unfold: smoothstep(0.0, 0.1, e),
                },
            }
        }
    }

    fn beam(&mut self, hb: f32) {
        let width = self.width.x.max(PILL_H);
        let scan = self.scan(width);
        self.grid = scan.grid;
        let mid = (ROWS as f32 - 1.0) / 2.0;
        let half = mid - 0.55;
        let breath = 0.5 + 0.5 * (self.time * TAU / BREATH_PERIOD).sin();
        let rest = (0.55 + 0.35 * breath) * (0.4 + 0.6 * self.live) * scan.helix;
        let half_width = width / 2.0;

        for k in 0..2 {
            let trace = &self.traces[k];
            let sign = if k == 0 { 1.0 } else { -1.0 };
            let ys = &mut self.ys[k];
            let brightness = &mut self.brightness[k];
            for s in 0..SAMPLES {
                let x = (s as f32 / SAMPLES_PER_COLUMN as f32 - (COLS as f32 - 1.0) / 2.0) * PITCH;
                if x.abs() > half_width {
                    ys[s] = mid;
                    brightness[s] = 0.0;
                    continue;
                }
                let (amplitude, bright, swell) = scan.at(x);
                let own = x.abs();
                let xn = (x + half_width) / width;
                let ends = smoothstep(-half_width + 3.0, -half_width + 17.0, x)
                    .min(smoothstep(-half_width + 3.0, -half_width + 17.0, -x));
                let reach = 1.0 - 0.8 * smoothstep(14.0, half_width, own);
                let delay = own / HISTORY_SPEED;
                let a = trace.past(delay, 0);
                let mut spread = 0.0;
                for (c, (spatial, phase)) in SPATIAL.iter().zip(trace.phases).enumerate() {
                    spread += trace.past(delay, 1 + c) * (TAU * spatial * xn - phase).sin();
                }
                let helix = (rest + swell + half * 0.55 * a * reach)
                    * (TAU * HELIX_CYCLES * xn - self.carrier).sin();
                let y = half * ((helix + half * 0.7 * spread * reach) / half).tanh() * ends * amplitude;
                ys[s] = mid - sign * y;
                let spatial = (0.3 + 0.7 * (a * 1.8).min(1.0)) * (0.45 + 0.55 * ends);
                brightness[s] = spatial * amplitude + 0.36 * (bright - amplitude).max(0.0);
            }
            for s in 0..SAMPLES {
                let slope = (ys[(s + 1).min(SAMPLES - 1)] - ys[s.saturating_sub(1)])
                    * SAMPLES_PER_COLUMN as f32
                    / 2.0;
                brightness[s] *= 1.0 - 0.55 + 0.55 / (1.0 + 0.22 * slope * slope).sqrt();
            }
        }

        let head_keep = (-hb / PHOSPHOR_HEAD).exp();
        let tail_keep = (-hb / PHOSPHOR).exp();
        let dx = 1.0 / SAMPLES_PER_COLUMN as f32;
        for i in 0..COLS {
            let s0 = i.saturating_sub(3) * SAMPLES_PER_COLUMN;
            let s1 = ((i + 3) * SAMPLES_PER_COLUMN).min(SAMPLES - 1);
            for j in 0..ROWS {
                let n = j * COLS + i;
                let (mut now, mut total) = (0.0, 0.0);
                let mut lit = [0.0; 2];
                for (k, lit) in lit.iter_mut().enumerate() {
                    let ys = &self.ys[k];
                    let mut best = f32::MAX;
                    let mut nearest = i * SAMPLES_PER_COLUMN;
                    for s in s0..s1 {
                        let ay = ys[s];
                        let dy = ys[s + 1] - ay;
                        let px = i as f32 - s as f32 * dx;
                        let py = j as f32 - ay;
                        let t = ((px * dx + py * dy) / (dx * dx + dy * dy)).clamp(0.0, 1.0);
                        let (ex, ey) = (px - t * dx, py - t * dy);
                        let d2 = ex * ex + ey * ey;
                        if d2 < best {
                            best = d2;
                            nearest = s;
                        }
                    }
                    let b = self.brightness[k][nearest];
                    let on_beam = (-best / 0.25).exp();
                    let instant = (on_beam + 0.5 * (-best.sqrt() / 0.8).exp()).min(1.2) * b;
                    let core = on_beam * b;
                    let head = &mut self.head[k][n];
                    *head = (*head * head_keep).max(core);
                    let tail = &mut self.tail[k][n];
                    *tail = (*tail * tail_keep).max(core);
                    let light = instant.max(*head).max(0.55 * *tail);
                    *lit = light;
                    now += instant;
                    total += light;
                }
                let power = 1.0 - (1.0 - lit[0].min(1.0)) * (1.0 - lit[1].min(1.0));
                self.dots[n] = [power.clamp(0.0, 1.0), (now / total.max(1e-4)).min(1.0)];
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scope_reacts_to_voice_and_morphs_for_processing() {
        let mut scope = Scope::new();
        scope.set_phase(Phase::Recording);
        for _ in 0..90 {
            scope.step(1.0 / 60.0, -24.0);
        }
        let lit: f32 = scope.dots.iter().map(|d| d[0]).sum();
        assert!(lit > 20.0, "expected active braided trace on speech, got {lit}");

        scope.set_phase(Phase::Processing);
        let mut f = Frame { width: RECORDING_W, presence: 1.0, processing: 0.0, glow: 0.0 };
        for _ in 0..90 {
            f = scope.step(1.0 / 60.0, -120.0);
        }
        assert!((f.width - PROCESSING_W).abs() < 2.0, "expected narrowed processing width, got {}", f.width);
        assert!(f.processing > 0.9);
    }
}
