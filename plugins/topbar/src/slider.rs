//! The quick-panel sliders' arithmetic, on its own so the rules can be tested without Windows.

/// Active travel range of a slider thumb's center in client pixels: `left` at 0% spanning `len` to 100%.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Span {
    pub(crate) left: f32,
    pub(crate) len: f32,
}

impl Span {
    pub(crate) fn new(left: f32, len: f32) -> Self {
        Self { left, len: len.max(0.0) }
    }

    /// Active track span inside a non-Oxid slider row `[left, right]` with left/right insets.
    pub(crate) fn track(left: i32, right: i32, left_inset: i32, right_inset: i32) -> Self {
        let l = left + left_inset;
        let r = (right - right_inset).max(l);
        Self::new(l as f32, (r - l) as f32)
    }

    /// Where the middle of an Oxid slider's knob goes on a line from `left` to `right`; `k`: the scale.
    pub(crate) fn line(left: i32, right: i32, k: f32) -> Self {
        let knob = winrust_common::drop::SLIDER[0].0 * k;
        Self::new(left as f32 + knob / 2.0, (right - left) as f32 - knob)
    }

    /// Thumb center x in client pixels for a normalized fraction in `0.0..=1.0`.
    pub(crate) fn thumb_x(self, frac: f32) -> f32 {
        self.left + self.len * frac.clamp(0.0, 1.0)
    }

    /// Rounded integer client x of the thumb center for a normalized fraction in `0.0..=1.0`.
    pub(crate) fn thumb_px(self, frac: f32) -> i32 {
        self.thumb_x(frac).round() as i32
    }

    /// Normalized fraction in `0.0..=1.0` for pointer client coordinate `x`.
    pub(crate) fn frac_at(self, x: i32) -> f32 {
        ((x as f32 - self.left) / self.len.max(1.0)).clamp(0.0, 1.0)
    }
}

/// Drawn geometry of a non-Oxid track slider at a given fraction.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct TrackDraw {
    pub(crate) left: i32,
    pub(crate) right: i32,
    pub(crate) thumb_x: i32,
}

/// Computes the drawn track ends and rounded thumb center x for a non-Oxid slider at `frac`.
pub(crate) fn track_draw(span: Span, frac: f32) -> TrackDraw {
    TrackDraw { left: span.left as i32, right: (span.left + span.len) as i32, thumb_x: span.thumb_px(frac) }
}

/// The brightness a pointer at `x` picks on `span`, and the level to write when it
/// differs from `last` (the one shown): a drag takes effect as it moves, not only when the button comes up (#558).
pub(crate) fn brightness_at(last: i32, x: i32, span: Span) -> (i32, Option<i32>) {
    let v = ((span.frac_at(x) * 100.0).round() as i32).max(1); // never 0: a black screen could not be dragged back
    (v, (v != last).then_some(v))
}

/// Muting leaves the endpoint level intact. Compare clicks with the thumb at zero
/// so pressing it preserves that level for unmute.
pub(crate) fn shown_volume((level, muted): (i32, bool)) -> i32 {
    if muted { 0 } else { level.clamp(0, 100) }
}

/// The volume a pointer at `x` picks on `span`, and the level to write only when it
/// differs from `last` so fast drags avoid redundant audio endpoint COM calls (#1128).
pub(crate) fn volume_at(last: i32, x: i32, span: Span) -> (i32, Option<i32>) {
    let v = (span.frac_at(x) * 100.0).round() as i32;
    (v, (v != last).then_some(v))
}

#[cfg(test)]
mod tests {
    use super::{Span, brightness_at, shown_volume, track_draw, volume_at};

