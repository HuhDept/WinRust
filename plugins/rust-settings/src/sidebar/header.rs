//! Sidebar title and the icon column shared by the title, search, navigation and profile.

use super::*;

pub(super) fn header(dpi: i32) -> RECT {
    let p = |v: i32| v * dpi / 96;
    RECT { left: p(space::PANEL), top: p(space::SMALL), right: p(SIDE - space::PANEL), bottom: p(50) }
}

pub(super) fn icon_slot(row: RECT, dpi: i32) -> RECT {
    RECT { right: row.left + tokens::nav::ICON_SLOT * dpi / 96, ..row }
}

pub(super) fn avatar(row: RECT, dpi: i32) -> RECT {
    let p = |v: i32| v * dpi / 96;
    let cx = (row.left + icon_slot(row, dpi).right) / 2;
    RECT { left: cx - p(11), top: row.top + p(5), right: cx + p(11), bottom: row.bottom - p(5) }
}

pub(super) fn labels(ink: &mut Ink, lg: RECT, dpi: i32, t: &Theme) {
    let p = |v: i32| v * dpi / 96;
    let slot = icon_slot(lg, dpi);
    ink.icon(glyph_size::TILE, "\u{E713}", slot, t.accent, DT_CENTER);
    ink.bold(type_scale::APP_TITLE, tr!("rust_settings.settings_2"), RECT { left: slot.right, right: lg.right - p(space::COMPACT), ..lg }, t.fg, DT_LEFT);
}
