//! Window, typography and contrast shared by Settings and Shortcuts.
pub mod tokens;
pub mod chrome;
mod contrast;
pub use contrast::{legible, ratio};
mod surfaces;
pub use surfaces::Surfaces;
mod ink;
pub use ink::Ink;

use tokens::*;
use crate::style::rgb;
use windows_sys::Win32::{Foundation::RECT, Graphics::Gdi::*, UI::{Accessibility::{HIGHCONTRASTW, HCF_HIGHCONTRASTON}, WindowsAndMessaging::*}};

/// `a` -> `b` by `t` (0..1), per channel.
pub fn mix(a: u32, b: u32, t: f32) -> u32 {
    let ch = |s: u32| ((a >> s & 255) as f32 * (1.0 - t) + (b >> s & 255) as f32 * t) as u32;
    ch(0) | ch(8) << 8 | ch(16) << 16
}

/// The colours of the shared WinRust style, derived once per paint.
#[derive(Clone, Copy, PartialEq)]
pub struct Theme {
    pub bg: u32,
    pub card: u32,
    /// Stable fills independent of user-selected text and contrast correction.
    pub surfaces: Option<Surfaces>,
    pub sep: u32,
    pub hover: u32,
    pub accent: u32,
    pub fg: u32,
    pub dim: u32,
    pub off: u32,
    pub square: bool,
    pub light: bool,
    pub themed: bool,
    pub contrast: bool,
    pub good: u32,
    pub online: Option<u32>,
    pub warn: u32,
    pub bad: u32,
    pub on_accent: u32,
}

pub fn theme_for(p: &crate::style::Pal, s: crate::style::Style, custom_bg: Option<u32>, card: u32) -> Theme {
    let custom = custom_bg.map(|bg| {
        let mut colors = [u32::MAX; 8];
        colors[0] = bg;
        colors
    });
    palette_theme(p, s, custom, card).readable()
}

/// Apply palette overrides before contrast correction, so each slot can be tested independently.
fn palette_theme(p: &crate::style::Pal, s: crate::style::Style, custom: Option<[u32; 8]>, card: u32) -> Theme {
    use crate::style as st;
    let (good, warn, bad) = (st::GOOD, st::WARN, st::BAD);
    let light = s.light();
    let slot = |i: usize| custom.map(|c| c[i]).filter(|&c| c != u32::MAX);
    let background = slot(0);
    let surface_base = if background.is_some() || slot(5).is_some() {
        if s == st::Style::Mac && light { Some(&st::MAC_LIGHT) }
        else { st::ALL.iter().position(|&v| v == s).map(|i| &st::PALS[i]) }
    } else { None };
    let base = surface_base.unwrap_or(p);
    let up = |t: f32| mix(base.bg, base.text, t);
    // With an explicit canvas colour the palette already contains all the other slots.
    let keep = |i, color, fallback| if background.is_some() || slot(i).is_some() { color } else { fallback };
    let accent = if light || s.square() { p.accent } else { mix(p.accent, rgb(255,255,255), 0.32) };
    Theme {
        bg: background.unwrap_or(p.bg), card, surfaces: surface_base.map(|p| Surfaces::preset(p, light)), fg: p.text,
        sep: keep(1, p.line, up(0.1)), hover: keep(2, p.hover, mix(card, base.text, 0.045)),
        off: keep(3, p.active, up(0.2)), accent: keep(4, p.accent, accent),
        dim: keep(6, p.dim, mix(p.dim, base.text, 0.22)), square: s.square(), light,
        contrast: false, themed: false, online: None, good, warn, bad, on_accent: rgb(255,255,255),
    }
}

pub fn theme() -> Theme {
    current_theme(false)
}

/// Settings and Shortcuts share the same custom canvas and control fills.
pub fn settings_theme() -> Theme {
    current_theme(true)
}