    #[test]
    fn a_brightness_drag_takes_effect_as_it_moves() {
        let s = Span::new(0.0, 100.0);
        assert_eq!(brightness_at(-1, 50, s), (50, Some(50))); // first press: the level under the pointer
        assert_eq!(brightness_at(50, 75, s), (75, Some(75))); // moved: written at once (#558)
        assert_eq!(brightness_at(75, 75, s), (75, None)); // same level: nothing to write
        assert_eq!(brightness_at(75, -20, s), (1, Some(1))); // left of the track: never 0
        assert_eq!(brightness_at(1, -20, s), (1, None)); // already at minimum: no extra write
        assert_eq!(brightness_at(75, 500, s), (100, Some(100)));
        assert_eq!(brightness_at(-1, 0, Span::new(0.0, 0.0)), (1, Some(1))); // a 0 px track must not divide by zero
        // rounding avoids float-floor drift (e.g. (29.0f32 / 100.0 * 100.0) as i32 == 28)
        assert_eq!(brightness_at(29, 29, s), (29, None));
        assert_eq!(brightness_at(50, 75, Span::new(0.0, 200.0)), (38, Some(38)));
    }

    #[test]
    fn pressing_the_muted_thumb_preserves_the_saved_level() {
        let s = Span::track(64, 296, 10, 56);
        let shown = shown_volume((60, true));
        assert_eq!(shown, 0);
        assert_eq!(volume_at(shown, s.thumb_px(0.0), s), (0, None));
        // Moving to the saved level must still issue a write to unmute.
        assert_eq!(volume_at(shown, s.thumb_px(0.6), s), (60, Some(60)));
        assert_eq!(volume_at(shown_volume((60, false)), s.thumb_px(0.6), s), (60, None));
    }

    #[test]
    fn a_volume_drag_skips_unchanged_levels() {
        let s = Span::new(0.0, 100.0);
        assert_eq!(volume_at(-1, 50, s), (50, Some(50)));
        assert_eq!(volume_at(50, 50, s), (50, None));
        assert_eq!(volume_at(50, 75, Span::new(0.0, 200.0)), (38, Some(38))); // rounded to nearest percent
        assert_eq!(volume_at(38, -20, s), (0, Some(0)));
        assert_eq!(volume_at(0, 500, s), (100, Some(100)));
        assert_eq!(volume_at(-1, 0, Span::new(0.0, 0.0)), (0, Some(0)));
    }

    #[test]
    fn drawn_track_and_line_thumbs_round_trip_without_extra_writes() {
        // Non-Oxid Quick Settings volume track at 96 DPI: row 64..296, insets 10 and 10+46 -> 74..240 (len 166)
        let vol_span = Span::track(64, 296, 10, 56);
        assert_eq!(vol_span, Span::new(74.0, 166.0));
        for v in 0..=100 {
            let drawn = track_draw(vol_span, v as f32 / 100.0);
            assert_eq!(volume_at(v, drawn.thumb_x, vol_span), (v, None), "volume {v}% at x={}", drawn.thumb_x);
        }

        // Non-Oxid Quick Settings brightness track at 96 DPI: row 64..336 -> 74..280 (len 206)
        let bright_span = Span::track(64, 336, 10, 56);
        assert_eq!(bright_span, Span::new(74.0, 206.0));
        for v in 1..=100 {
            let drawn = track_draw(bright_span, v as f32 / 100.0);
            assert_eq!(brightness_at(v, drawn.thumb_x, bright_span), (v, None), "brightness {v}% at x={}", drawn.thumb_x);
        }

        // Oxid's line at different scales
        for (l, r, k) in [(52, 394, 1.0), (60, 294, 1.25), (61, 480, 2.0)] {
            let span = Span::line(l, r, k);
            assert!(span.thumb_x(0.0) - 18.5 * k >= l as f32 && span.thumb_x(1.0) + 18.5 * k <= r as f32);
            for v in 0..=100 {
                let x = span.thumb_px(v as f32 / 100.0);
                assert_eq!(volume_at(v, x, span), (v, None), "line vol {v}%");
                if v >= 1 {
                    assert_eq!(brightness_at(v, x, span), (v, None), "line bright {v}%");
                }
            }
        }
    }
}
