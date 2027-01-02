//! User-facing names. Keep executable IDs searchable without showing them in navigation.
use crate::Tool;

pub(crate) fn tool(t: Tool) -> &'static str {
    let full = t.name();
    full.rsplit_once(" (").or_else(|| full.rsplit_once('（')).map_or(full, |(s, _)| s.trim_end())
}

pub(crate) fn toggle() -> &'static str {
    tr!("rust_shortcuts.show_uninstalled")
}

pub(crate) fn reset() -> &'static str {
    tr!("rust_shortcuts.reset_defaults_ui")
}

pub(crate) fn global() -> &'static str {
    tr!("rust_shortcuts.global")
}

pub(crate) fn local() -> &'static str {
    tr!("rust_shortcuts.in_window")
}

pub(crate) fn cancel() -> &'static str {
    tr!("rust_shortcuts.cancel")
}

pub(crate) fn disable() -> &'static str {
    tr!("rust_shortcuts.disable")
}

pub(crate) fn record() -> &'static str {
    tr!("rust_shortcuts.press_shortcut_ui")
}

pub(crate) fn search() -> &'static str {
    tr!("rust_shortcuts.search_shortcuts_ui")
}

pub(crate) fn title() -> &'static str {
    tr!("rust_shortcuts.shortcuts")
}

pub(crate) fn all() -> &'static str {
    tr!("rust_shortcuts.all_shortcuts")
}

pub(crate) fn unavailable() -> &'static str {
    tr!("rust_shortcuts.not_installed")
}

pub(crate) fn empty() -> &'static str {
    tr!("rust_shortcuts.no_shortcuts_found")
}

pub(crate) fn clear() -> &'static str {
    tr!("rust_shortcuts.clear_search")
}

pub(crate) fn confirm(n: usize) -> String {
    trf!("rust_shortcuts.reset_shortcuts", n)
}

pub(crate) fn section(act: crate::sc::Action) -> &'static str {
    use crate::sc::Action::*;
    match act {
        BarScreenshot | BarSnip | BarPinClipboard | BarPinsVisible | BarPinsPass | BarRecord =>
            tr!("rust_shortcuts.screenshots_and_recording"),
        BarClip | BarEmoji | BarPowerMenu | BarToggle | BarHdr =>
            tr!("rust_shortcuts.system_controls"),
        BarTile | BarAlwaysOnTop | BarCloseWindow | BarSnapLeft | BarSnapRight | BarSnapUp | BarSnapDown |
        BarMoveLeftMonitor | BarMoveRightMonitor | BarMinimizeAll | BarRestoreAll | BarMinimizeOthers =>
            tr!("rust_shortcuts.window_management"),
        Desktop1 | Desktop2 | Desktop3 | DesktopPrev =>
            tr!("rust_shortcuts.virtual_desktops"),
        _ if act.id().starts_with("tiler.") =>
            tr!("rust_shortcuts.window_tiling"),
        _ => tool(act.tool()),
    }
}
