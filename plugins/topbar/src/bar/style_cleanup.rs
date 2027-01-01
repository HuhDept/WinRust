//! Style transition detection and inactive Oxid/Liquid resource teardown for the main bar timer.

use crate::*;

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) struct StyleTransition {
    pub(crate) style_changed: bool,
    pub(crate) stop_liquid_all: bool,
    pub(crate) stop_liquid_gpu: bool,
    pub(crate) release_mac: bool,
}

/// Decides which Oxid/Liquid resources to tear down when `(style, glass_cfg.liquid)` changes.
pub(crate) fn style_transition(prev: Option<(i18n::style::Style, bool)>, cur: (i18n::style::Style, bool)) -> StyleTransition {
    let Some((old_style, old_liquid)) = prev else {
        return StyleTransition { style_changed: false, stop_liquid_all: false, stop_liquid_gpu: false, release_mac: false };
    };
    let style_changed = old_style != cur.0;
    let left_glass = old_style.glass() && !cur.0.glass();
    let turned_off_liquid = cur.0.glass() && old_liquid && !cur.1;
    StyleTransition {
        style_changed,
        stop_liquid_all: left_glass,
        stop_liquid_gpu: !left_glass && turned_off_liquid,
        release_mac: left_glass,
    }
}

thread_local! {
    static LAST_STYLE: Cell<Option<(i18n::style::Style, bool)>> = const { Cell::new(None) };
}

/// Releases Liquid GPU / Oxid-only resources whenever the active style or `liquid` toggle does not use them.
pub(crate) unsafe fn cleanup_inactive_style() {
    liquid::sync_gpu();
    if !mac() {
        shelf::release();
        mac::release_unused();
    }
}

/// Applies a full style transition (from a broadcast or a direct `style.txt` edit on disk).
pub(crate) unsafe fn apply_style_change(hwnd: HWND) {
    let cur = (style(), i18n::style::glass_cfg().liquid);
    LAST_STYLE.set(Some(cur));
    winrust_common::dwrite::invalidate_formats();
    icon_contrast::clear_cache();
    tray_grid::invalidate();
    cleanup_inactive_style();
    clear_clock_prefs();
    reload_icons();
    relook(true);
    crate::frame::sync(); // start the Caelestia frame as soon as the style changes
    second::invalidate();
    crate::paint::atmosphere::refresh_popups();
    island::update();
    notify_ui::on_theme_changed();
    if !hwnd.is_null() {
        InvalidateRect(hwnd, null(), 0);
    }
}

/// Detects direct edits to `style.txt` or `glass.txt` that arrived without `WinRustStyleChanged`.
pub(super) unsafe fn poll_style_change(hwnd: HWND) {
    let cur = (style(), i18n::style::glass_cfg().liquid);
    let tr = style_transition(LAST_STYLE.get(), cur);
    if LAST_STYLE.get().is_none() {
        LAST_STYLE.set(Some(cur));
        return;
    }
    if tr.style_changed {
        apply_style_change(hwnd);
    } else if tr.stop_liquid_gpu {
        LAST_STYLE.set(Some(cur));
        liquid::sync_gpu();
        InvalidateRect(hwnd, null(), 0);
        second::invalidate();
    } else {
        LAST_STYLE.set(Some(cur));
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use i18n::style::Style;

    #[test]
    fn style_transition_tears_down_oxid_and_liquid_resources_cleanly() {
        assert_eq!(
            style_transition(None, (Style::Mac, true)),
            StyleTransition { style_changed: false, stop_liquid_all: false, stop_liquid_gpu: false, release_mac: false }
        );
        assert_eq!(
            style_transition(Some((Style::Mac, true)), (Style::Mac, true)),
            StyleTransition { style_changed: false, stop_liquid_all: false, stop_liquid_gpu: false, release_mac: false }
        );
        assert_eq!(
            style_transition(Some((Style::Normal, false)), (Style::Normal, false)),
            StyleTransition { style_changed: false, stop_liquid_all: false, stop_liquid_gpu: false, release_mac: false }
        );
        assert_eq!(
            style_transition(Some((Style::Mac, true)), (Style::Normal, true)),
            StyleTransition { style_changed: true, stop_liquid_all: true, stop_liquid_gpu: false, release_mac: true }
        );
        assert_eq!(
            style_transition(Some((Style::Normal, true)), (Style::Mac, true)),
            StyleTransition { style_changed: true, stop_liquid_all: false, stop_liquid_gpu: false, release_mac: false }
        );
        assert_eq!(
            style_transition(Some((Style::Mac, true)), (Style::Mac, false)),
            StyleTransition { style_changed: false, stop_liquid_all: false, stop_liquid_gpu: true, release_mac: false }
        );
        assert_eq!(
            style_transition(Some((Style::Mac, false)), (Style::Mac, true)),
            StyleTransition { style_changed: false, stop_liquid_all: false, stop_liquid_gpu: false, release_mac: false }
        );
        assert_eq!(
            style_transition(Some((Style::Normal, false)), (Style::Win11Dark, false)),
            StyleTransition { style_changed: true, stop_liquid_all: false, stop_liquid_gpu: false, release_mac: false }
        );
    }
}
