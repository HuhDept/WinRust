//! Flip 3D card placement and slot computation.
//! Recycles up to MAX_VISIBLE_CARDS DWM thumbnails dynamically while rotating.

use super::backend::Flip3dActiveBackend;

/// Maximum number of visible cards (bounded to 8..10 live DWM thumbnails recycled).
pub const MAX_VISIBLE_CARDS: usize = 9;

/// Placement of a single Flip 3D card.
#[derive(Debug, Clone, Copy)]
pub struct FlipCardPlacement {
    pub window_index: usize,
    pub slot: usize,
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
    pub opacity: u8,
    pub skew_deg: f32,
}

/// Computes up to `MAX_VISIBLE_CARDS` card placements ordered back-to-front
/// with circular recycling around `active_idx`.
///
/// - `DwmCascade25D`: staggered diagonal cascade, `skew_deg = 0.0`.
/// - `WgcPerspective3D`: tilted perspective, `skew_deg = 22.0`.
pub fn compute_flip3d_slots(
    total_windows: usize,
    active_idx: usize,
    monitor_w: i32,
    monitor_h: i32,
    active_backend: Flip3dActiveBackend,
) -> Vec<FlipCardPlacement> {
    if total_windows == 0 {
        return Vec::new();
    }

    let active_idx = active_idx % total_windows;
    let visible = total_windows.min(MAX_VISIBLE_CARDS);
    let skew = match active_backend {
        Flip3dActiveBackend::WgcPerspective3D { .. } => 22.0f32,
        Flip3dActiveBackend::DwmCascade25D => 0.0f32,
    };

    let card_w = (monitor_w as f32 * 0.55) as i32;
    let card_h = (monitor_h as f32 * 0.70) as i32;
    let center_x = monitor_w / 2;
    let center_y = monitor_h / 2;

    let mut placements: Vec<FlipCardPlacement> = Vec::with_capacity(visible);

    for offset in 0..visible {
        // back-to-front order: furthest first
        let window_index = (active_idx.wrapping_add(offset)) % total_windows;
        let slot = offset;

        // diagonal cascade: recede into the distance
        let x = center_x - card_w / 2 + (offset as i32 * 40);
        let y = center_y - card_h / 2 + (offset as i32 * 30);
        let w = card_w - (offset as i32 * 8);
        let h = card_h - (offset as i32 * 6);
        let opacity = (255u8.saturating_sub(offset as u8 * 25)).clamp(40, 255);

        placements.push(FlipCardPlacement {
            window_index,
            slot,
            x,
            y,
            w: w.max(60),
            h: h.max(60),
            opacity,
            skew_deg: skew,
        });
    }

    placements
}
