//! Theme-aware palette and the layout of one card in DIP and pixels.

use windows_sys::Win32::Foundation::RECT;
use winrust_common::style::{self, mix};
use winrust_common::widgets::{Kind, Size};

pub const DISPLAY: &str = "Segoe UI Variable Display";
pub const TEXT: &str = "Segoe UI Variable Text";

/// Three text contrast tiers: primary, secondary and muted.
pub const PRI: f32 = 0.95;
pub const SEC: f32 = 0.70;
pub const MUT: f32 = 0.48;

/// Pale silver-blue tint for moon glyphs, mixed with the theme's text colour.
pub fn moon_color(th: &Theme) -> u32 {
    mix(th.text, 0x00EBD0BE, if th.light { 0.55 } else { 0.45 })
}

/// A COLORREF (`0x00BBGGRR`) as a GDI+ ARGB colour.
pub fn to_argb(color: u32, a: f32) -> u32 {
    let a = (a.clamp(0.0, 1.0) * 255.0).round() as u32;
    let r = color & 0xFF;
    let g = (color >> 8) & 0xFF;
    let b = (color >> 16) & 0xFF;
    a << 24 | r << 16 | g << 8 | b
}

#[derive(Clone, Copy)]
pub struct Theme {
    pub square: bool,
    pub light: bool,
    pub bg: u32,
    pub line: u32,
    pub accent: u32,
    pub text: u32,
    pub good: u32,
    pub warn: u32,
    pub bad: u32,
    /// Frosted card background, top and bottom stops (GDI+ ARGB).
    pub card_top: u32,
    pub card_bottom: u32,
    pub card_hover_top: u32,
    pub border: u32,
    pub border_hover: u32,
    pub rim: u32,
    pub track: u32,
}

pub fn theme() -> Theme {
    let p = style::pal();
    let s = style::style();
    let light = s.light();
    let base = mix(p.bg, p.text, if light { 0.02 } else { 0.05 });
    let top = mix(base, p.accent, if light { 0.035 } else { 0.08 });
    let hover_top = mix(top, p.text, 0.035);
    let at = if light { 0.90 } else { 0.88 };
    let ab = if light { 0.84 } else { 0.80 };
    Theme {
        square: s.square(),
        light,
        bg: p.bg,
        line: p.line,
        accent: p.accent,
        text: p.text,
        good: style::GOOD,
        warn: style::WARN,
        bad: style::BAD,
        card_top: to_argb(top, at),
        card_bottom: to_argb(base, ab),
        card_hover_top: to_argb(hover_top, at),
        border: to_argb(mix(p.bg, p.text, if light { 0.18 } else { 0.17 }), 0.44),
        border_hover: to_argb(p.accent, 0.48),
        rim: to_argb(0xFFFFFF, if light { 0.56 } else { 0.16 }),
        track: to_argb(mix(p.bg, p.text, if light { 0.12 } else { 0.15 }), 0.60),
    }
}

/// One widget card in both DIP (card-relative) and physical pixels.
pub struct Ui {
    pub kind: Kind,
    pub size: Size,
    pub s: f32,
    /// Card rectangle inside the window, in pixels.
    pub card: RECT,
    /// Card width and height in DIP.
    pub cw: f32,
    pub ch: f32,
    pub radius: f32,
    pub theme: Theme,
}

impl Ui {
    pub fn new(kind: Kind, size: Size, dpi: i32, w: i32, h: i32) -> Ui {
        let s = crate::geom::scale(dpi);
        let card = crate::geom::card_in_window(w, h, dpi);
        let cw = (card.right - card.left) as f32 / s;
        let ch = (card.bottom - card.top) as f32 / s;
        let theme = theme();
        let radius = crate::geom::card_radius(size, theme.square);
        Ui { kind, size, s, card, cw, ch, radius, theme }
    }

    /// Font size in pixels for a size in DIP.
    pub fn font(&self, dip: f32) -> i32 {
        (dip * self.s).round().max(8.0) as i32
    }

    /// A card-relative DIP rectangle as a pixel rectangle in the window.
    pub fn tr(&self, x: f32, y: f32, w: f32, h: f32) -> RECT {
        let left = self.card.left + (x * self.s).round() as i32;
        let top = self.card.top + (y * self.s).round() as i32;
        RECT { left, top, right: left + (w * self.s).round() as i32, bottom: top + (h * self.s).round() as i32 }
    }

}

/// Draws the frosted glass card, its soft shadow, hairline border and light top rim in DIP coordinates.
pub unsafe fn draw_card(g: *mut windows_sys::Win32::Graphics::GdiPlus::GpGraphics, ui: &Ui, hover: bool) {
    unsafe { crate::chrome::draw_glass_card(g, ui, hover) }
}
