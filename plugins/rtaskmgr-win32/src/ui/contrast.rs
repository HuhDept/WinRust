//! Text colours that stay readable on tinted cells and selected rows.
use super::Rgb;

impl Rgb {
    #[cfg(test)]
    fn contrast(self, bg: Rgb) -> f32 { winrust_common::ui::ratio(self.c(), bg.c()) }

    pub fn readable_on(self, bg: Rgb) -> Rgb {
        Self::from_color(winrust_common::ui::legible(self.c(), bg.c(), super::tok::surface::TEXT_TARGET))
    }
}

#[cfg(test)]
mod tests {
    use super::super::{heat, theme};
    use super::*;

    #[test]
    fn contrast_follows_wcag() {
        let (black, white) = (Rgb(0, 0, 0), Rgb(255, 255, 255));
        assert!((black.contrast(white) - 21.0).abs() < 0.01);
        assert_eq!(white.contrast(black), black.contrast(white));
        assert_eq!(white.contrast(white), 1.0);
    }

    #[test]
    fn secondary_text_is_readable_on_every_heat_and_row_colour() {
        for dark in [true, false] {
            let th = theme(dark);
            let mut backs = vec![th.bg, th.hover, th.sel];
            for load in 0..=100 {
                let h = heat(&th, load as f64, 100.0);
                backs.extend([h, h.lerp(th.text, 0.04), h.lerp(th.text, 0.07)]);
            }
            for bg in backs {
                for c in [th.dim, th.warn, th.bad] {
                    let got = c.readable_on(bg);
                    assert!(got.contrast(bg) >= 4.5, "dark={dark} {c:?} on {bg:?}: {got:?}");
                }
            }
        }
    }

    #[test]
    fn a_readable_colour_is_left_alone() {
        let th = theme(true);
        assert_eq!(th.dim.readable_on(th.bg), th.dim);
    }
}
