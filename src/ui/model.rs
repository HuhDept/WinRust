//! Pure UI model for the dual-view installer: view modes, risk classification, quick presets, dynamic summaries,
//! purge confirmation guard, and popover/list geometry. Tested standalone via `[[test]] ui-model`.
#![allow(dead_code)]

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum ViewMode {
    Desktop,
    List,
}

impl ViewMode {
    pub(crate) const fn toggle(self) -> Self {
        match self {
            Self::Desktop => Self::List,
            Self::List => Self::Desktop,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Risk {
    /// Standalone app: leaves Windows intact.
    App,
    /// Replaces or changes parts of Windows, 100% reversible on uninstall.
    Replace,
    /// Permanent removal with no automatic undo (`purge`).
    Permanent,
}

impl Risk {
    pub(crate) const ALL: [Self; 3] = [Self::App, Self::Replace, Self::Permanent];
}

pub(crate) fn risk_of(name: &str) -> Risk {
    match name {
        "rust-settings" | "photoview" | "wiztree" | "rust-shortcuts" | "mod-store" | "rust-explorer-app" => Risk::App,
        "purge" => Risk::Permanent,
        _ => Risk::Replace,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Preset {
    AppsOnly,
    Balanced,
    Ltsc,
}

impl Preset {
    pub(crate) const ALL: [Self; 3] = [Self::AppsOnly, Self::Balanced, Self::Ltsc];
}

/// Real, safe, reversible component sets for each quick preset. No preset ever enables `purge` or `rust-explorer` shell replacement.
pub(crate) fn preset_names(preset: Preset) -> &'static [&'static str] {
    match preset {
        Preset::AppsOnly => &[
            "rust-settings",
            "photoview",
            "wiztree",
            "rust-shortcuts",
            "rust-explorer-app",
        ],
        Preset::Balanced => &[
            "topbar",
            "rust-search",
            "rtaskmgr-win32",
            "rust-settings",
            "photoview",
            "wiztree",
            "rust-shortcuts",
            "rust-explorer-app",
        ],
        Preset::Ltsc => &[
            "topbar",
            "rust-search",
            "rtaskmgr-win32",
            "rust-explorer-app",
            "photoview",
            "wiztree",
            "rust-settings",
            "wintools",
            "debloat",
        ],
    }
}

pub(crate) fn preset_includes(preset: Preset, name: &str) -> bool {
    preset_names(preset).contains(&name)
}

/// Returns which preset exactly matches the currently selected component names (ignoring order), if any.
pub(crate) fn active_preset<'a>(selected: impl IntoIterator<Item = &'a str>) -> Option<Preset> {
    let sel: Vec<&str> = selected.into_iter().collect();
    Preset::ALL.into_iter().find(|&p| {
        let want = preset_names(p);
        sel.len() == want.len() && want.iter().all(|n| sel.contains(n))
    })
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct Summary {
    pub(crate) apps: usize,
    pub(crate) replace: usize,
    pub(crate) permanent: usize,
}

impl Summary {
    pub(crate) const fn total(self) -> usize {
        self.apps + self.replace + self.permanent
    }
}

pub(crate) fn summarize<'a>(selected: impl IntoIterator<Item = &'a str>) -> Summary {
    let mut s = Summary::default();
    for name in selected {
        match risk_of(name) {
            Risk::App => s.apps += 1,
            Risk::Replace => s.replace += 1,
            Risk::Permanent => s.permanent += 1,
        }
    }
    s
}

/// The only supported trial starts topbar; the UI must not offer it if the user has not selected topbar.
pub(crate) fn can_try_taskbar(updating: bool, any_installed: bool, topbar_selected: bool) -> bool {
    !updating && !any_installed && topbar_selected
}

/// True whenever `purge` is among the components about to be installed and therefore requires explicit danger confirmation.
pub(crate) fn needs_purge_confirmation<'a>(to_install: impl IntoIterator<Item = &'a str>) -> bool {
    to_install.into_iter().any(|name| risk_of(name) == Risk::Permanent)
}

/// Clamp a details popover anchored near `anchor` (`[l, t, r, b]`) into the desktop area `[bounds]`.
pub(crate) fn popover_rect(anchor: [f32; 4], pop_w: f32, pop_h: f32, bounds: [f32; 4]) -> [f32; 4] {
    let pad = 10.0;
    let mut left = anchor[2] - pop_w;
    let mut top = anchor[3] + 6.0;
    if top + pop_h > bounds[3] - pad {
        top = anchor[1] - pop_h - 6.0;
    }
    left = left.clamp(bounds[0] + pad, (bounds[2] - pad - pop_w).max(bounds[0] + pad));
    top = top.clamp(bounds[1] + pad, (bounds[3] - pad - pop_h).max(bounds[1] + pad));
    [left, top, left + pop_w, top + pop_h]
}

pub(crate) const LIST_ROW_H: f32 = 56.0;
pub(crate) const LIST_DETAIL_H: f32 = 104.0;
pub(crate) const LIST_DETAIL_BTN_H: f32 = 128.0;
pub(crate) const LIST_ROW_GAP: f32 = 6.0;
pub(crate) const LIST_SEC_HEAD_H: f32 = 28.0;
pub(crate) const LIST_SEC_GAP: f32 = 14.0;
pub(crate) const LIST_PAD_Y: f32 = 14.0;

pub(crate) const fn list_row_height(expanded: bool, has_settings: bool) -> f32 {
    if !expanded {
        LIST_ROW_H
    } else if has_settings {
        LIST_ROW_H + LIST_DETAIL_BTN_H
    } else {
        LIST_ROW_H + LIST_DETAIL_H
    }
}

pub(crate) fn max_scroll(content_h: f32, viewport_h: f32) -> i32 {
    ((content_h - viewport_h).ceil() as i32).max(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn trial_requires_explicit_taskbar_selection_on_a_fresh_install() {
        for updating in [false, true] {
            for installed in [false, true] {
                assert!(!can_try_taskbar(updating, installed, false));
                assert_eq!(can_try_taskbar(updating, installed, true), !updating && !installed);
            }
        }
        // Apps Only must not offer a taskbar trial; Balanced and LTSC explicitly select it.
        for preset in Preset::ALL {
            assert_eq!(can_try_taskbar(false, false, preset_includes(preset, "topbar")), preset != Preset::AppsOnly);
        }
    }

    #[test]
    fn view_mode_toggles_cleanly() {
        assert_eq!(ViewMode::Desktop.toggle(), ViewMode::List);
        assert_eq!(ViewMode::List.toggle(), ViewMode::Desktop);
    }

    #[test]
    fn risk_classification_matches_all_twelve_plugins() {
        for app in ["rust-settings", "photoview", "wiztree", "rust-shortcuts", "mod-store", "rust-explorer-app"] {
            assert_eq!(risk_of(app), Risk::App, "{app}");
        }
        for rep in ["topbar", "rust-explorer", "rust-search", "rtaskmgr-win32", "wintools", "debloat"] {
            assert_eq!(risk_of(rep), Risk::Replace, "{rep}");
        }
        assert_eq!(risk_of("purge"), Risk::Permanent);
    }

    #[test]
    fn no_preset_ever_selects_purge_or_explorer_shell() {
        for preset in Preset::ALL {
            assert!(!preset_includes(preset, "purge"), "{preset:?} must never auto-select purge");
            assert!(!preset_includes(preset, "rust-explorer"), "{preset:?} must not auto-replace explorer.exe shell");
            assert!(!preset_names(preset).is_empty());
        }
    }

    #[test]
    fn apps_only_preset_contains_only_standalone_apps() {
        for &name in preset_names(Preset::AppsOnly) {
            assert_eq!(risk_of(name), Risk::App, "{name} should be standalone app");
        }
        assert_eq!(active_preset(preset_names(Preset::AppsOnly).iter().copied()), Some(Preset::AppsOnly));
    }

    #[test]
    fn ltsc_preset_is_reversible_and_distinct_from_balanced() {
        assert_ne!(preset_names(Preset::Ltsc), preset_names(Preset::Balanced));
        assert!(preset_includes(Preset::Ltsc, "debloat"));
        assert!(preset_includes(Preset::Ltsc, "wintools"));
        assert!(preset_includes(Preset::Ltsc, "rust-explorer-app"));
        assert!(!preset_includes(Preset::Ltsc, "purge"));
        assert_eq!(active_preset(preset_names(Preset::Ltsc).iter().copied()), Some(Preset::Ltsc));
        assert_eq!(active_preset(["topbar", "purge"]), None);
    }

    #[test]
    fn summary_counts_each_risk_bucket() {
        let s = summarize(["rust-settings", "photoview", "topbar", "rust-search", "purge"]);
        assert_eq!(s, Summary { apps: 2, replace: 2, permanent: 1 });
        assert_eq!(s.total(), 5);
        assert_eq!(summarize(std::iter::empty()), Summary::default());
    }

    #[test]
    fn purge_confirmation_guard_detects_permanent_items() {
        assert!(!needs_purge_confirmation(["rust-settings", "topbar", "debloat"]));
        assert!(needs_purge_confirmation(["topbar", "purge"]));
        assert!(needs_purge_confirmation(["purge"]));
    }

    #[test]
    fn popover_stays_within_bounds_even_near_edges() {
        let bounds = [0.0, 44.0, 980.0, 638.0];
        let p_top_left = popover_rect([20.0, 58.0, 40.0, 80.0], 290.0, 170.0, bounds);
        assert!(p_top_left[0] >= bounds[0] && p_top_left[2] <= bounds[2]);
        assert!(p_top_left[1] >= bounds[1] && p_top_left[3] <= bounds[3]);

        // Near taskbar at bottom right -> flips above anchor
        let p_bottom = popover_rect([910.0, 600.0, 936.0, 626.0], 290.0, 170.0, bounds);
        assert!(p_bottom[3] <= 600.0);
        assert!(p_bottom[0] >= bounds[0] && p_bottom[2] <= bounds[2]);
    }

    #[test]
    fn list_scroll_clamps_to_zero_when_content_fits() {
        assert_eq!(max_scroll(400.0, 560.0), 0);
        assert_eq!(max_scroll(812.4, 560.0), 253);
        assert!(list_row_height(true, true) > list_row_height(true, false));
        assert!(list_row_height(true, false) > list_row_height(false, false));
    }
}
