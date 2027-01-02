//! Personal appearance overrides. The original style and its taskbar settings stay intact.
use crate::{Op, Row, note};
use winrust_common::style::{self as st, Style, atmos::{self, Config, NAMES}};

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Appearance { Theme, Landscape, Unified, Icons, Explorer, FolderColor }
use Appearance::*;

pub(crate) fn appearance_rows() -> Vec<Row> {
    let [transparency, frost, grain, adaptation] = super::levels::rows();
    vec![
        Row::Header(tr!("rust_settings.winrust_appearance").into()),
        Row::Cycle(tr!("rust_settings.theme").into(), theme_name, Op::Appearance(Theme)),
        Row::Cycle(tr!("rust_settings.winrust_style").into(), || st::style().title().into(), Op::Gallery),
        Row::Switch(tr!("rust_settings.pixel_landscape").into(), || atmos::current().map(|_| atmos::config().scenery), Op::Appearance(Landscape)),
        transparency, frost, grain, adaptation,
        Row::Header(tr!("rust_settings.system_appearance").into()),
        Row::Switch(tr!("rust_settings.themed_icons").into(),
            || atmos::current().map(|_| atmos::system::options().icons), Op::Appearance(Icons)),
        Row::Cycle(tr!("rust_settings.folder_color").into(),
            folder_label, Op::Appearance(FolderColor)),
        Row::Switch(tr!("rust_settings.explorer_theme").into(),
            || atmos::current().map(|_| atmos::system::options().explorer), Op::Appearance(Explorer)),
        Row::Switch(tr!("rust_settings.unified_windows").into(),
            || atmos::current().map(|_| atmos::config().unified), Op::Appearance(Unified)),
    ]
}

fn folder_label() -> String {
    if !FolderColor.listed() { return "—".into(); }
    let i = atmos::system::options().folder as usize;
    i.checked_sub(1).and_then(|i| NAMES.get(i)).copied().unwrap_or_else(original).into()
}

fn original() -> &'static str {
    tr!("rust_settings.original")
}

fn theme_name() -> String {
    if st::style() != Style::Normal {
        return tr!("rust_settings.requires_normal_style").into();
    }
    let preset = atmos::config().preset as usize;
    preset.checked_sub(1).and_then(|i| NAMES.get(i)).copied().unwrap_or_else(original).into()
}

impl Appearance {
    pub(crate) fn listed(self) -> bool {
        match self {
            Theme => st::style() == Style::Normal,
            FolderColor => atmos::current().is_some() && atmos::system::options().icons,
            _ => false,
        }
    }

    fn picker(self, cfg: Config) -> Option<(Vec<String>, Option<usize>)> {
        match self {
            Theme => {
                let labels = std::iter::once(original()).chain(NAMES).map(String::from).collect();
                Some((labels, Some(cfg.preset as usize)))
            }
            FolderColor => Some((std::iter::once(original()).chain(NAMES).map(String::from).collect(), Some(atmos::system::options().folder as usize))),
            Landscape | Icons | Explorer | Unified => None,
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
            (Unified, None) => cfg.unified = !cfg.unified,
            (Landscape, None) => cfg.scenery = !cfg.scenery,
            _ => return None,
        }
        Some(cfg)
    }

    pub(crate) fn apply(self, index: Option<usize>) {
        // A style broadcast can arrive while a picker in this window is open.
        if st::style() != Style::Normal {
            note(theme_name());
            return;
        }
        if matches!(self, Icons | Explorer | FolderColor) && atmos::current().is_some() {
            let mut opt=atmos::system::options();
            match (self,index) {
                (Icons, None) => opt.icons = !opt.icons,
                (Explorer, None) => opt.explorer = !opt.explorer,
                (FolderColor,Some(i)) if opt.icons && i<=NAMES.len()=>opt.folder=i as u8,
                _=>return,
            }
            if atmos::system::save(opt).is_err() { note(tr!("rust_settings.could_not_save_winrust_appearance_settin").into()); }
            return;
        }
        let Some(next) = self.change(atmos::config(), index) else {
            note(tr!("rust_settings.choose_a_winrust_theme_first").into());
            return;
        };
        Self::save(next);
    }

    pub(super) fn save(next: Config) {
        if atmos::set_config(next).is_err() {
            note(tr!("rust_settings.could_not_save_winrust_appearance_settin").into());
        }
    }
}

pub(super) fn colors_locked() -> bool {
    if atmos::current().is_none() { return false; }
    note(tr!("rust_settings.your_colors_are_preserved_select_origina").into());
    true
}

#[cfg(test)]
mod tests {
    use super::*;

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
        assert!(Landscape.change(off, None).is_none());
        assert_eq!(Theme.change(off, Some(4)), Some(cfg));
    }

    #[test]
    fn theme_picker_and_inline_levels_coexist() {
        let cfg = Config { preset: 1, ..Config::default() };
        let rows = appearance_rows();
        assert!(rows[4..8].iter().all(|r| matches!(r, Row::Slider(_, crate::Dial::Surface(_), _))));
        for i in 0..=NAMES.len() {
            let changed = Theme.change(cfg, Some(i)).unwrap();
            assert_eq!(Theme.picker(changed).unwrap().1, Some(i));
        }
        assert!(Theme.change(cfg, Some(NAMES.len()+1)).is_none());
        assert!(Unified.change(cfg, None).unwrap().unified);
        assert!(Unified.change(Config::default(), None).is_none());
    }
}
