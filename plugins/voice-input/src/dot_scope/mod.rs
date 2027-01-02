//! Braided phosphor dot-matrix oscilloscope ported from Hex (MIT License).
//! Source: https://github.com/anomalyco/hex (src/rune_hud/dot_scope.rs, scope.rs)

pub(crate) mod spring;

use std::f32::consts::TAU;

pub(crate) const COLS: usize = 43;
pub(crate) const ROWS: usize = 9;
pub(crate) const PITCH: f32 = 3.1;
pub(crate) const RECORDING_W: f32 = 148.0;
pub(crate) const PROCESSING_W: f32 = 100.0;
pub(crate) const PILL_H: f32 = 36.0;

const STEP_DT: f32 = 1.0 / 240.0;
const BASE_HISTORY_HZ: f32 = 150.0;
const RESPONSE_HZ: f32 = 6.5;
const RELEASE_S: f32 = 0.15;
const BRAID_SPEED: f32 = 1.0;
const HELIX_CYCLES: f32 = 1.6;
const PHOSPHOR: f32 = 0.6;
const SHIMMER_PASS: f32 = 0.55;
const SHIMMER: f32 = 1.0;

/// Warm amber-orange CRT phosphor palette (sRGB 0..1).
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

struct Voice {
    env: f32,
    phase: f32,
    braid: f32,
    history: [f32; COLS],
    head: usize,
    tick: f32,
}

impl Voice {
    fn new() -> Self {
        Self { env: 0.0, phase: 0.0, braid: 0.0, history: [0.0; COLS], head: 0, tick: 0.0 }
    }

    fn reset(&mut self) {
        *self = Self::new();
    }

    fn step(&mut self, dt: f32, loudness: f32) {
        let target = loudness.clamp(0.0, 1.0);
        let rate = if target > self.env {
            RESPONSE_HZ * 3.0
        } else {
            1.0 / RELEASE_S
        };
        self.env += (target - self.env) * (1.0 - (-dt * rate).exp());
        self.phase = (self.phase + dt * (1.8 + 4.8 * self.env)) % TAU;
        self.braid = (self.braid + dt * BRAID_SPEED * (0.9 + 1.4 * self.env)) % TAU;

        self.tick += dt * BASE_HISTORY_HZ;
        while self.tick >= 1.0 {
            self.tick -= 1.0;
            self.head = (self.head + 1) % COLS;
            self.history[self.head] = self.env;
        }
    }

    fn column_energy(&self, col: usize, center: f32) -> f32 {
        let dist = ((col as f32 - center).abs()).round() as usize;
        let idx = (self.head + COLS - (dist % COLS)) % COLS;
        self.history[idx]
    }
}

pub(crate) struct Scope {
    phase: Phase,
    voice: Voice,
    width_spring: spring::Spring,
    proc_spring: spring::Spring,
    work_t: f32,
    work_mix: f32,
    accum: f32,
    pub(crate) dots: [[f32; 2]; COLS * ROWS],
}

