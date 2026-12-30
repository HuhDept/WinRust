//! Paralaje dinámico 54° para Aero Glass en `WM_MOVE`.
//!
//! Calcula una fase de desplazamiento proyectando las coordenadas de ventana sobre
//! la diagonal 54° (`cos(54°)`, `sin(54°)`) y aplicando un factor de refracción.
//! Incluye presupuesto de frames para degradación graceful durante operaciones de
//! movimiento de ventana, sin `UpdateWindow` síncrono.

use std::f32::consts::PI;

/// Factor de refracción en cristal: 0.35 px desplazados por cada px de movimiento de ventana.
pub const REFRACTION_FACTOR: f32 = 0.35;

/// Período por defecto del patrón de paralaje en píxeles.
pub const DEFAULT_PATTERN_PERIOD_PX: f32 = 256.0;

/// Presupuesto de frame en ms antes de considerar sobrecarga.
pub const FRAME_BUDGET_MS: f32 = 8.0;

/// Límite de racha de frames sobre presupuesto antes de degradar.
pub const OVER_BUDGET_STREAK_LIMIT: u8 = 3;

/// Ángulo de reflexión diagonal en radianes (54°).
const PARALLAX_ANGLE_RAD: f32 = 54.0 * PI / 180.0;

// ——— Contexto de elegibilidad ———

/// Condiciones de entorno y GPU para habilitar el paralaje dinámico.
pub struct ParallaxContext {
    pub enabled: bool,
    pub tier2_gpu: bool,
    pub reduced_motion: bool,
    pub battery_saver: bool,
    pub remote_session: bool,
    pub drag_full_windows: bool,
}

/// Devuelve `true` solo cuando todas las condiciones están dadas para el paralaje.
pub fn parallax_allowed(ctx: &ParallaxContext) -> bool {
    ctx.enabled
        && ctx.tier2_gpu
        && !ctx.reduced_motion
        && !ctx.battery_saver
        && !ctx.remote_session
        && ctx.drag_full_windows
}

// ——— Cálculo de fase de paralaje ———

/// Proyecta `(window_x, window_y)` sobre la diagonal 54° (`cos(54°)`, `sin(54°)`),
/// escala por `REFRACTION_FACTOR` y envuelve con `.rem_euclid(period_px)`.
///
/// Funciona correctamente con coordenadas negativas (monitores secundarios).
pub fn compute_phase_px(window_x: i32, window_y: i32, period_px: f32) -> f32 {
    let cos54 = PARALLAX_ANGLE_RAD.cos();
    let sin54 = PARALLAX_ANGLE_RAD.sin();
    let projected = (window_x as f32 * cos54 + window_y as f32 * sin54) * REFRACTION_FACTOR;
    projected.rem_euclid(period_px)
}

// ——— Presupuesto de frames ———

/// Estado del presupuesto de presentación para `WM_MOVE`.
pub struct ParallaxBudget {
    /// Está dentro de `WM_ENTERSIZEMOVE` / `WM_EXITSIZEMOVE`.
    pub in_size_move: bool,
    /// Racha consecutiva de frames sobre presupuesto.
    pub over_budget_streak: u8,
    /// Degradado hasta salir del modo size-move.
    pub degraded_until_exit: bool,
    /// Último momento de presentación en ms.
    pub last_present_ms: u64,
    /// Pendiente de presentar un nuevo frame.
    pub dirty: bool,
}

impl Default for ParallaxBudget {
    fn default() -> Self {
        Self {
            in_size_move: false,
            over_budget_streak: 0,
            degraded_until_exit: false,
            last_present_ms: 0,
            dirty: false,
        }
    }
}

impl ParallaxBudget {
    /// Notifica entrada a `WM_ENTERSIZEMOVE`.
    pub fn on_enter_size_move(&mut self) {
        self.in_size_move = true;
        self.dirty = true;
        self.last_present_ms = 0;
    }

    /// Notifica salida de `WM_EXITSIZEMOVE`. Resetea degradación y racha.
    pub fn on_exit_size_move(&mut self) {
        self.in_size_move = false;
        self.degraded_until_exit = false;
        self.over_budget_streak = 0;
        self.dirty = false;
        self.last_present_ms = 0;
    }

    /// Notifica `WM_MOVE`. Devuelve `true` cuando ha transcurrido `>= 16 ms`
    /// desde la última presentación (cadencia VSync), nunca `UpdateWindow` síncrono.
    pub fn on_move(&mut self, now_ms: u64) -> bool {
        if !self.in_size_move {
            return false;
        }
        self.dirty = true;
        if self.last_present_ms == 0 {
            self.last_present_ms = now_ms;
            return true;
        }
        let elapsed = now_ms.saturating_sub(self.last_present_ms);
        if elapsed >= 16 {
            self.last_present_ms = now_ms;
            true
        } else {
            false
        }
    }

