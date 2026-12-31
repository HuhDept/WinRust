//! The welcome page: the five choices that shape the dock most, a few things that are good to know, and the dock's
//! preview under them. The bar opens it once after a first install (`oxid-settings --welcome`); "Welcome page" in the
//! sidebar of the settings brings it back.
//!
//! Nothing is written until something is chosen: what the page shows first is what the dock already is, the defaults
//! of `st::GLASS_DEFAULT`.

use super::*;
use rust_glass::context::HostCommand;

/// The window the page opens in: room for every choice without scrolling.
pub(crate) const WINDOW: (f32, f32) = (880.0, 680.0);

/// The three sizes offered here, as places in `st::DOCK_HEIGHTS` and `st::DOCK_ICONS`: S, M and XL of the settings.
const SIZES: [usize; 3] = [1, 2, 4];

fn tips() -> [(Icon, Color, &'static str); 5] {
    [
        (Icon::Gear, Color::INDIGO, tr!("oxid_settings.right_click_the_dock_and")),
        (Icon::Camera, Color::BLUE, tr!("oxid_settings.print_screen_lets_you_pick")),
        (Icon::Layers, Color::PURPLE, tr!("oxid_settings.point_at_an_app_on")),
        (Icon::Window, Color::TEAL, tr!("oxid_settings.click_the_bottom_right_corner")),
        (Icon::Info, Color::ORANGE, tr!("oxid_settings.not_for_you_switch_style")),
    ]
}

/// Which of the three sizes a dock `dock` logical px high is nearest to.
pub(crate) fn size_of(dock: u8) -> usize {
    st::nearest_size(&SIZES.map(|i| st::DOCK_HEIGHTS[i]), dock as f32)
}

/// What a maximized window does, in the user's words.
fn maximized(fill: usize, float: usize) -> &'static str {
    match (fill, float) {
        (0, _) => tr!("oxid_settings.windows_you_maximize_stop_above"),
        (_, 0) => tr!("oxid_settings.windows_you_maximize_take_the"),
        (_, 1) => tr!("oxid_settings.windows_you_maximize_take_the_2"),
        _ => tr!("oxid_settings.windows_you_maximize_take_the_3"),
    }
}

