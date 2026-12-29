//! Contrast for opaque Settings surfaces. Win32 COLORREF stores red in the low byte.
use super::*;

fn luminance(c: u32) -> f32 {
    static LINEAR: std::sync::OnceLock<[f32; 256]> = std::sync::OnceLock::new();
    let tab = LINEAR.get_or_init(|| std::array::from_fn(|i| {
        let x = i as f32 / 255.0;
        if x <= 0.04045 { x / 12.92 } else { ((x + 0.055) / 1.055).powf(2.4) }
    }));
    let ch = |shift: u32| tab[((c >> shift) & 255) as usize];
    0.2126 * ch(0) + 0.7152 * ch(8) + 0.0722 * ch(16)
}

pub fn ratio(a: u32, b: u32) -> f32 {
    let (x, y) = (luminance(a), luminance(b));
    (x.max(y) + 0.05) / (x.min(y) + 0.05)
}

pub fn legible(ink: u32, bg: u32, min: f32) -> u32 {
    if ratio(ink, bg) >= min { return ink; }
    let end = if luminance(bg) > 0.179 { 0 } else { 0xffffff };
    let (mut lo, mut hi) = (0, 256);
    while hi - lo > 1 {
        let m = (hi + lo) / 2;
        if ratio(mix(ink, end, m as f32 / 256.0), bg) >= min { hi = m; } else { lo = m; }
    }
    mix(ink, end, hi as f32 / 256.0)
}

impl Theme {
    pub fn group(&self) -> u32 {
        if self.contrast { self.bg } else if self.light { 0xffffff }
        else { mix(if self.themed { self.card } else { self.bg }, self.fg, surface::GROUP) }
    }

    pub fn field(&self) -> u32 {
        mix(self.group(), self.fg, if self.light { surface::FIELD_LIGHT } else { surface::FIELD_DARK })
    }

    /// Raise dark prompts above the page, with a recessed input inside.
    pub fn banner(&self) -> u32 {
        if self.light || self.contrast { return self.group(); }
        mix(self.group(), self.fg, surface::BANNER_DARK)
    }

    pub fn banner_field(&self) -> u32 {
        if self.light || self.contrast { self.field() } else { self.group() }
    }

    pub fn track(&self) -> u32 {
        legible(mix(self.group(), self.fg, 0.37), mix(self.group(), self.fg, 0.06), surface::CONTROL_TARGET)
    }

    pub fn readable(mut self) -> Self {
        let field = self.field();
        let hover = mix(field, self.fg, surface::OPTION_HOVER);
        self.fg = legible(self.fg, hover, surface::TEXT_TARGET);
        self.dim = legible(self.dim, field, surface::TEXT_TARGET);
        self.accent = legible(self.accent, field, surface::TEXT_TARGET);
        self.on_accent = if ratio(self.bg, self.accent) > ratio(self.on_accent, self.accent) { self.bg } else { legible(self.on_accent, self.accent, surface::TEXT_TARGET) };
        self.good = legible(self.good, field, surface::TEXT_TARGET);
        self.bad = legible(self.bad, field, surface::TEXT_TARGET);
        self.warn = legible(self.warn, field, surface::TEXT_TARGET);
        self
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::style::{ALL, PALS, Style};

    #[test]
    fn wcag_primary_colors_and_text_thresholds() {
        assert!((ratio(0, 0xffffff) - 21.0).abs() < 0.01);
        assert!(ratio(0x777777, 0xffffff) < 4.5);
        assert!(ratio(0x767676, 0xffffff) > 4.5);
        assert!((luminance(rgb(255, 0, 0)) - 0.2126).abs() < 0.001);
    }

    #[test]
    fn raised_prompts_keep_the_old_light_and_high_contrast_surfaces() {
        for style in [Style::Win11Light,Style::Win11Dark] {
            let pal = &PALS[ALL.iter().position(|&s| s == style).unwrap()];
            let mut t = theme_for(pal,style,None,pal.bg);
            if t.light {
                assert_eq!(t.banner(),t.group());
                assert_eq!(t.banner_field(),t.field());
            } else {
                assert!(luminance(t.banner()) > luminance(t.group()));
                assert!(luminance(t.banner_field()) < luminance(t.banner()));
            }
            for fg in [t.fg,t.bad] {
                let adjusted = legible(fg,t.banner(),surface::TEXT_TARGET);
                assert!(ratio(adjusted,t.banner()) >= 4.5);
            }
            t.contrast = true;
            assert_eq!(t.banner(),t.bg);
            assert_eq!(t.banner_field(),t.field());
        }
    }

    #[test]
    fn window_edge_is_quieter_than_a_separator_unless_contrast_is_enabled() {
        for style in [Style::Normal, Style::Win11Dark, Style::Win11Light] {
            let pal = &PALS[ALL.iter().position(|&s| s == style).unwrap()];
            let mut t = theme_for(pal, style, None, pal.bg);
            let edge = ratio(frame_color(&t), t.bg);
            assert!(edge > 1.0 && edge < ratio(t.sep, t.bg), "{style:?} {edge}");
            t.contrast = true;
            assert_eq!(frame_color(&t), t.fg);
        }
    }

    #[test]
    fn form_text_and_control_states_have_contrast() {
        for style in [Style::Normal, Style::Win11Dark, Style::Win11Light] {
            let pal = &PALS[ALL.iter().position(|&s| s == style).unwrap()];
            let t = theme_for(pal, style, None, pal.bg);
            let hover = mix(t.field(), t.fg, surface::OPTION_HOVER);
            for bg in [t.bg, t.group(), t.field()] {
                for ink in [t.fg, t.dim, t.accent, t.bad, t.good] {
                    assert!(ratio(ink, bg) >= 4.5, "{style:?} {ink:x} on {bg:x}");
                }
            }
            assert!(ratio(t.fg, hover) >= 4.5);
            assert!(ratio(t.accent, hover) >= 3.0);
            assert!(ratio(t.on_accent, t.accent) >= 4.5);
            for bg in [t.group(), mix(t.group(), t.fg, surface::ROW_HOVER)] {
                assert!(ratio(t.track(), bg) >= 3.0);
            }
            assert!(ratio(t.track(), t.group()) >= 3.0);
        }
    }
}