    /// Registra el tiempo de un frame. Si durante `in_size_move` excede
    /// `FRAME_BUDGET_MS`, incrementa la racha y degrada al llegar al límite.
    pub fn record_frame_ms(&mut self, frame_ms: f32) {
        if self.in_size_move && frame_ms > FRAME_BUDGET_MS {
            self.over_budget_streak = self.over_budget_streak.saturating_add(1);
            if self.over_budget_streak >= OVER_BUDGET_STREAK_LIMIT {
                self.degraded_until_exit = true;
            }
        }
    }

    /// Devuelve `true` si el paralaje está activo (permitido y no degradado).
    pub fn is_active(&self, ctx: &ParallaxContext) -> bool {
        parallax_allowed(ctx) && !self.degraded_until_exit
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn compute_phase_px_positive_coords_wraps_within_period() {
        let phase = compute_phase_px(100, 200, DEFAULT_PATTERN_PERIOD_PX);
        assert!(phase >= 0.0 && phase < DEFAULT_PATTERN_PERIOD_PX);
    }

    #[test]
    fn compute_phase_px_negative_coords_rem_euclid_wraps_positive() {
        let phase = compute_phase_px(-1920, 0, DEFAULT_PATTERN_PERIOD_PX);
        assert!(phase >= 0.0 && phase < DEFAULT_PATTERN_PERIOD_PX);
    }

    #[test]
    fn compute_phase_px_negative_and_positive_in_range() {
        let a = compute_phase_px(0, 0, DEFAULT_PATTERN_PERIOD_PX);
        let b = compute_phase_px(0, 256, DEFAULT_PATTERN_PERIOD_PX);
        assert!(a >= 0.0 && a < DEFAULT_PATTERN_PERIOD_PX);
        assert!(b >= 0.0 && b < DEFAULT_PATTERN_PERIOD_PX);
    }

    #[test]
    fn parallax_allowed_requires_all_flags() {
        let base = ParallaxContext {
            enabled: true,
            tier2_gpu: true,
            reduced_motion: false,
            battery_saver: false,
            remote_session: false,
            drag_full_windows: true,
        };
        assert!(parallax_allowed(&base));

        let mut ctx = base;
        ctx.enabled = false;
        assert!(!parallax_allowed(&ctx));

        let mut ctx = base;
        ctx.tier2_gpu = false;
        assert!(!parallax_allowed(&ctx));

        let mut ctx = base;
        ctx.reduced_motion = true;
        assert!(!parallax_allowed(&ctx));

        let mut ctx = base;
        ctx.battery_saver = true;
        assert!(!parallax_allowed(&ctx));

        let mut ctx = base;
        ctx.remote_session = true;
        assert!(!parallax_allowed(&ctx));

        let mut ctx = base;
        ctx.drag_full_windows = false;
        assert!(!parallax_allowed(&ctx));
    }

    #[test]
    fn parallax_budget_degrades_after_three_over_budget_frames() {
        let mut budget = ParallaxBudget::default();
        budget.on_enter_size_move();
        assert!(!budget.degraded_until_exit);

        budget.record_frame_ms(9.0);
        budget.record_frame_ms(9.0);
        assert!(!budget.degraded_until_exit);
        assert_eq!(budget.over_budget_streak, 2);

        budget.record_frame_ms(9.0);
        assert!(budget.degraded_until_exit);
        assert_eq!(budget.over_budget_streak, 3);
    }

    #[test]
    fn parallax_budget_restores_on_exit_size_move() {
        let mut budget = ParallaxBudget::default();
        budget.on_enter_size_move();
        budget.record_frame_ms(9.0);
        budget.record_frame_ms(9.0);
        budget.record_frame_ms(9.0);
        assert!(budget.degraded_until_exit);

        budget.on_exit_size_move();
        assert!(!budget.in_size_move);
        assert!(!budget.degraded_until_exit);
        assert_eq!(budget.over_budget_streak, 0);
        assert!(!budget.dirty);
    }

    #[test]
    fn parallax_budget_on_move_coalesces_to_16ms() {
        let mut budget = ParallaxBudget::default();
        budget.on_enter_size_move();

        assert!(budget.on_move(0));
        assert!(!budget.on_move(10));
        assert!(budget.on_move(26));
    }
}
