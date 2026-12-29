//! Personal appearance overrides. The original style and its taskbar settings stay intact.
use crate::{Op, Row, note};
use winrust_common::style::{self as st, atmos::{self, Config, NAMES}};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Appearance { Theme, Landscape, Transparency, Grain }
use Appearance::*;

// Preserve the original fine steps and all previous selections, then offer
// stronger levels without making the user scroll through 100 entries.
fn grain_levels() -> impl Iterator<Item = u16> {
    (0..=100).step_by(5).chain((125..=atmos::MAX_GRAIN).step_by(25))
}

pub(crate) fn appearance_rows() -> Vec<Row> {
    vec![
        Row::Header(tr!("rust_settings.winrust_appearance").into()),
        Row::Cycle(tr!("rust_settings.theme").into(), theme_name, Op::Appearance(Theme)),
        Row::Cycle(tr!("rust_settings.winrust_style").into(), || st::style().title().into(), Op::Gallery),
        Row::Switch(tr!("rust_settings.pixel_landscape").into(), || atmos::current().map(|_| atmos::config().scenery), Op::Appearance(Landscape)),
        Row::Cycle(tr!("rust_settings.transparency").into(), || percent(atmos::config().transparency), Op::Appearance(Transparency)),
        Row::Cycle(tr!("rust_settings.glass_grain").into(), || percent(atmos::config().grain), Op::Appearance(Grain)),
    ]
}

fn original() -> &'static str {
    tr!("rust_settings.original")
}

fn theme_name() -> String {
    let preset = atmos::config().preset as usize;
    preset.checked_sub(1).and_then(|i| NAMES.get(i)).copied().unwrap_or_else(original).into()
}

fn percent(v: impl std::fmt::Display) -> String {
    if atmos::current().is_some() { format!("{v} %") } else { "—".into() }
}

impl Appearance {
    pub(crate) fn listed_for(self, _style: winrust_common::style::Style, atmos_on: bool) -> bool {
        match self {
            Theme => true,
            Transparency | Grain => atmos_on,
            Landscape => false,
        }
    }

    pub(crate) fn listed(self) -> bool {
        self.listed_for(winrust_common::style::style(), atmos::current().is_some())
    }

    fn picker(self, cfg: Config) -> Option<(Vec<String>, Option<usize>)> {
        match self {
            Theme => {
                let labels = std::iter::once(original()).chain(NAMES).map(String::from).collect();
                Some((labels, Some(cfg.preset as usize)))
            }
            Transparency => Some(((0..=atmos::MAX_TRANSPARENCY).map(|v| format!("{v} %")).collect(), Some(cfg.transparency as usize))),
            Grain => Some((grain_levels().map(|v| format!("{v} %")).collect(), grain_levels().position(|v| v == cfg.grain))),
            Landscape => None,
        }
    }

    pub(crate) fn choices(self) -> Option<(Vec<String>, Option<usize>)> {
        if !self.listed() { return None; }
        self.picker(atmos::config())
    }

    fn change(self, mut cfg: Config, index: Option<usize>) -> Option<Config> {
        if self != Theme && cfg.preset == 0 { return None; }
        match (self, index) {
            (Theme, Some(i)) if i <= NAMES.len() => cfg.preset = i as u8,
            (Transparency, Some(i)) if i <= atmos::MAX_TRANSPARENCY as usize => cfg.transparency = i as u8,
            (Grain, Some(i)) => cfg.grain = grain_levels().nth(i)?,
            (Landscape, None) => cfg.scenery = !cfg.scenery,
            _ => return None,
        }
        Some(cfg)
    }

    pub(crate) fn apply(self, index: Option<usize>) {
        let Some(next) = self.change(atmos::config(), index) else {
            note(tr!("rust_settings.choose_a_winrust_theme_first").into());
            return;
        };
        if atmos::set_config(next).is_err() {
            note(tr!("rust_settings.could_not_save_winrust_appearance_settin").into());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn atmos_is_unlocked_across_all_styles() {
        for s in winrust_common::style::ALL {
            assert!(Theme.listed_for(s, false), "Atmos theme picker must stay unlocked for {s:?}");
            assert!(Theme.listed_for(s, true), "Atmos theme picker must stay unlocked with Atmos on for {s:?}");
            assert!(Transparency.listed_for(s, true), "Transparency must stay unlocked with Atmos on for {s:?}");
            assert!(Grain.listed_for(s, true), "Grain must stay unlocked with Atmos on for {s:?}");
        }
    }

    #[test]
    fn landscape_switch_only_changes_the_scenery() {
        let rows = appearance_rows();
        assert!(matches!(rows[3], Row::Switch(_, _, Op::Appearance(Landscape))));
        let cfg = Config { preset: 2, ..Config::default() };
        assert_eq!(Landscape.change(cfg, None), Some(Config { scenery: !cfg.scenery, ..cfg }));
    }

    #[test]
    fn selecting_original_preserves_choices_and_rejects_late_popup_answers() {
        let cfg = Config { preset: 4, transparency: 15, grain: 60, ..Config::default() };
        let off = Theme.change(cfg, Some(0)).unwrap();
        assert_eq!(off.preset, 0);
        assert!(Transparency.change(off, Some(0)).is_none());
        assert!(Grain.change(off, Some(0)).is_none());
        assert!(Landscape.change(off, None).is_none());
        assert_eq!(Theme.change(off, Some(4)), Some(cfg));
    }

    #[test]
    fn picker_ranges_and_selected_indices_round_trip() {
        let cfg = Config { preset: 1, ..Config::default() };
        for (setting, len) in [(Theme, NAMES.len() + 1), (Transparency, 36), (Grain, 37)] {
            let (options, _) = setting.picker(cfg).unwrap();
            assert_eq!(options.len(), len);
            for i in 0..len {
                let changed = setting.change(cfg, Some(i)).unwrap();
                assert_eq!(setting.picker(changed).unwrap().1, Some(i));
                if setting == Transparency { assert_eq!(changed.transparency as usize, i); }
                if setting == Grain {
                    let value = if i <= 20 { i*5 } else { 100+(i-20)*25 };
                    assert_eq!(changed.grain as usize, value);
                    assert_eq!(options.get(i), Some(&format!("{value} %")));
                }
            }
            assert!(setting.change(cfg, Some(len)).is_none());
        }
    }
}
