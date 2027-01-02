//! Persistent viewer preferences (HKCU\Software\WinRust\PhotoView), theme resolution,
//! canvas background selection, and titlebar metadata formatters.
use std::path::Path;
use winrust_common::reg;
use winrust_common::style::{self, ALL, Pal, PALS, Style, rgb};

const KEY: &str = r"HKCU\Software\WinRust\PhotoView";
const SINGLE_INSTANCE: &str = "SingleInstance";
const DBLCLICK_FULLSCREEN: &str = "DoubleClickFullscreen";

pub(crate) fn single_instance() -> bool {
    reg::get_dword(KEY, SINGLE_INSTANCE).unwrap_or(0) != 0
}

pub(crate) fn toggle_single_instance() -> bool {
    let next = !single_instance();
    reg::set_dword(KEY, SINGLE_INSTANCE, u32::from(next));
    next
}

pub(crate) fn dblclick_fullscreen() -> bool {
    reg::get_dword(KEY, DBLCLICK_FULLSCREEN).unwrap_or(0) != 0
}

pub(crate) fn toggle_dblclick_fullscreen() -> bool {
    let next = !dblclick_fullscreen();
    reg::set_dword(KEY, DBLCLICK_FULLSCREEN, u32::from(next));
    next
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum ThemeMode {
    #[default]
    Auto,
    Light,
    Dark,
}

impl ThemeMode {
    pub(crate) fn next(self) -> Self {
        match self {
            Self::Auto => Self::Light,
            Self::Light => Self::Dark,
            Self::Dark => Self::Auto,
        }
    }
    fn as_str(self) -> &'static str {
        match self { Self::Auto => "auto", Self::Light => "light", Self::Dark => "dark" }
    }
    fn parse(s: &str) -> Self {
        match s.trim() { "light" => Self::Light, "dark" => Self::Dark, _ => Self::Auto }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub(crate) enum CanvasBg {
    #[default]
    Theme,
    DarkGray,
    Black,
    Checker,
}

impl CanvasBg {
    pub(crate) fn next(self) -> Self {
        match self {
            Self::Theme => Self::DarkGray,
            Self::DarkGray => Self::Black,
            Self::Black => Self::Checker,
            Self::Checker => Self::Theme,
        }
    }
    fn as_str(self) -> &'static str {
        match self { Self::Theme => "theme", Self::DarkGray => "dark", Self::Black => "black", Self::Checker => "checker" }
    }
    fn parse(s: &str) -> Self {
        match s.trim() { "dark" => Self::DarkGray, "black" => Self::Black, "checker" => Self::Checker, _ => Self::Theme }
    }
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct Prefs {
    pub(crate) free_zoom: bool,
    pub(crate) show_file_size: bool,
    pub(crate) show_path: bool,
    pub(crate) theme: ThemeMode,
    pub(crate) canvas: CanvasBg,
    pub(crate) pixel_sharp: bool,
    pub(crate) always_on_top: bool,
    pub(crate) wheel_nav: bool,
    pub(crate) pin_toolbar: bool,
    pub(crate) keep_zoom: bool,
}

impl Default for Prefs {
    fn default() -> Self {
        Self {
            free_zoom: true,
            show_file_size: true,
            show_path: true,
            theme: ThemeMode::Auto,
            canvas: CanvasBg::Theme,
            pixel_sharp: true,
            always_on_top: false,
            wheel_nav: false,
            pin_toolbar: false,
            keep_zoom: false,
        }
    }
}

impl Prefs {
    pub(crate) fn load() -> Self {
        let mut p = Self::default();
        let Some(raw) = winrust_common::reg::get_text(KEY, "settings") else { return p };
        p.apply_text(&raw);
        p
    }

    pub(crate) fn save(&self) {
        winrust_common::reg::set_text(KEY, "settings", &self.to_text());
    }

    pub(crate) fn to_text(self) -> String {
        format!(
            "free_zoom={};size={};path={};theme={};canvas={};sharp={};top={};wheel_nav={};pin={};keep_zoom={}",
            u8::from(self.free_zoom),
            u8::from(self.show_file_size),
            u8::from(self.show_path),
            self.theme.as_str(),
            self.canvas.as_str(),
            u8::from(self.pixel_sharp),
            u8::from(self.always_on_top),
            u8::from(self.wheel_nav),
            u8::from(self.pin_toolbar),
            u8::from(self.keep_zoom),
        )
    }

    pub(crate) fn apply_text(&mut self, raw: &str) {
        for part in raw.split(';') {
            let Some((k, v)) = part.split_once('=') else { continue };
            let flag = |s: &str| s.trim() == "1" || s.trim().eq_ignore_ascii_case("true");
            match k.trim() {
                "free_zoom" => self.free_zoom = flag(v),
                "size" => self.show_file_size = flag(v),
                "path" => self.show_path = flag(v),
                "theme" => self.theme = ThemeMode::parse(v),
                "canvas" => self.canvas = CanvasBg::parse(v),
                "sharp" => self.pixel_sharp = flag(v),
                "top" => self.always_on_top = flag(v),
                "wheel_nav" => self.wheel_nav = flag(v),
                "pin" => self.pin_toolbar = flag(v),
                "keep_zoom" => self.keep_zoom = flag(v),
                _ => {}
            }
        }
    }
}

fn builtin_pal(s: Style) -> Pal {
    PALS[ALL.iter().position(|&x| x == s).unwrap_or(0)]
}

/// Resolves `(is_dark, palette)` honouring user override or automatic WinRust/Windows theme tracking.
pub(crate) fn effective_theme(prefs: &Prefs) -> (bool, Pal) {
    match prefs.theme {
        ThemeMode::Light => (false, builtin_pal(Style::Win11Light)),
        ThemeMode::Dark => (true, builtin_pal(Style::Win11Dark)),
        ThemeMode::Auto => {
            if style::following_windows() {
                let light = style::windows_apps_light();
                (!light, builtin_pal(if light { Style::Win11Light } else { Style::Win11Dark }))
            } else {
                (!style::style().light(), *style::pal())
            }
        }
    }
}

/// Canvas COLORREF (0x00BBGGRR) matching current theme/canvas choice.
pub(crate) fn canvas_color(prefs: &Prefs) -> u32 {
    let (dark, p) = effective_theme(prefs);
    match prefs.canvas {
        CanvasBg::DarkGray => rgb(22, 22, 24),
        CanvasBg::Black => rgb(0, 0, 0),
        CanvasBg::Checker => if dark { rgb(30, 30, 34) } else { rgb(232, 232, 236) },
        CanvasBg::Theme => if dark { rgb(22, 22, 24) } else { style::mix(p.bg, rgb(214, 218, 224), 0.25) },
    }
}

/// Canvas background in `[B, G, R]` order for WIC alpha compositing.
pub(crate) fn canvas_bgr(prefs: &Prefs) -> [u8; 3] {
    let c = canvas_color(prefs);
    [((c >> 16) & 0xFF) as u8, ((c >> 8) & 0xFF) as u8, (c & 0xFF) as u8]
}

/// Formats a byte count cleanly as `B`, `KB`, `MB`, or `GB`.
pub(crate) fn format_file_size(bytes: u64) -> String {
    const KB: f64 = 1024.0;
    const MB: f64 = 1024.0 * 1024.0;
    const GB: f64 = 1024.0 * 1024.0 * 1024.0;
    let b = bytes as f64;
    if bytes >= 1024 * 1024 * 1024 {
        format!("{:.2} GB", b / GB)
    } else if bytes >= 1024 * 1024 {
        if bytes >= 100 * 1024 * 1024 { format!("{:.1} MB", b / MB) } else { format!("{:.2} MB", b / MB) }
    } else if bytes >= 1024 {
        format!("{:.1} KB", b / KB)
    } else {
        format!("{bytes} B")
    }
}

/// Middle-truncates a long directory/file path to keep the title bar informative and readable.
pub(crate) fn compact_path(path: &Path, max_chars: usize) -> String {
    let s = path.to_string_lossy();
    let chars: Vec<char> = s.chars().collect();
    if chars.len() <= max_chars || max_chars < 12 {
        return s.into_owned();
    }
    let keep_head = (max_chars - 1) / 3;
    let keep_tail = max_chars - 1 - keep_head;
    let head: String = chars[..keep_head].iter().collect();
    let tail: String = chars[chars.len() - keep_tail..].iter().collect();
    format!("{head}…{tail}")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn prefs_round_trip_preserves_every_option() {
        let orig = Prefs {
            free_zoom: false,
            show_file_size: false,
            show_path: false,
            theme: ThemeMode::Dark,
            canvas: CanvasBg::Checker,
            pixel_sharp: false,
            always_on_top: true,
            wheel_nav: true,
            pin_toolbar: true,
            keep_zoom: true,
        };
        let mut parsed = Prefs::default();
        parsed.apply_text(&orig.to_text());
        assert_eq!(parsed, orig);
    }

    #[test]
    fn file_size_formats_b_kb_mb_gb_cleanly() {
        assert_eq!(format_file_size(512), "512 B");
        assert_eq!(format_file_size(2048), "2.0 KB");
        assert_eq!(format_file_size(5 * 1024 * 1024 + 256 * 1024), "5.25 MB");
        assert_eq!(format_file_size(150 * 1024 * 1024), "150.0 MB");
        assert_eq!(format_file_size(2 * 1024 * 1024 * 1024), "2.00 GB");
    }

    #[test]
    fn compact_path_truncates_middle_when_exceeding_budget() {
        let short = Path::new(r"D:\Photos");
        assert_eq!(compact_path(short, 40), r"D:\Photos");
        let long = Path::new(r"D:\Captures\VeryLongFolderName\SubDirectory\Nested\2026\Pictures");
        let out = compact_path(long, 30);
        assert_eq!(out.chars().count(), 30);
        assert!(out.contains('…'));
        assert!(out.starts_with(r"D:\Captur"));
        assert!(out.ends_with("2026\\Pictures"));
    }
}
