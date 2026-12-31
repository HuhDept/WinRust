use crate::accent::swatches;
use crate::{Glass, screens};
use rust_glass::prelude::*;
use winrust_common::style as st;

/// Reflects an external custom font (`ui-font.txt`) only when no local edit is waiting to be saved.
pub(crate) fn sync_custom_font(font: &mut usize, pending_save: bool, has_custom_font: bool) {
    if !pending_save && *font != 3 && has_custom_font {
        *font = 3;
    }
}

impl Glass {
    /// The settings: a sidebar, the page it picks and the dock's preview under it.
    /// Returns `true` when switching to Start & Clock already flushed pending edits and switched to the main bar.
    pub(crate) fn settings(&mut self, ctx: &mut Context) -> bool {
        let screen = ctx.screen;
        // the sidebar
        let side = rect(16.0, 16.0, 200.0, screen.height() - 32.0);
        Panel::new("side", side).padding(14.0).show(ctx, |ui| {
            ui.space(6.0);
            if let Some(id) = self.logo_id {
                ui.image(id, vec2(54.0, 54.0), 0.0);
                ui.space(8.0);
            }
            ui.heading("Oxid");
            ui.secondary(tr!("oxid_settings.liquid_glass_for_winrust"));
            ui.space(14.0);
            nav_list(ui, &mut self.page, &[(Icon::Drop, tr!("oxid_settings.appearance")), (Icon::Grid, tr!("oxid_settings.dock")), (Icon::Home, tr!("oxid_settings.start_clock"))]);
            ui.space(10.0);
            if ui.link(tr!("oxid_settings.welcome_page")).clicked() {
                self.welcome = true;
                ui.ctx.request_relayout();
            }
        });

        let main = Rect { min: vec2(side.max.x + 16.0, 16.0), max: vec2(screen.max.x - 16.0, screen.max.y - 16.0) };
        let preview_h = 150.0;
        let content = Rect { min: main.min, max: vec2(main.max.x, main.max.y - preview_h) };
        let mut cfg = self.cfg;
        sync_custom_font(&mut self.font, self.debounce.is_pending(), st::custom_ui_font().is_some());
        let (mut tint, mut clarity, mut appearance, mut round, mut font, mut icon, mut accent) = (self.tint, self.clarity, self.appearance, self.round, self.font, self.icon, self.accent);
        let (mut search, mut fill, mut float, mut kbd) = (self.search, self.fill, self.float, self.kbd);
        // the apps to offer: the ones on the dock now, and the ones already chosen
        if let Some(seen) = self.bg.poll_seen() {
            self.seen = seen;
        }
        if !self.shot {
            self.bg.maybe_refresh_seen(std::time::Instant::now(), &self.seen, ctx.waker());
        }
        let mut offer = self.seen.clone();
        for a in &self.apps {
            if !offer.iter().any(|x| &x.0 == a) {
                offer.push((a.clone(), a.trim_end_matches(".exe").to_string()));
            }
        }
        let mut apps = self.apps.clone();
        let page = self.page;
        let mut switched_screen = false;
        if page == 2 && self.screens.picked != 0 {
            self.flush_pending();
            self.pick_screen(0); // Start and the clock are one for all bars
            switched_screen = true;
            cfg = self.cfg;
            (tint, clarity, appearance, round, icon) = (self.tint, self.clarity, self.appearance, self.round, self.icon);
            (search, fill, float, kbd) = (self.search, self.fill, self.float, self.kbd);
        }
        let (mut picked, mut own, mut parts) = (self.screens.picked, self.screens.own, self.screens.parts);
        let bars = &self.screens.bars;
        let main_bar = picked == 0;
        Panel::new("main", content).padding(18.0).show(ctx, |ui| {
            ScrollArea::new().show(ui, |ui| match page {
                0 | 1 if !main_bar && !own => screens::picker(ui, bars, &mut picked, &mut own),
                0 => {
                    screens::picker(ui, bars, &mut picked, &mut own);
                    section(ui, tr!("oxid_settings.material"), |ui| {
                        ui.spacing = 4.0;
                        SettingsRow::new(tr!("oxid_settings.liquid_glass")).icon(Icon::Drop, Color::TEAL).show(ui, |ui| {
                            ui.add(Toggle::new(&mut cfg.liquid));
                        });
                        ui.separator();
                        SettingsRow::new(tr!("oxid_settings.appearance_2")).icon(Icon::Moon, Color::PURPLE).show(ui, |ui| {
                            ui.add(Segmented::new(&mut appearance, &[tr!("oxid_settings.light"), tr!("oxid_settings.dark"), tr!("oxid_settings.auto")]).width(250.0));
                        });
                        ui.separator();
                        SettingsRow::new(tr!("oxid_settings.tint")).icon(Icon::Layers, Color::INDIGO).show(ui, |ui| {
                            ui.add(Slider::new(&mut tint, 0.0..=1.0).width(200.0));
                        });
                        ui.separator();
                        SettingsRow::new(tr!("oxid_settings.clarity")).icon(Icon::Eye, Color::BLUE).show(ui, |ui| {
                            ui.add(Slider::new(&mut clarity, 0.0..=1.0).width(200.0));
                        });
                        if cfg.liquid {
                            ui.separator();
                            SettingsRow::new(tr!("oxid_settings.refresh")).icon(Icon::Layers, Color::GREEN).show(ui, |ui| {
                                const EVERY: [u8; 5] = [0, 1, 2, 5, 10];
                                let was = EVERY.iter().rposition(|&s| s <= cfg.look).unwrap_or(0);
                                let mut pick = was;
                                ui.add(Segmented::new(&mut pick, &[tr!("oxid_settings.off"), tr!("oxid_settings.1_s"), tr!("oxid_settings.2_s"), tr!("oxid_settings.5_s"), tr!("oxid_settings.10_s")]).width(280.0));
                                if pick != was {
                                    cfg.look = EVERY[pick];
                                }
                            });
                            ui.caption(match cfg.look {
                                0 => tr!("oxid_settings.the_glass_looks_at_what"),
                                1 => tr!("oxid_settings.the_glass_looks_at_what_2"),
                                _ => tr!("oxid_settings.how_often_the_glass_looks"),
                            });
                        }
                    });
                    if !main_bar {
                        return; // the accent and the font are one for all bars
                    }
                    section(ui, tr!("oxid_settings.accent"), |ui| {
                        ui.horizontal(|ui| swatches(ui, &mut accent));
                    });
                    section(ui, tr!("oxid_settings.font"), |ui| {
                        ui.add(Segmented::new(&mut font, &["Inter", "Segoe UI Variable", "Segoe UI", tr!("oxid_settings.other")]).fit());
                        if font == 3 {
                            let name = st::custom_ui_font().unwrap_or_default();
                            if name.is_empty() {
                                ui.caption(tr!("oxid_settings.choose_a_custom_font_in"));
                            } else {
                                let note = format!("{}: {name}", tr!("oxid_settings.selected_in_winrust_settings"));
                                ui.caption(&note);
                            }
                        } else {
                            ui.caption(tr!("oxid_settings.inter_is_the_open_font"));
                        }
                    });
                }
                1 => {
                    screens::picker(ui, bars, &mut picked, &mut own);
                    if !main_bar {
                        screens::parts(ui, &mut parts);
                    }
                    section(ui, tr!("oxid_settings.dock"), |ui| {
                        ui.spacing = 4.0;
                        let mut height = st::nearest_size(&st::DOCK_HEIGHTS, cfg.dock as f32);
                        SettingsRow::new(tr!("oxid_settings.dock_size")).icon(Icon::Window, Color::TEAL).show(ui, |ui| {
                            ui.add(Segmented::new(&mut height, &["XS", "S", "M", "L", "XL"]).width(230.0));
                        });
                        cfg.dock = st::DOCK_HEIGHTS[height.min(4)];
                        ui.separator();
                        SettingsRow::new(tr!("oxid_settings.icon_size")).icon(Icon::Grid, Color::BLUE).show(ui, |ui| {
                            ui.add(Segmented::new(&mut icon, &["XS", "S", "M", "L", "XL"]).width(230.0));
                        });
                        ui.caption(tr!("oxid_settings.the_clock_and_the_status"));
                        ui.separator();
                        SettingsRow::new(tr!("oxid_settings.roundness")).icon(Icon::Window, Color::PURPLE).show(ui, |ui| {
                            ui.add(Slider::new(&mut round, 0.0..=1.0).width(200.0));
                        });
                    });
                    section(ui, tr!("oxid_settings.maximized_apps"), |ui| {
                        ui.spacing = 4.0;
                        ui.add(Segmented::new(&mut fill, &[tr!("oxid_settings.with_the_dock_below"), tr!("oxid_settings.full_screen")]).fit());
                        if !main_bar {
                            return; // the apps and the notch are one for all bars
                        }
                        ui.caption(if fill == 1 { tr!("oxid_settings.maximized_apps_take_the_whole") } else { tr!("oxid_settings.maximized_apps_stop_above_the") });
                        ui.separator();
                        SettingsRow::new(tr!("oxid_settings.dock_over_a_full_screen")).icon(Icon::Eye, Color::TEAL).show(ui, |ui| {
                            ui.add(Segmented::new(&mut float, &[tr!("oxid_settings.notch"), tr!("oxid_settings.hides"), tr!("oxid_settings.stays")]).width(280.0));
                        });
                        ui.caption(match float {
                            0 => tr!("oxid_settings.the_dock_folds_into_a"),
                            1 => tr!("oxid_settings.the_dock_hides_completely_until"),
                            _ => tr!("oxid_settings.the_dock_stays_visible_over"),
                        });
                        for (exe, name) in &offer {
                            ui.separator();
                            let mut on = apps.contains(exe);
                            let display_name = match exe.as_str() {
                                "explorer.exe" => tr!("oxid_settings.file_explorer"),
                                "chrome.exe" => tr!("oxid_settings.google_chrome"),
                                "msedge.exe" => tr!("oxid_settings.microsoft_edge"),
                                "notepad.exe" => tr!("oxid_settings.notepad"),
                                _ => name.as_str(),
                            };
                            SettingsRow::new(display_name).icon(Icon::Window, if on { Color::BLUE } else { Color::gray(0.45) }).show(ui, |ui| {
                                ui.add(Toggle::new(&mut on));
                            });
                            if on != apps.contains(exe) {
                                if on { apps.push(exe.clone()) } else { apps.retain(|a| a != exe) }
                            }
                        }
                    });
                    section(ui, tr!("oxid_settings.on_the_dock"), |ui| {
                        ui.spacing = 4.0;
                        SettingsRow::new(tr!("oxid_settings.search")).icon(Icon::Search, Color::ORANGE).show(ui, |ui| {
                            ui.add(Segmented::new(&mut search, &[tr!("oxid_settings.off"), tr!("oxid_settings.icon"), tr!("oxid_settings.pill")]).width(240.0));
                        });
                        ui.separator();
                        SettingsRow::new(tr!("oxid_settings.task_view_and_desktops")).icon(Icon::Layers, Color::INDIGO).show(ui, |ui| {
                            ui.add(Toggle::new(&mut cfg.taskview));
                        });
                        ui.separator();
                        SettingsRow::new(tr!("oxid_settings.notifications")).icon(Icon::Bell, Color::RED).show(ui, |ui| {
                            ui.add(Toggle::new(&mut cfg.bell));
                        });
                        ui.separator();
                        SettingsRow::new(tr!("oxid_settings.show_running_apps")).icon(Icon::Flash, Color::GREEN).show(ui, |ui| {
                            ui.add(Toggle::new(&mut cfg.dots));
                        });
                    });
                }
                _ => {
                    section(ui, tr!("oxid_settings.start"), |ui| {
                        ui.spacing = 4.0;
                        SettingsRow::new(tr!("oxid_settings.quick_access")).icon(Icon::Star, Color::YELLOW).show(ui, |ui| {
                            ui.add(Toggle::new(&mut cfg.favorites));
                        });
                        if cfg.favorites {
                            SettingsRow::new(tr!("oxid_settings.rows")).show(ui, |ui| {
                                let mut rows = (cfg.rows as usize).clamp(1, 4) - 1;
                                ui.add(Segmented::new(&mut rows, &["1", "2", "3", "4"]).width(200.0));
                                cfg.rows = rows as u8 + 1;
                            });
                            SettingsRow::new(tr!("oxid_settings.fill_up_with_the_apps")).show(ui, |ui| {
                                ui.add(Toggle::new(&mut cfg.mostused));
                            });
                        }
                        ui.caption(if cfg.mostused {
                            tr!("oxid_settings.six_apps_a_row_the")
                        } else {
                            tr!("oxid_settings.six_apps_a_row_only")
                        });
                        ui.separator();
                        SettingsRow::new(tr!("oxid_settings.on_screen_keyboard_button")).icon(Icon::Search, Color::TEAL).show(ui, |ui| {
                            ui.add(Segmented::new(&mut kbd, &[tr!("oxid_settings.auto_2"), tr!("oxid_settings.always_2"), tr!("oxid_settings.never_2")]).width(240.0));
                        });
                    });
                    section(ui, tr!("oxid_settings.app_list"), |ui| {
                        ui.spacing = 4.0;
                        SettingsRow::new(tr!("oxid_settings.recent_apps_first")).icon(Icon::Layers, Color::BLUE).show(ui, |ui| {
                            let mut pick = match cfg.recent { 0 => 0, 1..=4 => 1, 5..=6 => 2, _ => 3 };
                            ui.add(Segmented::new(&mut pick, &[tr!("oxid_settings.off"), "4", "6", "8"]).width(200.0));
                            cfg.recent = [0, 4, 6, 8][pick];
                        });
                        ui.caption(if cfg.recent == 0 { tr!("oxid_settings.the_list_runs_from_a") } else { tr!("oxid_settings.apps_you_just_installed_lead") });
                        ui.separator();
                        SettingsRow::new(tr!("oxid_settings.mod_store")).icon(Icon::Download, Color::PURPLE).show(ui, |ui| {
                            ui.add(Toggle::new(&mut cfg.store));
                        });
                        ui.caption(tr!("oxid_settings.a_row_for_winrust_s"));
                    });
                    section(ui, tr!("oxid_settings.side_list"), |ui| {
                        ui.spacing = 4.0;
                        SettingsRow::new(tr!("oxid_settings.places_and_tools_beside_the")).icon(Icon::Folder, Color::TEAL).show(ui, |ui| {
                            let mut on = cfg.links != 0;
                            ui.add(Toggle::new(&mut on));
                            if on != (cfg.links != 0) {
                                cfg.links = if on { st::START_LINKS_DEFAULT } else { 0 };
                            }
                        });
                        if cfg.links != 0 {
                            let half = st::START_LINKS.len().div_ceil(2);
                            let mut links = cfg.links;
                            ui.grid(2, 16.0, |ui, col| {
                                for (i, link) in st::START_LINKS.iter().enumerate().filter(|(i, _)| (*i >= half) == (col == 1)) {
                                    let mut on = links & (1 << i) != 0;
                                    ui.checkbox(&mut on, winrust_common::tables::extra(link.2, t!(link.1, link.2, ja: link.3, pt: link.4, zh: link.5)));
                                    links = links & !(1 << i) | (on as u32) << i;
                                }
                            });
                            cfg.links = links;
                            ui.caption(tr!("oxid_settings.shown_in_this_order_start"));
                        }
                    });
                    section(ui, tr!("oxid_settings.clock_2"), |ui| {
                        ui.spacing = 4.0;
                        SettingsRow::new(tr!("oxid_settings.show_seconds")).icon(Icon::Calendar, Color::RED).show(ui, |ui| {
                            ui.add(Toggle::new(&mut cfg.seconds));
                        });
                    });
                }
            });
        });
        (self.screens.picked, self.screens.own, self.screens.parts) = (picked, own, parts);
        self.cfg = cfg;
        (self.tint, self.clarity, self.appearance, self.round, self.font, self.icon, self.accent) = (tint, clarity, appearance, round, font, icon, accent);
        (self.search, self.fill, self.float, self.kbd) = (search, fill, float, kbd);
        if apps != self.apps {
            st::set_dock_apps(&apps);
            self.apps = apps;
        }

        let area = Rect { min: vec2(main.min.x, main.max.y - preview_h), max: main.max };
        self.preview(ctx, area);
        switched_screen
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pending_font_change_is_not_overwritten_before_debounce_flushes() {
        let mut font = 0; // user just picked Inter while ui-font.txt is still on disk
        sync_custom_font(&mut font, true, true);
        assert_eq!(font, 0);

        // Once no save is pending, an externally set custom font is reflected.
        sync_custom_font(&mut font, false, true);
        assert_eq!(font, 3);

        // Without ui-font.txt, the selected preset stays untouched.
        font = 1;
        sync_custom_font(&mut font, false, false);
        assert_eq!(font, 1);
    }
}
