//! Numeric appearance controls. Drag locally and persist once on release.
use crate::{Dial, Row};
use winrust_common::style::atmos::{self, Config};

#[derive(Clone, Copy, PartialEq, Debug)]
pub(crate) enum Level { Transparency, Frost, Grain, Adaptation }
use Level::*;

pub(crate) fn rows() -> [Row; 4] {
    [
        Row::Slider(tr!("rust_settings.transparency").into(), Dial::Surface(Transparency), None),
        Row::Slider(tr!("rust_settings.frosted_glass").into(), Dial::Surface(Frost), None),
        Row::Slider(tr!("rust_settings.glass_grain").into(), Dial::Surface(Grain), None),
        Row::Slider(tr!("rust_settings.color_adaptation").into(), Dial::Surface(Adaptation), None),
    ]
}

impl Level {
    fn max(self) -> u16 {
        match self {
            Transparency => atmos::MAX_TRANSPARENCY.into(),
            Frost => 100,
            Grain => atmos::MAX_GRAIN,
            Adaptation => 101, // first stop is Auto, second stop is an explicit zero
        }
    }

    fn index(self, c: Config) -> u16 {
        match self {
            Transparency => c.transparency.into(),
            Frost => c.frost.into(),
            Grain => c.grain,
            Adaptation => c.adaptation.map_or(0, |v| u16::from(v) + 1),
        }
    }

    pub(crate) fn level(self) -> Option<f32> {
        atmos::current()?;
        Some(self.index(atmos::config()) as f32 / self.max() as f32)
    }

    fn nearest(self, v: f32) -> u16 { (v.clamp(0., 1.) * self.max() as f32).round() as u16 }

    pub(crate) fn label(self, v: Option<f32>) -> String {
        let Some(v) = v else { return "—".into() };
        let mut i = self.nearest(v);
        if self == Adaptation {
            if i == 0 { return tr!("rust_settings.color_adaptation_auto").into(); }
            i -= 1;
        }
        format!("{i}%")
    }

    fn change(self, mut c: Config, v: f32) -> Config {
        let i = self.nearest(v);
        match self {
            Transparency => c.transparency = i as u8,
            Frost => c.frost = i as u8,
            Grain => c.grain = i,
            Adaptation => c.adaptation = (i as u8).checked_sub(1),
        }
        c
    }

    pub(crate) fn commit(self, v: f32) {
        if atmos::current().is_none() { return; }
        let c = atmos::config();
        let next = self.change(c, v);
        if next != c { super::Appearance::save(next); }
    }

    pub(crate) fn step(self, right: bool) {
        let i = self.index(atmos::config());
        let next = if right { (i + 1).min(self.max()) } else { i.saturating_sub(1) };
        self.commit(next as f32 / self.max() as f32);
    }
}

pub(crate) fn fraction(x: i32, l: i32, r: i32) -> f32 {
    ((x - l) as f32 / (r - l).max(1) as f32).clamp(0., 1.)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn exact_values_and_automatic_are_distinct() {
        let c = Config { preset: 1, ..Config::default() };
        for s in [Transparency, Frost, Grain, Adaptation] {
            for i in 0..=s.max() {
                let v = fraction(100 + i as i32, 100, 100 + s.max() as i32);
                assert_eq!(s.index(s.change(c, v)), i);
            }
        }
        assert_eq!(Adaptation.change(c, 0.).adaptation, None);
        assert_eq!(Adaptation.change(c, 1./101.).adaptation, Some(0));
        assert_eq!(Grain.label(Some(1.)), "500%");
        assert_eq!(Transparency.label(Some(1.)), "35%");
        assert_eq!(fraction(-100, 10, 290), 0.);
        assert_eq!(fraction(300, 10, 290), 1.);
    }
}
