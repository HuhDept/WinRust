//! Start panel GPU renderer: the list, search bar, mod-store banner, letter rail and footer are built as rust-glass
//! commands and alpha-blitted into the frame DIB; the rest of the panel stays GDI.
//!
//! The thread-local Headless uses the same Vulkan/card guard as the liquid worker. Device loss is recovered once
//! with fresh image uploads; a failed or unavailable device is remembered so later paints fall back to GDI without
//! retrying setup or logging on every frame.
//!
//! Icons come from `DrawIconEx` and a per-app, per-size disk cache in `%APPDATA%\WinRust\gpu-icon-cache`, written
//! only below a verified non-reparse AppData directory. The cache is an acceleration only.
use super::*;
use rust_glass::prelude::*;

/// One drawing command of the list, in physical pixels. Colors are ARGB (alpha in the top byte).
#[derive(Clone)]
pub(crate) enum Cmd {
    Fill { r: [i32; 4], color: u32, rad: i32 },
    /// `key` identifies the app (stable across launches, the disk cache is keyed with it); `ic` is the HICON
    /// handle when it has loaded, 0 while it is still on its way (the disk cache serves the icon instead).
    Icon { key: String, ic: isize, x: i32, y: i32, size: i32 },
    /// A folder glyph from the icon font (the group rows in the list): `ch` is the Segoe Fluent codepoint,
    /// `color` is ARGB; rasterized white and alpha-tinted accent, like the GDI glyph draw.
    Glyph { ch: char, x: i32, y: i32, size: i32, color: u32 },
    Text { r: [i32; 4], text: String, font: Font, color: u32, align: u8 }, // 0 left, 1 center, 2 right
}

/// The panel's fonts, as draw.rs builds them (size is scaled at draw time).
#[derive(Clone, Copy)]
pub(crate) enum Font {
    Txt,
    Semi,
    Small,
    Label,
}

impl Font {
    fn style(self, size: f32) -> TextStyle {
        match self {
            Font::Semi | Font::Label => TextStyle::new(size).weight(Weight::Semibold),
            Font::Txt | Font::Small => TextStyle::new(size),
        }
    }

    fn px(self) -> i32 {
        match self {
            Font::Txt | Font::Semi => 13,
            Font::Small | Font::Label => 12,
        }
    }
}

/// Whether the Start list is drawn on the GPU: the shared Start menu preference set by rust-settings'
/// Personalization switch (default on). Off in the unit tests: their windows outlive the test thread and would
/// drop the GPU state during thread-local teardown.
pub(crate) fn enabled() -> bool {
    !cfg!(test) && crate::start_prefs::current().gpu
}

mod icons;
mod paint;
mod render;
pub(crate) use render::draw;
