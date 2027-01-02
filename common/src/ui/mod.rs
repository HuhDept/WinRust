//! Window frames, design tokens and accessible WinRust colours.
pub mod tokens;
pub mod chrome;
mod contrast;
pub use contrast::{legible, ratio};

use tokens::*;
use crate::style::rgb;
use windows_sys::Win32::{Graphics::Gdi::*, UI::{Accessibility::{HIGHCONTRASTW, HCF_HIGHCONTRASTON}, WindowsAndMessaging::*}};

/// `a` -> `b` by `t` (0..1), per channel.
pub fn mix(a: u32, b: u32, t: f32) -> u32 {
    let ch = |s: u32| ((a >> s & 255) as f32 * (1.0 - t) + (b >> s & 255) as f32 * t) as u32;
    ch(0) | ch(8) << 8 | ch(16) << 16
}

/// The colours of the shared WinRust style, derived once per paint.
#[derive(Clone, Copy)]
pub struct Theme {
    pub bg: u32,
    pub card: u32,
    pub sep: u32,
    pub accent: u32,
    pub fg: u32,
    pub dim: u32,
    pub square: bool,
    pub light: bool,
    pub themed: bool,
    pub contrast: bool,
    pub good: u32,
    pub warn: u32,
    pub bad: u32,
    pub on_accent: u32,
}

pub fn theme_for(p: &crate::style::Pal, s: crate::style::Style, custom_bg: Option<u32>, card: u32) -> Theme {
    use crate::style as st;
    let (good, warn, bad) = (st::GOOD, st::WARN, st::BAD);
    let light = s.light();
    let bg = custom_bg.filter(|&c| c != u32::MAX).unwrap_or(p.bg);
    let up = |t: f32| mix(bg, p.text, t);
    let accent = if light || s.square() { p.accent } else { mix(p.accent, rgb(255,255,255), 0.32) };
    Theme {
        bg, card, sep: up(0.1), accent, fg: p.text,
        dim: mix(p.dim, p.text, 0.22), square: s.square(), light,
        contrast: false, themed: false, good, warn, bad, on_accent: rgb(255,255,255),
    }.readable()
}

pub fn theme() -> Theme {
    use crate::style::{self as st, CornerMode};
    if let Some(t) = CONTRAST.get() { return t; }
    let r = st::resolved();
    let square = r.corners == CornerMode::Square;
    if let Some(at) = st::atmos::current() {
        let p = at.pal;
        return Theme {
            contrast: false, themed: true, good: at.good, warn: at.warn, bad: at.bad, on_accent: p.bg,
            bg: p.bg, card: at.surface, sep: p.line, accent: p.accent,
            fg: p.text, dim: p.dim, square, light: false,
        }.readable();
    }
    let (good, warn, bad) = (st::GOOD, st::WARN, st::BAD);
    let p = &r.pal;
    let custom_bg = st::custom_colors().map(|c| c[0]).filter(|&c| c != u32::MAX);
    let bg = custom_bg.unwrap_or(p.bg);
    let up = |t: f32| mix(bg, p.text, t);
    let accent = if r.light || square { p.accent } else { mix(p.accent, rgb(255, 255, 255), 0.32) };
    Theme {
        bg, card: st::card(), sep: up(0.1), accent, fg: p.text,
        dim: mix(p.dim, p.text, 0.22), square, light: r.light,
        contrast: false, themed: false, good, warn, bad, on_accent: st::on_accent(),
    }.readable()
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
            bg, fg, dim: fg, accent, card: bg, sep: fg, square: true,
            light: (bg & 255) + (bg >> 8 & 255) + (bg >> 16 & 255) > 382,
            contrast: true, themed: false, good: fg, warn: fg, bad: fg,
            on_accent: GetSysColor(COLOR_HIGHLIGHTTEXT),
        }.readable())
    }
}

thread_local! { static CONTRAST: std::cell::Cell<Option<Theme>> = std::cell::Cell::new(system_contrast()); }

pub fn refresh_accessibility() { CONTRAST.set(system_contrast()); }