impl Scope {
    pub(crate) fn new() -> Self {
        Self {
            phase: Phase::Idle,
            voice: Voice::new(),
            width_spring: spring::Spring::new(RECORDING_W),
            proc_spring: spring::Spring::new(0.0),
            work_t: 0.0,
            work_mix: 0.0,
            accum: 0.0,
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
                    self.voice.reset();
                    self.dots.fill([0.0, 0.0]);
                    self.width_spring.snap(RECORDING_W);
                    self.proc_spring.snap(0.0);
                    self.work_mix = 0.0;
                }
                self.width_spring.set_target(RECORDING_W);
                self.proc_spring.set_target(0.0);
            }
            Phase::Processing => {
                self.width_spring.set_target(PROCESSING_W);
                self.proc_spring.set_target(1.0);
            }
            Phase::Idle => {
                self.voice.reset();
                self.dots.fill([0.0, 0.0]);
                self.work_mix = 0.0;
            }
        }
        self.phase = next;
    }

    pub(crate) fn step(&mut self, dt: f32, loudness: f32) -> Frame {
        let dt = dt.clamp(0.0, 0.05);
        self.width_spring.step(dt, spring::Spec::MORPH);
        self.proc_spring.step(dt, spring::Spec::MORPH);

        self.accum += dt;
        let mut steps = 0;
        while self.accum >= STEP_DT && steps < 16 {
            self.accum -= STEP_DT;
            self.step_fixed(loudness);
            steps += 1;
        }

        let processing = self.proc_spring.value().clamp(0.0, 1.0);
        let glow = (0.35 + 0.65 * self.voice.env).max(0.45 * processing);
        Frame {
            width: self.width_spring.value().clamp(PROCESSING_W * 0.85, RECORDING_W * 1.08),
            presence: if self.phase == Phase::Idle { 0.0 } else { 1.0 },
            processing,
            glow,
        }
    }

    fn step_fixed(&mut self, loudness: f32) {
        let input = if self.phase == Phase::Recording { loudness } else { 0.0 };
        self.voice.step(STEP_DT, input);

        let target_work = if self.phase == Phase::Processing { 1.0 } else { 0.0 };
        self.work_mix += (target_work - self.work_mix) * (1.0 - (-STEP_DT * 9.0).exp());
        self.work_t = (self.work_t + STEP_DT) % 100.0;

        let decay = (-STEP_DT / (0.04 + 0.14 * PHOSPHOR)).exp();
        let fresh_decay = (-STEP_DT / 0.055).exp();
        let half_c = (COLS as f32 - 1.0) * 0.5;
        let half_r = (ROWS as f32 - 1.0) * 0.5;

        let shimmer_x = ((self.work_t / SHIMMER_PASS) % 1.45) - 0.22;

        for row in 0..ROWS {
            let yn = (row as f32 - half_r) / half_r.max(1.0);
            for col in 0..COLS {
                let u = col as f32 / (COLS - 1) as f32;
                let xn = (col as f32 - half_c) / half_c.max(1.0);
                let edge_fade = (1.0 - (xn * xn).powf(2.2)).clamp(0.0, 1.0);

                // Recording: braided double-helix oscilloscope strands driven by speech history.
                let col_e = self.voice.column_energy(col, half_c);
                let amp = (0.14 + 0.82 * col_e.powf(0.75)) * (0.28 + 0.72 * edge_fade);
                let theta = xn * HELIX_CYCLES * std::f32::consts::PI;
                let y_a = amp * (theta + self.voice.braid).sin();
                let y_b = amp * (-theta + self.voice.braid * 1.13 + 1.05).sin();
                let y_c = amp * 0.55 * (theta * 1.7 - self.voice.phase).sin();

                let sigma = 0.26 + 0.16 * col_e;
                let inv_2s2 = 0.5 / (sigma * sigma);
                let d_a = (-(yn - y_a).powi(2) * inv_2s2).exp();
                let d_b = (-(yn - y_b).powi(2) * inv_2s2).exp();
                let d_c = 0.55 * (-(yn - y_c).powi(2) * inv_2s2).exp();
                let voice_p = (d_a.max(d_b).max(d_c)) * (0.22 + 0.88 * col_e.powf(0.55)) * edge_fade;

                // Processing: warm amber scanning wave across the narrowed pill.
                let scan_dist = (u - shimmer_x).abs();
                let scan_band = (-scan_dist * scan_dist / 0.018).exp();
                let wave_y = 0.36 * (xn * 4.2 - self.work_t * 5.2).sin();
                let wave_band = (-(yn - wave_y).powi(2) / 0.22).exp();
                let work_p = ((0.18 + 0.82 * scan_band * SHIMMER) * wave_band * edge_fade).clamp(0.0, 1.0);

                let target_p = voice_p * (1.0 - self.work_mix) + work_p * self.work_mix;
                let idx = row * COLS + col;
                let [prev_p, prev_f] = self.dots[idx];
                let power = if target_p >= prev_p {
                    target_p
                } else {
                    (prev_p * decay).max(target_p)
                };
                let fresh = if target_p > prev_p + 0.02 {
                    1.0
                } else {
                    (prev_f * fresh_decay).clamp(0.0, 1.0)
                };
                self.dots[idx] = [power.clamp(0.0, 1.0), fresh];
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
        let quiet = scope.step(1.0 / 60.0, 0.0);
        assert_eq!(quiet.presence, 1.0);
        for _ in 0..20 {
            scope.step(1.0 / 60.0, 0.85);
        }
        let max_power = scope.dots.iter().map(|d| d[0]).fold(0.0f32, f32::max);
        assert!(max_power > 0.5, "expected bright dots on loud voice, got {max_power}");

        scope.set_phase(Phase::Processing);
        let mut f = Frame { width: RECORDING_W, presence: 1.0, processing: 0.0, glow: 0.0 };
        for _ in 0..90 {
            f = scope.step(1.0 / 60.0, 0.0);
        }
        assert!((f.width - PROCESSING_W).abs() < 2.0, "expected narrowed processing width, got {}", f.width);
        assert!(f.processing > 0.9);
    }
}
