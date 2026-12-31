//! Theme-aware palette and the layout of one card in DIP and pixels.

use windows_sys::Win32::Foundation::RECT;
use winrust_common::style::{self, mix};
use winrust_common::widgets::{Kind, Size};

pub const DISPLAY: &str = "Segoe UI Variable Display";
pub const TEXT: &str = "Segoe UI Variable Text";
pub const FALLBACK: &str = "Segoe UI";
/// Absolute floor for readable micro-copy on every card.
pub const MIN_FONT_DIP: f32 = 10.5;

/// Three contrast tiers: primary (opaque), secondary and muted (alpha over the primary ink).
pub const PRI: f32 = 1.0;
pub const SEC: f32 = 0.82;
pub const MUT: f32 = 0.68;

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

/// Relative luminance of a COLORREF per WCAG 2.x.
pub fn luminance(c: u32) -> f32 {
    let f = |v: u32| {
        let s = (v & 0xFF) as f32 / 255.0;
        if s <= 0.04045 { s / 12.92 } else { ((s + 0.055) / 1.055).powf(2.4) }
    };
    let (r, g, b) = (c & 0xFF, (c >> 8) & 0xFF, (c >> 16) & 0xFF);
    0.2126 * f(r) + 0.7152 * f(g) + 0.0722 * f(b)
}

/// WCAG contrast ratio between two opaque COLORREF colours.
pub fn contrast_ratio(a: u32, b: u32) -> f32 {
    let (la, lb) = (luminance(a), luminance(b));
    let (hi, lo) = if la >= lb { (la, lb) } else { (lb, la) };
    (hi + 0.05) / (lo + 0.05)
}

/// Moves `fg` toward white or black until it reaches `min_ratio` against `bg`.
pub fn ensure_contrast(fg: u32, bg: u32, min_ratio: f32) -> u32 {
    if contrast_ratio(fg, bg) >= min_ratio {
        return fg;
    }
    let target = if luminance(bg) < 0.5 { 0x00FF_FFFF } else { 0 };
    for step in 1..=50 {
        let c = mix(fg, target, step as f32 / 50.0);
        if contrast_ratio(c, bg) >= min_ratio {
            return c;
        }
    }
    target
}

/// The 3-tier readable text palette plus accent/status text inks for one card surface.
#[derive(Clone, Copy)]
pub struct Tones {
    pub primary: u32,
    pub secondary: u32,
    pub muted: u32,
    pub accent_text: u32,
    pub warn_text: u32,
    pub surface: u32,
}

pub fn tones_for(light: bool, bg: u32, text: u32, accent: u32) -> Tones {
    let surface = mix(bg, text, if light { 0.02 } else { 0.05 });
    let primary = ensure_contrast(text, surface, 10.0);
    let secondary = ensure_contrast(mix(primary, surface, 1.0 - SEC), surface, 6.0);
    let muted = ensure_contrast(mix(primary, surface, 1.0 - MUT), surface, 4.6);
    Tones {
        primary,
        secondary,
        muted,
        accent_text: ensure_contrast(accent, surface, 4.5),
        warn_text: ensure_contrast(style::WARN, surface, 4.5),
        surface,
    }
}

/// A status/accent ink made readable on the current card surface.
pub fn readable_on(th: &Theme, color: u32) -> u32 {
    ensure_contrast(color, th.card_surface, 4.5)
}

#[derive(Clone, Copy)]
pub struct Theme {
    pub square: bool,
    pub light: bool,
    pub bg: u32,
    pub line: u32,
    pub accent: u32,
    /// Primary ink; secondary/muted are opaque equivalents of `PRI`/`SEC`/`MUT` over the card surface.
    pub text: u32,
    pub secondary: u32,
    pub muted: u32,
    pub accent_text: u32,
    pub warn_text: u32,
    pub card_surface: u32,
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
    let t = tones_for(light, p.bg, p.text, p.accent);
    let base = t.surface;
    let top = mix(base, p.accent, if light { 0.035 } else { 0.08 });
    let hover_top = mix(top, p.text, 0.035);
    let (at, ab) = if light { (0.94, 0.90) } else { (0.92, 0.86) };
    Theme {
        square: s.square(),
        light,
        bg: p.bg,
        line: p.line,
        accent: p.accent,
        text: t.primary,
        secondary: t.secondary,
        muted: t.muted,
        accent_text: t.accent_text,
        warn_text: t.warn_text,
        card_surface: t.surface,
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

    /// Integer pixel font size, never below the 10.5 DIP readable floor.
    pub fn font(&self, dip: f32) -> i32 {
        let d = dip.max(MIN_FONT_DIP);
        (d * self.s).round().max((MIN_FONT_DIP * self.s).ceil()) as i32
    }

    /// A card-relative DIP rectangle snapped to whole physical pixels in the window.
    pub fn tr(&self, x: f32, y: f32, w: f32, h: f32) -> RECT {
        let left = self.card.left + (x * self.s).round() as i32;
        let top = self.card.top + (y * self.s).round() as i32;
        let w = (w * self.s).round().max(1.0) as i32;
        let h = (h * self.s).round().max(1.0) as i32;
        RECT { left, top, right: left + w, bottom: top + h }
    }
}

/// Draws the frosted glass card, its soft shadow, hairline border and light top rim in DIP coordinates.
pub unsafe fn draw_card(g: *mut windows_sys::Win32::Graphics::GdiPlus::GpGraphics, ui: &Ui, hover: bool) {
    unsafe { crate::chrome::draw_glass_card(g, ui, hover) }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn text_tiers_meet_wcag_on_dark_and_light_cards() {
        // Representative dark (Win11Dark, Dock, Mac) and light (Win11Light) WinRust palettes.
        let cases = [
            ("win11dark", false, 0x0020_2020u32, 0x00FF_FFFFu32, 0x00FF_CD60u32),
            ("dock", false, 0x0019_1211u32, 0x00F6_F1F0u32, 0x00FF_867Cu32),
            ("mac", false, 0x0020_1E1Eu32, 0x00F7_F2F2u32, 0x00FF_840Au32),
            ("win11light", true, 0x00F3_F3F3u32, 0x001A_1A1Au32, 0x00C0_6700u32),
        ];
        for (name, light, bg, text, accent) in cases {
            let t = tones_for(light, bg, text, accent);
            let p = contrast_ratio(t.primary, t.surface);
            let s = contrast_ratio(t.secondary, t.surface);
            let m = contrast_ratio(t.muted, t.surface);
            assert!(p >= 10.0, "{name}: primary {p:.2}");
            assert!(s >= 6.0, "{name}: secondary {s:.2}");
            assert!(m >= 4.5, "{name}: muted {m:.2}");
            assert!(contrast_ratio(t.accent_text, t.surface) >= 4.5, "{name}: accent text");
            assert!(contrast_ratio(t.warn_text, t.surface) >= 4.5, "{name}: warn text");
        }
    }

    #[test]
    fn font_floor_is_enforced_in_pixels() {
        let ui = Ui::new(Kind::Cleanup, Size::One, 96, 152, 174);
        assert!(ui.font(6.0) >= 11);
        assert!(ui.font(10.5) >= 11);
        assert!(ui.font(12.0) > ui.font(10.5));
    }
}
