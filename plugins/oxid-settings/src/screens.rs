//! Which dock the pages set: the main bar's, or that of another display, which can have settings of its own.

use super::*;
use st::{Parts, ScreenDock};

/// The other displays with a bar and the one being set.
pub struct Screens {
    /// The number and the key of each.
    pub bars: Vec<(usize, String)>,
    /// 0: the main bar, else 1 + the place in `bars`.
    pub picked: usize,
    /// The picked display's dock has its own settings.
    pub own: bool,
    pub parts: Parts,
}

impl Screens {
    pub fn load() -> Self {
        Screens { bars: st::bar_screens(), picked: 0, own: false, parts: st::shared_parts() }
    }

    fn key(&self) -> Option<&String> {
        self.bars.get(self.picked.checked_sub(1)?).map(|b| &b.1)
    }
}

impl Glass {
    /// The pages set the main bar's dock (`n` 0) or that of the display `n` from now on.
    pub fn pick_screen(&mut self, n: usize) {
        self.screens.picked = n.min(self.screens.bars.len());
        let saved = self.saved_screen().filter(|s| s.own);
        self.screens.own = saved.is_some();
        self.screens.parts = saved.as_ref().map_or_else(st::shared_parts, |s| s.parts);
        let shared = if self.screens.picked == 0 { st::glass_cfg } else { st::shared_cfg };
        self.read(saved.map_or_else(shared, |s| s.cfg));
    }

    fn saved_screen(&self) -> Option<ScreenDock> {
        let key = self.screens.key()?;
        st::screen_docks().into_iter().find(|s| s.key.eq_ignore_ascii_case(key))
    }

    /// The picked display's own settings were switched on or off: it gets back what it had, or begins as it looks now.
    pub fn set_own(&mut self) {
        let Some(key) = self.screens.key().cloned() else { return };
        let first = ScreenDock { key, own: true, cfg: self.cfg, parts: st::shared_parts() };
        let _ = st::save_screen_dock(&ScreenDock { own: self.screens.own, ..self.saved_screen().unwrap_or(first) });
        self.pick_screen(self.screens.picked);
    }

    /// Writes the picked display's settings; false when the main bar is picked.
    pub fn save_screen(&self) -> bool {
        let Some(key) = self.screens.key() else { return false };
        let _ = st::save_screen_dock(&ScreenDock { key: key.clone(), own: self.screens.own, cfg: self.cfg, parts: self.screens.parts });
        true
    }
}

/// The card over the pages: which bar, and whether it has its own settings. Nothing with one bar.
pub fn picker(ui: &mut Ui, bars: &[(usize, String)], picked: &mut usize, own: &mut bool) {
    if bars.is_empty() {
        return;
    }
    let main = tr!("oxid_settings.main_bar").to_string();
    let display = tr!("oxid_settings.display");
    let names: Vec<String> = std::iter::once(main).chain(bars.iter().map(|b| format!("{display} {}", b.0))).collect();
    let names: Vec<&str> = names.iter().map(String::as_str).collect();
    section(ui, tr!("oxid_settings.bar"), |ui| {
        ui.spacing = 4.0;
        let width = (names.len() as f32 * 120.0).min(ui.available_width());
        ui.add(Segmented::new(picked, &names).width(width));
        if *picked > 0 {
            ui.separator();
            SettingsRow::new(tr!("oxid_settings.its_own_settings_for_this")).icon(Icon::Window, Color::BLUE).show(ui, |ui| {
                ui.add(Toggle::new(own));
            });
            if !*own {
                ui.caption(tr!("oxid_settings.this_bar_looks_like_the"));
            }
        }
    });
}

/// What another display's bar shows, and when it hides.
pub fn parts(ui: &mut Ui, p: &mut Parts) {
    section(ui, tr!("oxid_settings.on_this_bar"), |ui| {
        ui.spacing = 4.0;
        let rows = [
            (tr!("oxid_settings.start_button"), Icon::Home, Color::BLUE, &mut p.start),
            (tr!("oxid_settings.unopened_pinned_apps"), Icon::Star, Color::YELLOW, &mut p.pins),
            (tr!("oxid_settings.tray_icons"), Icon::Grid, Color::TEAL, &mut p.tray),
            (tr!("oxid_settings.widgets"), Icon::Layers, Color::GREEN, &mut p.widgets),
            (tr!("oxid_settings.clock"), Icon::Calendar, Color::RED, &mut p.clock),
        ];
        for (name, icon, color, on) in rows {
            SettingsRow::new(name).icon(icon, color).show(ui, |ui| {
                ui.add(Toggle::new(on));
            });
            ui.separator();
        }
        let mut mode = st::AUTOHIDES.iter().position(|&m| m == p.hide).unwrap_or(0);
        SettingsRow::new(tr!("oxid_settings.hide_the_bar")).icon(Icon::Eye, Color::PURPLE).show(ui, |ui| {
            ui.add(Segmented::new(&mut mode, &[tr!("oxid_settings.never"), tr!("oxid_settings.under_windows"), tr!("oxid_settings.always")]).width(310.0));
        });
        p.hide = st::AUTOHIDES[mode.min(2)];
    });
}
