//! Reveal spotlight (Win10 Fluent) y rectángulos sucios para InvalidateRect.

/// Radio del spotlight en DIP (píxeles independientes de dispositivo).
pub const REVEAL_RADIUS_DIP: f32 = 120.0;
/// Grosor del borde del reveal en DIP.
pub const REVEAL_BORDER_DIP: f32 = 2.0;

/// Contexto que decide si el reveal está permitido.
#[derive(Clone, Copy, Debug)]
pub struct RevealContext {
    pub enabled: bool,
    pub tier2_gpu: bool,
    pub reduced_motion: bool,
    pub battery_saver: bool,
    pub remote_session: bool,
    pub high_contrast: bool,
}

/// Devuelve `true` solo si el reveal puede renderizarse.
pub fn reveal_allowed(ctx: &RevealContext) -> bool {
    ctx.enabled
        && ctx.tier2_gpu
        && !ctx.reduced_motion
        && !ctx.battery_saver
        && !ctx.remote_session
        && !ctx.high_contrast
}

/// Rectángulo sucio (dirty rect) para `InvalidateRect(..., FALSE)`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DirtyRect {
    pub left: i32,
    pub top: i32,
    pub right: i32,
    pub bottom: i32,
}

impl DirtyRect {
    pub fn union(a: DirtyRect, b: DirtyRect) -> DirtyRect {
        DirtyRect {
            left: a.left.min(b.left),
            top: a.top.min(b.top),
            right: a.right.max(b.right),
            bottom: a.bottom.max(b.bottom),
        }
    }
}

/// Estado de seguimiento del cursor del reveal.
pub struct RevealState {
    cursor: Option<(i32, i32)>,
    last_rect: Option<DirtyRect>,
    tracking_leave: bool,
}

impl Default for RevealState {
    fn default() -> Self {
        Self::new()
    }
}

impl RevealState {
    pub fn new() -> Self {
        Self {
            cursor: None,
            last_rect: None,
            tracking_leave: false,
        }
    }

    /// Calcula el rectángulo del spotlight en `(x, y)` con `radius_px`,
    /// lo une con `last_rect` y reporta si se necesita armar `TrackMouseEvent(TME_LEAVE)`.
    pub fn on_mouse_move(&mut self, x: i32, y: i32, radius_px: i32) -> (Option<DirtyRect>, bool) {
        let rect = spotlight_rect(x, y, radius_px);
        let dirty = match self.last_rect {
            Some(last) => Some(DirtyRect::union(last, rect)),
            None => Some(rect),
        };
        self.cursor = Some((x, y));
        self.last_rect = dirty;
        let needs_leave = !self.tracking_leave;
        if needs_leave {
            self.tracking_leave = true;
        }
        (dirty, needs_leave)
    }

    /// Limpia el cursor y el seguimiento de `WM_MOUSELEAVE`; retorna el último
    /// rectángulo sucio para borrar brillos fantasma.
    pub fn on_mouse_leave(&mut self) -> Option<DirtyRect> {
        self.cursor = None;
        self.tracking_leave = false;
        let last = self.last_rect;
        self.last_rect = None;
        last
    }

    pub fn cursor(&self) -> Option<(i32, i32)> {
        self.cursor
    }
}

/// Rectángulo del spotlight centrado en `(x, y)` con `radius_px`.
fn spotlight_rect(x: i32, y: i32, radius_px: i32) -> DirtyRect {
    let half = radius_px / 2;
    DirtyRect {
        left: x - half,
        top: y - half,
        right: x + half,
        bottom: y + half,
    }
}

/// Atenuación radial suave del borde en `0.0..=1.0`.
pub fn border_intensity_at(px: f32, py: f32, cx: f32, cy: f32, radius: f32) -> f32 {
    let dx = px - cx;
    let dy = py - cy;
    let dist = (dx * dx + dy * dy).sqrt();
    if dist >= radius {
        return 0.0;
    }
    let t = 1.0 - dist / radius;
    // Suavizado cosine para atenuación radial suave.
    let smooth = (1.0 - (t * std::f32::consts::PI).cos()) / 2.0;
    smooth.clamp(0.0, 1.0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reveal_allowed_all_brakes() {
        let base = RevealContext {
            enabled: true,
            tier2_gpu: true,
            reduced_motion: false,
            battery_saver: false,
            remote_session: false,
            high_contrast: false,
        };
        assert!(reveal_allowed(&base));

        let mut ctx = base;
        ctx.enabled = false;
        assert!(!reveal_allowed(&ctx));
        let mut ctx = base;
        ctx.tier2_gpu = false;
        assert!(!reveal_allowed(&ctx));
        let mut ctx = base;
        ctx.reduced_motion = true;
        assert!(!reveal_allowed(&ctx));
        let mut ctx = base;
        ctx.battery_saver = true;
        assert!(!reveal_allowed(&ctx));
        let mut ctx = base;
        ctx.remote_session = true;
        assert!(!reveal_allowed(&ctx));
        let mut ctx = base;
        ctx.high_contrast = true;
        assert!(!reveal_allowed(&ctx));
    }

    #[test]
    fn dirty_rect_union_on_mouse_move() {
        let mut state = RevealState::new();
        let (dirty, needs_leave) = state.on_mouse_move(100, 100, 40);
        assert!(needs_leave);
        assert_eq!(
            dirty,
            Some(DirtyRect {
                left: 80,
                top: 80,
                right: 120,
                bottom: 120
            })
        );

        // Segundo movimiento: unión con el anterior.
        let (dirty2, needs_leave2) = state.on_mouse_move(130, 100, 40);
        assert!(!needs_leave2);
        assert_eq!(
            dirty2,
            Some(DirtyRect {
                left: 80,
                top: 80,
                right: 150,
                bottom: 120
            })
        );
    }

    #[test]
    fn mouse_leave_clears_without_ghost_glow() {
        let mut state = RevealState::new();
        let _ = state.on_mouse_move(50, 50, 20);
        assert!(state.cursor().is_some());

        let last = state.on_mouse_leave();
        assert!(last.is_some());
        assert!(state.cursor().is_none());
        // Segundo leave no devuelve rectángulo ni deja brillos fantasma.
        assert!(state.on_mouse_leave().is_none());
    }

    #[test]
    fn border_intensity_range() {
        assert!((border_intensity_at(0.0, 0.0, 0.0, 0.0, 10.0) - 1.0).abs() < 1e-4);
        assert!((border_intensity_at(10.0, 0.0, 0.0, 0.0, 10.0) - 0.0).abs() < 1e-4);
        let mid = border_intensity_at(5.0, 0.0, 0.0, 0.0, 10.0);
        assert!(mid > 0.0 && mid < 1.0);
        assert!(border_intensity_at(100.0, 100.0, 0.0, 0.0, 10.0) == 0.0);
    }
}