impl Glass {
    pub(crate) fn welcome(&mut self, ctx: &mut Context) {
        let screen = ctx.screen;
        let preview_h = 112.0;
        let body = Rect { min: vec2(16.0, 16.0), max: vec2(screen.max.x - 16.0, screen.max.y - 16.0 - preview_h) };
        let split = (body.min.x + (body.width() - 16.0) * 0.62).round();
        let left = Rect { min: body.min, max: vec2(split, body.max.y) };
        let right = Rect { min: vec2(split + 16.0, body.min.y), max: body.max };

        let logo = self.logo_id;
        let (mut appearance, mut accent, mut search, mut fill) = (self.appearance, self.accent, self.search, self.fill);
        let float = self.float;
        let was = size_of(self.cfg.dock);
        let mut size = was;
        Panel::new("welcome", left).padding(18.0).show(ctx, |ui| {
            ScrollArea::new().show(ui, |ui| {
                ui.horizontal(|ui| {
                    if let Some(id) = logo {
                        ui.image(id, vec2(46.0, 46.0), 0.0);
                        ui.space(4.0);
                    }
                    let w = ui.available_width();
                    ui.vertical(w, |ui| {
                        ui.spacing = 2.0;
                        ui.heading(tr!("oxid_settings.welcome_to_oxid"));
                        ui.secondary(tr!("oxid_settings.five_choices_set_up_your"));
                    });
                });
                ui.space(4.0);
                section(ui, tr!("oxid_settings.look"), |ui| {
                    ui.spacing = 4.0;
                    SettingsRow::new(tr!("oxid_settings.appearance_3")).icon(Icon::Moon, Color::PURPLE).show(ui, |ui| {
                        ui.add(Segmented::new(&mut appearance, &[tr!("oxid_settings.light"), tr!("oxid_settings.dark"), tr!("oxid_settings.auto_3")]).width(280.0));
                    });
                    ui.caption(tr!("oxid_settings.auto_follows_the_light_or"));
                    ui.separator();
                    SettingsRow::new(tr!("oxid_settings.accent")).icon(Icon::Palette, Color::PINK).show(ui, |ui| swatches(ui, &mut accent));
                });
                section(ui, tr!("oxid_settings.dock"), |ui| {
                    ui.spacing = 4.0;
                    SettingsRow::new(tr!("oxid_settings.size")).icon(Icon::Grid, Color::BLUE).show(ui, |ui| {
                        ui.add(Segmented::new(&mut size, &[tr!("oxid_settings.small"), tr!("oxid_settings.medium"), tr!("oxid_settings.large")]).width(280.0));
                    });
                    ui.separator();
                    SettingsRow::new(tr!("oxid_settings.search")).icon(Icon::Search, Color::ORANGE).show(ui, |ui| {
                        ui.add(Segmented::new(&mut search, &[tr!("oxid_settings.off"), tr!("oxid_settings.icon"), tr!("oxid_settings.pill")]).width(280.0));
                    });
                    ui.separator();
                    SettingsRow::new(tr!("oxid_settings.maximized_windows")).icon(Icon::Window, Color::TEAL).show(ui, |ui| {
                        ui.add(Segmented::new(&mut fill, &[tr!("oxid_settings.above_the_dock"), tr!("oxid_settings.whole_screen")]).width(280.0));
                    });
                    ui.caption(maximized(fill, float));
                });
            });
        });

        let mut go = None; // Some(true): done, the window closes; Some(false): on to the settings
        Panel::new("welcome-tips", right).padding(18.0).show(ctx, |ui| {
            ui.subheading(tr!("oxid_settings.good_to_know"));
            ui.space(6.0);
            let w = ui.available_width();
            for (icon, color, text) in tips() {
                ui.horizontal(|ui| {
                    let r = ui.allocate(vec2(28.0, 28.0));
                    {
                        let mut p = ui.painter();
                        p.gradient(r, 8.0, color.lerp(Color::WHITE, 0.14), color, vec2(0.0, 1.0));
                        p.icon(r.center(), 17.0, icon, Color::WHITE);
                    }
                    ui.space(4.0);
                    ui.vertical(w - 44.0, |ui| {
                        ui.label(text);
                    });
                });
                ui.space(8.0);
            }
            let row = Rect { min: vec2(right.min.x + 18.0, right.max.y - 18.0 - 34.0), max: vec2(right.max.x - 18.0, right.max.y - 18.0) };
            let half = ((row.width() - 8.0) / 2.0).floor();
            ui.row_in_rect("go", row, |ui| {
                if ui.add(Button::new(tr!("oxid_settings.more_settings")).width(half)).clicked() {
                    go = Some(false);
                }
                if ui.add(Button::new(tr!("oxid_settings.done")).prominent().width(half)).clicked() {
                    go = Some(true);
                }
            });
        });

        (self.appearance, self.accent, self.search, self.fill) = (appearance, accent, search, fill);
        if size != was {
            self.icon = SIZES[size];
            self.cfg.dock = st::DOCK_HEIGHTS[SIZES[size]];
        }
        self.preview(ctx, Rect { min: vec2(screen.min.x, screen.max.y - preview_h), max: screen.max });

        match go {
            Some(true) => {
                self.flush_pending();
                ctx.host_commands.push(HostCommand::Close);
            }
            Some(false) => {
                self.welcome = false;
                ctx.request_relayout();
            }
            None => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_three_sizes_are_sizes_the_settings_offer() {
        // each one a dock the settings also have, with an icon that fits it (7 px of the height stay free)
        for i in SIZES {
            let (icon, dock) = st::dock_sizes(st::DOCK_ICONS[i], st::DOCK_HEIGHTS[i], 0.0);
            assert_eq!((icon, dock), (st::DOCK_ICONS[i] as f32, st::DOCK_HEIGHTS[i] as f32));
        }
        // every size offered is found again
        assert_eq!(size_of(47), 2);
        assert_eq!(SIZES.map(|i| size_of(st::DOCK_HEIGHTS[i])), [0, 1, 2]);
        assert_eq!((size_of(34), size_of(44)), (0, 1)); // XS and L of the settings: the nearest of the three
    }

    #[test]
    fn a_first_install_is_greeted_once() {
        assert!(st::welcome_due_of(false, false)); // nothing shown, nothing chosen
        assert!(!st::welcome_due_of(true, false)); // shown
        assert!(!st::welcome_due_of(false, true)); // settings from before the page existed: an update, not a first install
    }

    #[test]
    fn maximized_windows_are_said_as_they_behave() {
        assert!(maximized(0, 0).contains("над доком"));
        assert!(maximized(1, 0).contains("выступ") && maximized(1, 1).contains("скрывается") && maximized(1, 2).contains("поверх них"));
    }
}
