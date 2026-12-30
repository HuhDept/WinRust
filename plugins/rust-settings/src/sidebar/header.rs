//! The Settings header shares its hit targets with the window drag area.

use super::*;

/// Layout and both hit tests share the same rectangles, including the former gap.
pub(super) fn header(dpi: i32, show_mini: bool) -> (RECT, Option<RECT>) {
    let p = |v: i32| v * dpi / 96;
    let (top, bot) = if crate::chrome_classic::has_classic_titlebar(&winrust_common::style::resolved()) {
        (34, 86)
    } else {
        (16, 72)
    };
    let logo = RECT { left: p(16), top: p(top), right: p(if show_mini { SIDE - 66 } else { SIDE - 16 }), bottom: p(bot) };
    let button = show_mini.then(|| RECT { left: p(SIDE - 60), right: p(SIDE - 16), ..logo });
    (logo, button)
}

pub(crate) fn header_at(dpi: i32, show_mini: bool, x: i32, y: i32) -> Option<Nav> {
    let (logo, button) = header(dpi, show_mini);
    let within = |r: RECT| x >= r.left && x < r.right && y >= r.top && y < r.bottom;
    if button.is_some_and(within) { Some(Nav::Mini) }
    else { within(logo).then_some(Nav::Logo) }
}

pub(super) fn labels(ink: &mut Ink, lg: RECT, mini: Option<RECT>, dpi: i32, t: &Theme) {
    let p = |v: i32| v * dpi / 96;
    ink.icon(17.0, "\u{E713}", RECT { left: lg.left + p(10), top: lg.top + p(12), right: lg.left + p(42), bottom: lg.top + p(44) }, t.on_accent, DT_CENTER);
    if let Some(rect) = mini { mini_label(ink, rect, dpi, t); }
    let tx = lg.left + p(48);
    ink.bold(14.0, tr!("rust_settings.settings_2"), RECT { left: tx, top: lg.top + p(9), right: lg.right - p(8), bottom: lg.top + p(29) }, t.fg, DT_LEFT);
    ink.body(12.0, tr!("rust_settings.system_overview"), RECT { left: tx, top: lg.top + p(28), right: lg.right - p(8), bottom: lg.top + p(47) }, t.dim, DT_LEFT);
}

fn mini_label(ink: &mut Ink, mini: RECT, dpi: i32, t: &Theme) {
    let p = |v: i32| v * dpi / 96;
    let mini_ink = if t.light || t.square { t.fg } else { mix(t.accent, t.fg, 0.35) };
    ink.icon(17.0, "\u{E8E2}", RECT { top: mini.top + p(7), bottom: mini.top + p(31), ..mini }, mini_ink, DT_CENTER);
    ink.bold(11.0, tr!("rust_settings.mini"), RECT { top: mini.top + p(30), bottom: mini.bottom - p(6), ..mini }, t.fg, DT_CENTER);
}
