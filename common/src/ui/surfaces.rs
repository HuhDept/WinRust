//! Opaque layers shared by Settings, Shortcuts and their native controls.
use super::*;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Surfaces {
    pub(super) group: u32,
    pub(super) field: u32,
    pub(super) banner: u32,
    nav_tint: u32,
}

impl Surfaces {
    pub(super) fn preset(p: &crate::style::Pal, light: bool) -> Self {
        let group = if light { 0xffffff } else { mix(p.bg, p.text, surface::GROUP) };
        let field = mix(group, p.text, if light { surface::FIELD_LIGHT } else { surface::FIELD_DARK });
        let banner = if light { group } else { mix(group, p.text, surface::BANNER_DARK) };
        Self { group, field, banner, nav_tint: p.text }
    }

    fn canvas(bg: u32, light: bool) -> Self {
        // The sidebar tint and selection stack. Near the contrast boundary
        // shade them away from the text instead of towards it.
        let ink = if light { 0 } else { 0xffffff };
        let nav_tint = if ratio(mix(bg, ink, 0.13), ink) < surface::TEXT_TARGET { ink ^ 0xffffff } else { ink };
        if light {
            let raised = mix(bg, 0xffffff, 0.42);
            let group = if ratio(raised, bg) < 1.04 { mix(bg, 0, 0.04) } else { raised };
            return Self { group, field: mix(group, 0, surface::FIELD_LIGHT), banner: group, nav_tint };
        }
        let group = mix(bg, 0xffffff, surface::GROUP);
        let field = mix(group, 0xffffff, surface::FIELD_DARK);
        // A midtone can already be near the limit for white text. Recess
        // the layers together when raising them would cross that limit.
        if ratio(mix(field, 0xffffff, surface::OPTION_HOVER), 0xffffff) < surface::TEXT_TARGET {
            return Self { group: mix(bg, 0, 0.14), field: mix(bg, 0, 0.30), banner: mix(bg, 0, 0.24), nav_tint };
        }
        Self { group, field, banner: mix(group, 0xffffff, surface::BANNER_DARK), nav_tint }
    }
}

impl Theme {
    pub fn nav_tint(&self) -> u32 {
        self.surfaces.map_or(self.fg, |s| s.nav_tint)
    }

    /// The well under the refresh-rate segments, including the gaps between cells.
    pub fn segment_track(&self) -> u32 {
        if self.contrast { self.bg }
        else if self.light { mix(self.group(), 0, 0.105) }
        else { mix(self.group(), 0, 0.24) }
    }

    /// Adapt only the local UI. The shared style and explicitly chosen slots
    /// still describe the user's palette in the editor and in other apps.
    pub(super) fn on_canvas(mut self, colors: [u32; 8]) -> Self {
        self.light = ratio(self.bg, 0) > ratio(self.bg, 0xffffff);
        let ink = if self.light { 0 } else { 0xffffff };
        let s = Surfaces::canvas(self.bg, self.light);
        self.surfaces = Some(s);
        self.card = s.group;
        if colors[1] == u32::MAX { self.sep = mix(self.bg, ink, 0.13); }
        if colors[2] == u32::MAX { self.hover = mix(s.group, ink, surface::ROW_HOVER); }
        if colors[3] == u32::MAX { self.off = mix(s.group, ink, 0.20); }
        if colors[5] == u32::MAX { self.fg = mix(self.bg, ink, 0.95); }
        if colors[6] == u32::MAX { self.dim = mix(self.bg, ink, 0.68); }

        // Correct ink against the least contrasting layer, including the
        // canvas when it is closer to the text than the controls are.
        let worst = |a, b| if ratio(ink, a) < ratio(ink, b) { a } else { b };
        let nav = mix(mix(self.bg, s.nav_tint, 0.035), s.nav_tint, surface::NAV_SELECTION);
        let base = worst(worst(self.bg, nav), worst(s.field, self.segment_track()));
        let hover = worst(base, mix(s.field, ink, surface::OPTION_HOVER));
        self.readable_on(base, hover)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::style::{ALL, PALS, Pal, Style};

    fn settings(style: Style, colors: [u32; 8]) -> Theme {
        let base = PALS[ALL.iter().position(|&s| s == style).unwrap()];
        let slot = |i: usize, default| if colors[i] == u32::MAX { default } else { colors[i] };
        let p = Pal { bg: colors[0], line: slot(1, base.line), hover: slot(2, base.hover), active: slot(3, base.active),
            accent: slot(4, base.accent), text: slot(5, base.text), dim: slot(6, base.dim) };
        palette_theme(&p, style, Some(colors), base.bg).on_canvas(colors)
    }

    #[test]
    fn custom_surfaces_follow_the_canvas_across_presets() {
        for (bg, light) in [(rgb(18,37,57), false), (rgb(218,234,248), true)] {
            let mut colors = [u32::MAX; 8];
            colors[0] = bg;
            for style in [Style::Normal, Style::Win11Dark, Style::Win11Light] {
                let t = settings(style, colors);
                assert_eq!((t.bg, t.light, t.card), (bg, light, t.group()));
                assert_ne!(t.group(), bg);
                assert_ne!(t.field(), t.group());
                assert_ne!(t.segment_track(), t.group());
                for c in [t.card, t.field(), t.segment_track(), t.banner(), t.banner_field(), t.sep, t.hover, t.off, t.track()] {
                    assert!((c >> 16) > (c & 255), "lost blue tint {c:x}");
                }
            }
        }
    }

    #[test]
    fn overrides_survive_and_text_does_not_tint_controls() {
        let mut colors = [u32::MAX; 8];
        colors[0] = rgb(18,37,57);
        let t = settings(Style::Normal, colors);
        colors[1..7].copy_from_slice(&[0x222222, 0x333333, 0x444444, 0xffffaa, 0xaaffaa, 0xdddddd]);
        let u = settings(Style::Normal, colors);
        assert_eq!([u.sep, u.hover, u.off, u.accent, u.fg, u.dim], colors[1..7]);
        assert_eq!((t.card, t.field(), t.banner(), t.segment_track()), (u.card, u.field(), u.banner(), u.segment_track()));
    }

    #[test]
    fn custom_canvas_contrast_including_midtones_and_saturated_colours() {
        let samples = [0xff, 0xff00, 0xff0000, rgb(18,37,57), rgb(218,234,248), rgb(16,59,42), rgb(245,163,84), rgb(64,32,96)];
        for bg in (0..=255).map(|i| rgb(i,i,i)).chain(samples) {
            let mut colors = [u32::MAX; 8];
            colors[0] = bg;
            let t = settings(Style::Normal, colors);
            let side = mix(bg, t.nav_tint(), if t.light { 0.025 } else { 0.035 });
            let selected = mix(side, t.nav_tint(), surface::NAV_SELECTION);
            for fill in [bg, side, selected, t.group(), t.field(), t.banner(), t.segment_track()] {
                for ink in [t.fg, t.dim, t.accent, t.good, t.warn, t.bad] {
                    assert!(ratio(ink, fill) >= 4.5, "{ink:x} on {fill:x} for {bg:x}");
                }
            }
            assert!(ratio(t.fg, mix(t.field(), t.fg, surface::OPTION_HOVER)) >= 4.5, "{bg:x}");
            assert!(ratio(t.on_accent, t.accent) >= 4.5, "{bg:x}");
            assert!(ratio(t.track(), t.group()) >= 3.0, "{bg:x}");
        }
    }
}
