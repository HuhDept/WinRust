//! Windows 11 (24H2) Fluent tokens for the Settings window.
//!
//! Settings keeps its own Windows colours instead of the WinRust style (as the Task Manager and the search card do):
//! surfaces, text, accent and control states come from Windows 11 dark/light values and follow Windows' app mode
//! (`AppsUseLightTheme`). No glass, no glow, square-ish Fluent controls.
use super::*;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering::Relaxed};
use winrust_common::style::rgb;

static LIGHT: AtomicBool = AtomicBool::new(false);
static READ_AT: AtomicU64 = AtomicU64::new(0);

/// Windows' app mode: `AppsUseLightTheme` under HKCU (missing or 0 = dark, as Windows 11 ships it).
fn system_light() -> bool {
    use windows_sys::Win32::System::Registry::{HKEY_CURRENT_USER, RegGetValueW};
    let (key, value) = (wide(r"Software\Microsoft\Windows\CurrentVersion\Themes\Personalize"), wide("AppsUseLightTheme"));
    let (mut data, mut size) = (0u32, 4u32);
    let rc = unsafe { RegGetValueW(HKEY_CURRENT_USER, key.as_ptr(), value.as_ptr(), 0x10, null_mut(), &mut data as *mut u32 as *mut _, &mut size) };
    rc == 0 && data != 0
}

/// Cached for about a second, like the other look files: a switch in Windows' Settings shows up on the next frames.
pub(crate) fn light() -> bool {
    use windows_sys::Win32::System::SystemInformation::GetTickCount64;
    let now = unsafe { GetTickCount64() };
    let at = READ_AT.load(Relaxed);
    if at == 0 || now.saturating_sub(at) >= 1000 {
        LIGHT.store(system_light(), Relaxed);
        READ_AT.store(now.max(1), Relaxed);
    }
    LIGHT.load(Relaxed)
}

/// The UI face: Segoe UI Variable Text on Windows 11, the stock Segoe UI on older Windows.
pub(crate) fn ui_face() -> &'static str {
    static FACE: std::sync::OnceLock<&'static str> = std::sync::OnceLock::new();
    FACE.get_or_init(|| if path_has_segoe_variable() { "Segoe UI Variable Text" } else { "Segoe UI" })
}

fn path_has_segoe_variable() -> bool {
    std::path::PathBuf::from(winrust_common::launch::windows_dir()).join("Fonts").join("SegUIVar.ttf").is_file()
}

/// The dark (Windows 11 dark mode) or light palette, as the app's `Theme`.
pub(crate) fn theme(light: bool) -> Theme {
    if light {
        // light: #F3F3F3 window, white cards, #0067C0 accent, dark text
        Theme {
            bg: rgb(0xF3, 0xF3, 0xF3),
            card: rgb(0xFF, 0xFF, 0xFF),
            sep: rgb(0xE0, 0xE0, 0xE0),
            hover: rgb(0xEA, 0xEA, 0xEA),
            accent: rgb(0x00, 0x67, 0xC0),
            fg: rgb(0x1A, 0x1A, 0x1A),
            dim: rgb(0x5D, 0x5D, 0x5D),
            off: rgb(0x8A, 0x8A, 0x8A),
            square: false,
            glass: false,
            light: true,
            themed: false,
            good: rgb(0x0F, 0x7B, 0x0F),
            online: None,
            warn: rgb(0x9D, 0x5D, 0x00),
            bad: rgb(0xC4, 0x2B, 0x1C),
            on_accent: rgb(0xFF, 0xFF, 0xFF),
        }
    } else {
        // dark: #202020 window, #2B2B2B cards, #60CDFF accent, #CDCDCD secondary text
        Theme {
            bg: rgb(0x20, 0x20, 0x20),
            card: rgb(0x2B, 0x2B, 0x2B),
            sep: rgb(0x38, 0x38, 0x38),
            hover: rgb(0x33, 0x33, 0x33),
            accent: rgb(0x60, 0xCD, 0xFF),
            fg: rgb(0xFF, 0xFF, 0xFF),
            dim: rgb(0xCD, 0xCD, 0xCD),
            off: rgb(0x8A, 0x8A, 0x8A),
            square: false,
            glass: false,
            light: false,
            themed: false,
            good: rgb(0x6C, 0xCB, 0x5F),
            online: None,
            warn: rgb(0xFC, 0xE1, 0x00),
            bad: rgb(0xFF, 0x99, 0xA4),
            on_accent: rgb(0x00, 0x00, 0x00),
        }
    }
}

/// The window's current native theme.
pub(crate) fn current() -> Theme {
    theme(light())
}

/// Corner diameter for Win11 cards: callers pass a pill-like diameter (`rd(28)` at 96 DPI); Fluent cards use a smaller
/// corner (about 6 DIP instead of 14).
pub(crate) fn card_d(d: i32) -> i32 {
    (d * 3 / 7).max(4)
}

/// Corner diameter for fields and buttons: about 4 DIP instead of the caller's pill radius.
pub(crate) fn field_d(d: i32) -> i32 {
    (d / 2).max(3)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn native_palettes_match_windows_11() {
        let d = theme(false);
        let l = theme(true);
        assert_eq!((d.bg, d.card, d.accent, d.fg, d.dim), (rgb(0x20, 0x20, 0x20), rgb(0x2B, 0x2B, 0x2B), rgb(0x60, 0xCD, 0xFF), rgb(0xFF, 0xFF, 0xFF), rgb(0xCD, 0xCD, 0xCD)));
        assert_eq!(d.on_accent, rgb(0x00, 0x00, 0x00));
        assert_eq!(l.on_accent, rgb(0xFF, 0xFF, 0xFF));
        assert_eq!((l.bg, l.card, l.accent, l.fg, l.dim), (rgb(0xF3, 0xF3, 0xF3), rgb(0xFF, 0xFF, 0xFF), rgb(0x00, 0x67, 0xC0), rgb(0x1A, 0x1A, 0x1A), rgb(0x5D, 0x5D, 0x5D)));
        for t in [d, l] {
            assert!(!t.themed && !t.glass && !t.square);
            assert_ne!(t.card, t.bg);
            assert_ne!(t.hover, t.card);
        }
        assert!(!d.light && l.light);
    }

    #[test]
    fn native_corners_are_flatter_than_pills() {
        assert!(card_d(28) < 28 && card_d(28) >= 4);
        assert!(field_d(16) < 16 && field_d(16) >= 3);
        assert!(card_d(0) >= 4 && field_d(0) >= 3);
    }
}
