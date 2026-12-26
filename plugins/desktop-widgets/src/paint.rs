//! One card frame: glass surface and the widget content of the kind.

use windows_sys::Win32::Graphics::GdiPlus::GpGraphics;
use winrust_common::widgets::Kind;
use crate::providers::{
    apps_view, battery_view, calendar, cleanup_view, clock, focus_view, github_view, media_view, notes_view, prayer_view, screentime_view, storage_view,
    system_view, weather_view,
};
use crate::text::Texts;
use crate::theme::Ui;

/// Draws the shapes and collects the texts of one card. Call inside `gfx::with_card`.
pub unsafe fn card(g: *mut GpGraphics, ui: &Ui, hover: bool, t: &mut Texts) {
    unsafe {
        crate::theme::draw_card(g, ui, hover);
        match ui.kind {
            Kind::Clock => clock::draw(g, ui, t),
            Kind::Weather => weather_view::draw(g, ui, t),
            Kind::System => system_view::draw(g, ui, t),
            Kind::Storage => storage_view::draw(g, ui, t),
            Kind::Battery => battery_view::draw(g, ui, t),
            Kind::Media => media_view::draw(g, ui, t),
            Kind::Calendar => calendar::draw(g, ui, t),
            Kind::Focus => focus_view::draw(g, ui, t),
            Kind::Notes => notes_view::draw(g, ui, t),
            Kind::Apps => apps_view::draw(g, ui, t),
            Kind::ScreenTime => screentime_view::draw(g, ui, t),
            Kind::Cleanup => cleanup_view::draw(g, ui, t),
            Kind::GitHub => github_view::draw(g, ui, t),
            Kind::Prayer => prayer_view::draw(g, ui, t),
        }
        crate::chrome::card_label(g, ui, t);
    }
}
