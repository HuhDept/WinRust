//! Windows 11 Explorer's own look for the file manager: the colours measured on stock Windows 11 24H2 Explorer
//! (dark) and their Fluent 2 light counterparts (#202020 strip, #2C2C2C address row, #383838 field, #191919 command
//! bar and list, #333333 selection, #3A3A3A hairlines, #1C1C1C status bar). It is used while the file manager shows
//! "Like Windows apps" or a fixed Windows 11 style; every other WinRust style keeps the shared palette.
use winrust_common::style::{Pal, Style, mix, rgb};

/// Logical height of one chrome row: tabs / address row / command bar.
pub(crate) const ROW_H: i32 = 44;
/// Logical height of the whole native chrome: the address row and the command bar (the window has an ordinary title bar).
pub(crate) const ROWS_H: i32 = 2 * ROW_H;

/// The file manager shows the native Windows 11 Explorer look.
pub(crate) fn active() -> bool {
    matches!(winrust_common::style::style(), Style::Win11Dark | Style::Win11Light)
}

fn light() -> bool { winrust_common::style::style().light() }

/// One set of stock Explorer colours (COLORREF).
#[derive(Clone, Copy)]
pub(crate) struct Tok {
    pub strip: u32,   // title / tab strip
    pub tab: u32,     // active tab pill
    pub row2: u32,    // navigation and address row
    pub pill: u32,    // address field
    pub content: u32, // command bar, navigation pane and list
    pub status: u32,  // status bar
    pub sel: u32,     // selected row pill
    pub hover: u32,   // row under the pointer
    pub divider: u32, // hairlines
    pub accent: u32,  // the same accent as the search card and Settings
    pub on_accent: u32,
}

const DARK_TOK: Tok = Tok {
    strip: rgb(0x20, 0x20, 0x20),
    tab: rgb(0x2C, 0x2C, 0x2C),
    row2: rgb(0x2C, 0x2C, 0x2C),
    pill: rgb(0x38, 0x38, 0x38),
    content: rgb(0x19, 0x19, 0x19),
    status: rgb(0x1C, 0x1C, 0x1C),
    sel: rgb(0x33, 0x33, 0x33),
    hover: rgb(0x2C, 0x2C, 0x2C),
    divider: rgb(0x3A, 0x3A, 0x3A),
    accent: rgb(0x60, 0xCD, 0xFF),
    on_accent: rgb(0x00, 0x00, 0x00),
};

const LIGHT_TOK: Tok = Tok {
    strip: rgb(0xF3, 0xF3, 0xF3),
    tab: rgb(0xFF, 0xFF, 0xFF),
    row2: rgb(0xF3, 0xF3, 0xF3),
    pill: rgb(0xFF, 0xFF, 0xFF),
    content: rgb(0xFF, 0xFF, 0xFF),
    status: rgb(0xF3, 0xF3, 0xF3),
    sel: rgb(0xE4, 0xE4, 0xE4),
    hover: rgb(0xF0, 0xF0, 0xF0),
    divider: rgb(0xE0, 0xE0, 0xE0),
    accent: rgb(0x00, 0x67, 0xC0),
    on_accent: rgb(0xFF, 0xFF, 0xFF),
};

pub(crate) fn tok() -> &'static Tok {
    if light() { &LIGHT_TOK } else { &DARK_TOK }
}

/// The shared palette in Windows 11 colours: used by `pal()` while the native look is on (chrome, dialogs, menus).
const PAL_DARK: Pal = Pal {
    bg: rgb(0x20, 0x20, 0x20),
    line: rgb(0x3A, 0x3A, 0x3A),
    hover: rgb(0x2C, 0x2C, 0x2C),
    active: rgb(0x33, 0x33, 0x33),
    accent: rgb(0x60, 0xCD, 0xFF),
    text: rgb(0xFF, 0xFF, 0xFF),
    dim: rgb(0xCD, 0xCD, 0xCD),
};

const PAL_LIGHT: Pal = Pal {
    bg: rgb(0xF3, 0xF3, 0xF3),
    line: rgb(0xE0, 0xE0, 0xE0),
    hover: rgb(0xF0, 0xF0, 0xF0),
    active: rgb(0xE4, 0xE4, 0xE4),
    accent: rgb(0x00, 0x67, 0xC0),
    text: rgb(0x1A, 0x1A, 0x1A),
    dim: rgb(0x5D, 0x5D, 0x5D),
};

pub(crate) fn pal() -> &'static Pal {
    if active() {
        if light() { &PAL_LIGHT } else { &PAL_DARK }
    } else {
        winrust_common::style::pal()
    }
}

/// Hover fill over `base`: a soft lift of the surface toward the text colour (stock Explorer has no separate hover token).
pub(crate) fn lift(base: u32, k: f32) -> u32 {
    mix(base, pal().text, k)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn dark_tokens_are_the_colours_measured_on_stock_windows_11_explorer() {
        let t = &DARK_TOK;
        assert_eq!((t.strip, t.tab, t.row2, t.pill), (rgb(0x20, 0x20, 0x20), rgb(0x2C, 0x2C, 0x2C), rgb(0x2C, 0x2C, 0x2C), rgb(0x38, 0x38, 0x38)));
        assert_eq!((t.content, t.status, t.sel, t.divider), (rgb(0x19, 0x19, 0x19), rgb(0x1C, 0x1C, 0x1C), rgb(0x33, 0x33, 0x33), rgb(0x3A, 0x3A, 0x3A)));
        // the accent is the one the search flyout and Settings use
        assert_eq!(t.accent, rgb(0x60, 0xCD, 0xFF));
        assert_eq!((PAL_DARK.accent, PAL_DARK.dim, PAL_DARK.bg), (t.accent, rgb(0xCD, 0xCD, 0xCD), t.strip));
    }

    #[test]
    fn light_tokens_are_the_fluent_light_counterparts() {
        let t = &LIGHT_TOK;
        assert_eq!((t.strip, t.tab, t.pill, t.content, t.status), (rgb(0xF3, 0xF3, 0xF3), rgb(0xFF, 0xFF, 0xFF), rgb(0xFF, 0xFF, 0xFF), rgb(0xFF, 0xFF, 0xFF), rgb(0xF3, 0xF3, 0xF3)));
        assert_eq!((t.accent, t.on_accent), (rgb(0x00, 0x67, 0xC0), rgb(0xFF, 0xFF, 0xFF)));
        assert_eq!((PAL_LIGHT.accent, PAL_LIGHT.dim, PAL_LIGHT.bg), (t.accent, rgb(0x5D, 0x5D, 0x5D), t.strip));
    }

    #[test]
    fn rows_fill_the_address_row_and_the_command_bar() {
        assert_eq!(ROWS_H, 88);
        assert_eq!(ROWS_H / ROW_H, 2);
    }
}
