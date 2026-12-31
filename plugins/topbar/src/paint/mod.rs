//! topbar: drawing the bar.
//! (split out of main.rs; shares its items through `super::*`).

use super::*;

pub(crate) mod atmosphere;
mod caelestia;
mod caelestia_bar;
mod app_logo;
pub(crate) mod caelestia_text;
pub(crate) mod symbols;
pub(crate) use caelestia::{secondary, symbol, symbol_px, window_label, STATUS_SLOT};
pub(crate) use winrust_common::style::caelestia_ini::setting;
mod bar;
mod battery;
mod gaps;
mod frosted;
mod icons;
mod logo;
mod scaled;
mod logo_classic;
mod scope;
mod side_clock;
mod side_clock_rot;
pub(crate) mod start_icon;
mod strip;
mod surface;
mod vertical;
mod win7;
mod win7_orb_sprite;
pub(crate) mod win10;
pub(crate) mod xp_bar;
#[cfg(test)]
mod paint_tests;

thread_local! {
    // the running-app mark's own colour per app, by exe path (lower case): "path\tRRGGBB" lines
    pub(super) static MARK_COLORS: RefCell<Option<HashMap<String, u32>>> = const { RefCell::new(None) };
    pub(super) static BG: Cell<(HDC, HBITMAP, u64)> = const { Cell::new((null_mut(), null_mut(), 0)) }; // cached background layer and its key
    static FRAME: Cell<surface::FrameBuf> = const { Cell::new(surface::FrameBuf::EMPTY) }; // reusable offscreen back buffer
}

pub(crate) use bar::{paint, row as bar_row};
pub(crate) use vertical::side_button_bg;
pub(crate) use battery::{CHARGING, SAVER, battery_color, battery_icon, battery_moves, bolt, inner_bolt_rect};
pub(crate) use icons::{
    app_mark, app_pill, clear_exe_icons, fill, fill_flat, icon_of, mark_colors, set_mark_color, task_icon, text, tray_attention,
};
pub(crate) use logo::{
    StartLogoStyle, glyph_px, is_start_hot_corner, is_win7_start_orb, is_xp_start_pill,
    start_button_width, start_hot_corner_revealed, start_hot_corner_trigger_px, start_logo,
};
pub(crate) use scaled::text_scaled;
#[cfg(test)]
pub(crate) use logo::{ResolvedStartLogo, resolve_start_logo};
pub(crate) use side_clock::{NARROW_PAD_X, paint_vert_clock, side_clock_rect, vert_clock_h};
pub(crate) use strip::{draw_widgets, invalidate_widgets};
pub(crate) use atmosphere::sync_opaque_maximized;
pub(crate) use surface::{
    FrameBuf, back_buffer, bar_alpha, bar_alpha_for, bar_background, bar_btn_inset, bar_btn_rad,
    bar_compact_icon, bar_fonts, bar_label_pad, bar_mark_gap, composite_pixel, frame_buffer, key_of, layer, present, take_background,
};
pub(crate) use win7::win7_layer;
#[cfg(test)]
pub(crate) use icons::parse_mark_colors;
#[cfg(test)]
pub(crate) use surface::bar_fonts_key;
#[cfg(test)]
pub(crate) use surface::background;