fn current_theme(settings: bool) -> Theme {
    use crate::style as st;
    if let Some(t) = contrast_theme() { return t; }
    let s = st::style();
    if let Some(at) = st::atmos::current() {
        let p = at.pal;
        return Theme {
            contrast: false, themed: true, online: Some(at.online), good: at.good, warn: at.warn, bad: at.bad, on_accent: p.bg,
            bg: p.bg, card: at.surface, surfaces: None, sep: p.line, hover: p.hover, accent: p.accent,
            fg: p.text, dim: p.dim, off: mix(p.bg, p.text, 0.24), square: s.square(), light: false,
        }.readable();
    }
    let colors = st::custom_colors();
    let t = palette_theme(st::pal(), s, colors, st::card());
    if settings && let Some(c) = colors && c[0] != u32::MAX { t.on_canvas(c) } else { t.readable() }
}

/// A quiet edge in ordinary themes. Keep the system foreground in contrast mode.
pub fn frame_color(t: &Theme) -> u32 {
    if t.contrast { t.fg } else { mix(t.bg, t.fg, surface::WINDOW_EDGE) }
}

fn system_contrast() -> Option<Theme> {
    let mut info = HIGHCONTRASTW { cbSize: size_of::<HIGHCONTRASTW>() as u32, ..Default::default() };
    unsafe {
        if SystemParametersInfoW(SPI_GETHIGHCONTRAST, info.cbSize, (&raw mut info).cast(), 0) == 0 || info.dwFlags & HCF_HIGHCONTRASTON == 0 { return None; }
        let (bg, fg) = (GetSysColor(COLOR_WINDOW), GetSysColor(COLOR_WINDOWTEXT));
        let accent = GetSysColor(COLOR_HIGHLIGHT);
        Some(Theme {
            bg, fg, dim: fg, accent, card: bg, surfaces: None, sep: fg, hover: accent, off: fg, square: true,
            light: (bg & 255) + (bg >> 8 & 255) + (bg >> 16 & 255) > 382,
            contrast: true, themed: false, good: fg, warn: fg, bad: fg, online: Some(fg),
            on_accent: GetSysColor(COLOR_HIGHLIGHTTEXT),
        }.readable())
    }
}

thread_local! { static CONTRAST: std::cell::Cell<Option<Theme>> = std::cell::Cell::new(system_contrast()); }

pub fn contrast_theme() -> Option<Theme> { CONTRAST.get() }
fn system_scale() -> f64 {
    windows::UI::ViewManagement::UISettings::new().and_then(|s| s.TextScaleFactor()).unwrap_or(1.0)
}

thread_local! { static TEXT_SCALE: std::cell::Cell<f64> = std::cell::Cell::new(system_scale()); }
pub fn text_scale() -> f64 { TEXT_SCALE.get() }
pub fn refresh_accessibility() {
    CONTRAST.set(system_contrast());
    TEXT_SCALE.set(system_scale());
}

/// Fallback faces in the order consumed by Ink. The caller owns the GDI handles.
pub fn fonts(dpi: i32, face: &str) -> [isize; 7] {
    let font = |h: f32, w: i32, face: &str| unsafe { CreateFontW(-((h * dpi as f32 / 96.0).round() as i32), 0, 0, 0, w, 0, 0, 0, 1, 0, 0, 5, 0, face.encode_utf16().chain([0]).collect::<Vec<_>>().as_ptr()) as isize };
    let icons = crate::style::icon_face();
    [
        font(type_scale::BODY.px(), type_scale::REGULAR, face),
        font(type_scale::PAGE.px(), type_scale::SEMIBOLD, face),
        font(glyph_size::NAV.px(), type_scale::REGULAR, icons),
        font(type_scale::CAPTION.px(), type_scale::REGULAR, face),
        font(type_scale::BODY.px(), type_scale::SEMIBOLD, face),
        font(glyph_size::CHECK.px(), type_scale::REGULAR, icons),
        font(glyph_size::CAPTION.px(), type_scale::REGULAR, icons),
    ]
}

mod edit;
pub use edit::{edit_field, place_edit, place_inline_edit};
