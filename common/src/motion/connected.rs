//! Connected page-transition sampling and per-era duration presets.

/// Axis-aligned rectangle in logical units.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct RectF {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

/// One connected transition from a source rect to a target rect with alpha crossfade.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct ConnectedTransition {
    pub from: RectF,
    pub to: RectF,
    pub from_alpha: f32,
    pub to_alpha: f32,
}

/// Samples position, size and opacity at normalized `t`, clamped to `[0.0, 1.0]`.
pub fn sample_connected(tr: &ConnectedTransition, t: f32) -> (RectF, f32) {
    let t = t.clamp(0.0, 1.0);
    let rect = RectF {
        x: tr.from.x + (tr.to.x - tr.from.x) * t,
        y: tr.from.y + (tr.to.y - tr.from.y) * t,
        w: tr.from.w + (tr.to.w - tr.from.w) * t,
        h: tr.from.h + (tr.to.h - tr.from.h) * t,
    };
    let alpha = tr.from_alpha + (tr.to_alpha - tr.from_alpha) * t;
    (rect, alpha)
}

/// Duration presets per era: XP `0 ms`, Win7 glow fade `150 ms`, Win8 `367 ms`, Win11 `167 ms`.
pub fn era_transition_ms(is_xp: bool, is_win7: bool, is_win8: bool) -> u32 {
    if is_xp {
        0
    } else if is_win7 {
        150
    } else if is_win8 {
        367
    } else {
        167
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn sample_connected_clamps_and_interpolates() {
        let tr = ConnectedTransition {
            from: RectF { x: 0.0, y: 0.0, w: 100.0, h: 50.0 },
            to: RectF { x: 200.0, y: 100.0, w: 300.0, h: 150.0 },
            from_alpha: 0.0,
            to_alpha: 1.0,
        };
        let (r, a) = sample_connected(&tr, 0.0);
        assert_eq!((r.x, r.y, r.w, r.h), (0.0, 0.0, 100.0, 50.0));
        assert_eq!(a, 0.0);
        let (r, a) = sample_connected(&tr, 0.5);
        assert!((r.x - 100.0).abs() < 1e-4);
        assert!((r.y - 50.0).abs() < 1e-4);
        assert!((r.w - 200.0).abs() < 1e-4);
        assert!((r.h - 100.0).abs() < 1e-4);
        assert_eq!(a, 0.5);
        let (r, a) = sample_connected(&tr, 1.0);
        assert_eq!((r.x, r.y, r.w, r.h), (200.0, 100.0, 300.0, 150.0));
        assert_eq!(a, 1.0);
    }

    #[test]
    fn sample_connected_clamps_out_of_range() {
        let tr = ConnectedTransition {
            from: RectF { x: 0.0, y: 0.0, w: 10.0, h: 10.0 },
            to: RectF { x: 10.0, y: 10.0, w: 20.0, h: 20.0 },
            from_alpha: 0.0,
            to_alpha: 1.0,
        };
        let (_, a) = sample_connected(&tr, -0.5);
        assert_eq!(a, 0.0);
        let (_, a) = sample_connected(&tr, 2.0);
        assert_eq!(a, 1.0);
    }

    #[test]
    fn era_transition_ms_presets() {
        assert_eq!(era_transition_ms(true, false, false), 0);
        assert_eq!(era_transition_ms(false, true, false), 150);
        assert_eq!(era_transition_ms(false, false, true), 367);
        assert_eq!(era_transition_ms(false, false, false), 167);
    }
}
