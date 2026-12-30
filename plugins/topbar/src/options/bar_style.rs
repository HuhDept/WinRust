//! Style-dependent bar flags, Start layout choices and bar metrics.

use super::*;
use i18n::style::{BarLayoutMode, BarSurfaceKind, LabelCombineMode, ResolvedTheme, SearchMode, StartMenuKind, TaskbarAppsStyle, ToolsPlacement, UserOverrides};

/// Windows 7 look family: every taskbar button is a wide pane with the app's name on it, a two-column Start menu and a
/// taskbar with its tools behind one dropdown.
pub(crate) fn win7() -> bool {
    style().is_win7()
}

/// Whether the bar surface uses a Windows 7 surface (`Win7Aero` or `Win7Dark`).
pub(crate) fn win7_bar_surface() -> bool {
    matches!(i18n::style::resolved_bar().bar_surface, BarSurfaceKind::Win7Aero | BarSurfaceKind::Win7Dark)
}

/// The Aero look of the Windows 7 style: a glass bar, a round Start orb and a tile under each running app. The
/// Win7 dark style has the same taskbar and Start menu without them.
pub(crate) fn win7_aero() -> bool {
    i18n::style::resolved_bar().bar_surface == BarSurfaceKind::Win7Aero
}

/// Whether the bar renders with Liquid Glass (`BarSurfaceKind::LiquidGlass`).
pub(crate) fn liquid_bar() -> bool {
    i18n::style::resolved_bar().bar_surface == BarSurfaceKind::LiquidGlass
}

/// Whether the bar uses Caelestia vertical rail geometry / surface.
pub(crate) fn caelestia_bar() -> bool {
    let r = i18n::style::resolved_bar();
    r.layout_mode == BarLayoutMode::VerticalRail || r.bar_surface == BarSurfaceKind::CaelestiaBar
}

/// Whether the Show Desktop sliver at the bar's right end is enabled (horizontal bar only).
pub(crate) fn show_desktop_sliver() -> bool {
    i18n::style::resolved_bar().show_desktop_sliver && !vert()
}

/// Whether combined buttons carry app labels by default (e.g. Win7 or `label_combine = Titles`).
pub(crate) fn labeled_combined() -> bool {
    i18n::style::resolved_bar().label_combine == LabelCombineMode::Titles
}

/// Pure resolution for the active Start menu layout:
/// `user_overrides.start_mode > Opt::StartWin7 > resolved.start_mode`.
/// No preset may veto an explicit `start_mode` override.
pub(crate) fn start_mode_for(
    resolved: &ResolvedTheme,
    user_overrides: &UserOverrides,
    opt_start_win7: bool,
) -> StartMenuKind {
    if let Some(m) = user_overrides.start_mode {
        return m;
    }
    if opt_start_win7 {
        return StartMenuKind::Win7;
    }
    resolved.start_mode
}

/// Active Start menu layout family (`Win11`, `Win7`, `WinXpCascade`, `Mac`, or `Metro`).
pub(crate) fn start_mode() -> StartMenuKind {
    start_mode_for(&i18n::style::resolved_bar(), &i18n::style::user_overrides(), opt(Opt::StartWin7) != 0)
}

/// Windows 7 two-column Start menu.
pub(crate) fn start_win7() -> bool { start_mode() == StartMenuKind::Win7 }
/// Windows XP two-column cascade Start menu.
pub(crate) fn start_xp() -> bool { start_mode() == StartMenuKind::WinXpCascade }
/// macOS Start layout.
pub(crate) fn start_mac() -> bool { start_mode() == StartMenuKind::Mac }
/// Windows 8 / 8.1 Metro tile Start menu: active by default when `start_mode() == StartMenuKind::Metro`,
/// or opt-in via `Opt::StartMetro` on non-classic-override styles (`Win11` / `Mac`).
pub(crate) fn start_metro() -> bool { start_metro_for(start_mode(), opt(Opt::StartMetro)) }
pub(crate) fn start_metro_for(mode: StartMenuKind, opt_val: u32) -> bool {
    mode == StartMenuKind::Metro
        || (!matches!(mode, StartMenuKind::Win7 | StartMenuKind::WinXpCascade | StartMenuKind::Win10Hybrid) && opt_val != 0)
}
#[cfg(test)]
pub(crate) fn start_metro_of(is_win7: bool, opt_val: u32) -> bool { !is_win7 && opt_val != 0 }
/// Full-screen Windows 8.1 Metro Start screen: on by default (0 or 1) when Metro Start is active; 2 selects compact mode.
pub(crate) fn start_metro_full() -> bool { start_metro_full_of(start_metro(), opt(Opt::StartMetroFull)) }
pub(crate) fn start_metro_full_of(is_metro: bool, opt_val: u32) -> bool { is_metro && opt_val != 2 }
/// Next `Opt::StartMetroFull` value when the user clicks the Metro Fullscreen toggle.
pub(crate) fn next_metro_full_opt(is_metro: bool, cur_full_opt: u32) -> u32 {
    if !is_metro { 1 } else if cur_full_opt != 2 { 2 } else { 1 }
}

/// Pure rule for whether the Settings gear sits on the bar.
pub(crate) fn gear_on_bar_for(
    no_gear_opt: bool,
    resolved_gear: bool,
    tools: ToolsPlacement,
    gear_override: Option<bool>,
    tools_overridden: bool,
) -> bool {
    if no_gear_opt {
        return false;
    }
    if let Some(explicit) = gear_override {
        return explicit;
    }
    if matches!(tools, ToolsPlacement::Win7Dropdown | ToolsPlacement::DockMinimal) {
        return false;
    }
    resolved_gear || tools_overridden
}

/// Whether the Settings gear shows at the bar's left end.
pub(crate) fn gear_on_bar() -> bool {
    let r = i18n::style::resolved_bar();
    let ov = i18n::style::user_overrides();
    gear_on_bar_for(opt(Opt::NoGear) != 0, r.gear_on_bar, r.tools_placement, ov.gear_on_bar, ov.tools_placement.is_some())
}

/// Bar button width limits in bar pixels for the current style and bar size: (smallest compact, largest compact,
/// largest labeled). The Windows 7 surface is slimmer, so more of the taskbar fits on one row.
pub(crate) fn bar_button_limits() -> (i32, i32, i32) {
    let s = i18n::style::bar_size() as usize % 4;
    if win7_bar_surface() {
        (sc(14), sc(36 + [-4, 0, 6, -8][s]), sc(124 + [-12, 0, 16, -20][s]))
    } else {
        (sc(16), sc(44 + [-6, 0, 8, -12][s] + spacing_delta()), sc(160 + [-12, 0, 20, -24][s]))
    }
}

/// Gap between the bar's app buttons.
pub(crate) fn bar_gap() -> i32 {
    sc(if side_titles() { 2 } else if win7_bar_surface() { 3 } else { 4 })
}

/// Whether app buttons draw their title. `Titles` always does (vertical bars of the second monitors too),
/// `Icons` never does, `Combined` follows `resolved_bar().label_combine` and the wide side bar.
pub(crate) fn labels_of(mode: ButtonMode, resolved_combine: LabelCombineMode, side_titles: bool, vertical: bool) -> bool {
    match mode {
        ButtonMode::Titles => true,
        ButtonMode::Icons => false,
        ButtonMode::Combined => match resolved_combine {
            LabelCombineMode::Titles => true,
            LabelCombineMode::Icons => false,
            LabelCombineMode::Combined => side_titles && vertical,
        },
    }
}

/// Whether XP-style wide text app buttons (`TaskbarAppsStyle::WideTextButtons`) are active.
pub(crate) fn xp_wide_apps() -> bool {
    i18n::style::resolved_bar().taskbar_apps_style == TaskbarAppsStyle::WideTextButtons
}

/// Whether the main bar's buttons get a label and a wide slot.
pub(crate) fn show_labels() -> bool {
    if vert() {
        return false;
    }
    let r = i18n::style::resolved_bar();
    if r.taskbar_apps_style == TaskbarAppsStyle::WideTextButtons && button_mode() != ButtonMode::Icons {
        return true;
    }
    labels_of(button_mode(), r.label_combine, side_titles(), false)
}

/// The same for a bar on the second monitors, which draws vertical rows too: `Titles` and the wide side bar
/// keep their labels there, `Icons` stays icon-only.
pub(crate) fn bar_labels() -> bool {
    let r = i18n::style::resolved_bar();
    if !vert() && r.taskbar_apps_style == TaskbarAppsStyle::WideTextButtons && button_mode() != ButtonMode::Icons {
        return true;
    }
    labels_of(button_mode(), r.label_combine, side_titles(), vert())
}

/// The width the show-desktop strip at the bar's right end takes in logical px (12 like Windows 7's own).
pub(crate) fn showdesk_w() -> i32 {
    12
}

fn search_mode_to_pair(mode: SearchMode) -> (bool, bool) {
    match mode {
        SearchMode::Hidden => (false, false),
        SearchMode::Icon => (true, false),
        SearchMode::Pill => (true, true),
    }
}

/// Pure precedence for Search on the bar: `user_override > opt_explicit > glass_fallback_if_mac > preset`.
///
/// Read-only fallback into `glass.txt` keeps existing `oxid-settings` users working without mirroring writes
/// between `topbar-*.txt` and `glass.txt`.
pub(crate) fn search_state_for(
    search_override: Option<SearchMode>,
    no_search_opt: bool,
    search_pill_opt: bool,
    is_mac_dock: bool,
    glass_search: u8,
    preset_search: SearchMode,
) -> (bool, bool) {
    if let Some(mode) = search_override {
        return search_mode_to_pair(mode);
    }
    if no_search_opt {
        return (false, false);
    }
    if search_pill_opt {
        return (true, true);
    }
    if is_mac_dock {
        return (glass_search != 0, glass_search == 1);
    }
    search_mode_to_pair(preset_search)
}

/// Effective Search state for the current bar style: `(shown, wide_pill)`.
pub(crate) fn search_state() -> (bool, bool) {
    let ov = i18n::style::user_overrides().search_mode;
    let preset = i18n::style::preset_for(i18n::style::bar_style()).bar.search_mode;
    search_state_for(ov, opt(Opt::NoSearch) != 0, opt(Opt::SearchPill) != 0, mac_dock(), i18n::style::glass_cfg().search, preset)
}

/// Pure precedence for Task View visibility: `opt_explicit > glass_fallback_if_mac > default(true)`.
pub(crate) fn taskview_shown_for(no_taskview_opt: bool, is_mac_dock: bool, glass_taskview: bool) -> bool {
    if no_taskview_opt {
        false
    } else if is_mac_dock {
        glass_taskview
    } else {
        true
    }
}

/// Effective Task View button visibility for the current bar style.
pub(crate) fn taskview_shown() -> bool {
    taskview_shown_for(opt(Opt::NoTaskView) != 0, mac_dock(), i18n::style::glass_cfg().taskview)
}

/// Pure precedence for Mod store banner visibility: `opt_explicit > glass_fallback_if_mac > default(true)`.
pub(crate) fn store_shown_for(no_store_opt: bool, is_mac: bool, glass_store: bool) -> bool {
    if no_store_opt {
        false
    } else if is_mac {
        glass_store
    } else {
        true
    }
}

/// Effective Mod store banner visibility in Start for the current bar style.
pub(crate) fn store_shown() -> bool {
    store_shown_for(opt(Opt::NoStore) != 0, start_mac(), i18n::style::glass_cfg().store)
}

/// Whether the bar reserves the show-desktop strip at its right end: styles with `show_desktop_sliver` always have one,
/// other horizontal styles when the user turns `Opt::ShowDeskButton` on.
pub(crate) fn showdesk_strip() -> bool {
    show_desktop_sliver() || (!vert() && !mac_dock() && opt(Opt::ShowDeskButton) != 0)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn labels_follow_the_button_mode_resolved_combine_and_side_bar() {
        use ButtonMode::*;
        // Combined: Win7-like Titles and the wide side bar label; plain Combined and Icons do not.
        assert!(!labels_of(Combined, LabelCombineMode::Combined, false, false));
        assert!(labels_of(Combined, LabelCombineMode::Titles, false, false));
        assert!(!labels_of(Combined, LabelCombineMode::Icons, false, false));
        assert!(!labels_of(Combined, LabelCombineMode::Combined, true, false)); // side-title means nothing on horizontal
        assert!(labels_of(Combined, LabelCombineMode::Combined, true, true));
        // Explicit Opt::NeverCombine overrides resolved_combine.
        assert!(labels_of(Titles, LabelCombineMode::Icons, false, false));
        assert!(labels_of(Titles, LabelCombineMode::Combined, false, true));
        assert!(!labels_of(Icons, LabelCombineMode::Titles, false, false));
        assert!(!labels_of(Icons, LabelCombineMode::Combined, true, true));
    }

    #[test]
    fn start_mode_precedence_respects_overrides_opt_and_preset() {
        use i18n::style::{Style, resolve};
        let empty = UserOverrides::default();
        // Default presets: Win7/Win7Dark -> Win7, Mac -> Mac, others -> Win11.
        assert_eq!(start_mode_for(&resolve(Style::Win7, &empty, &empty, true), &empty, false), StartMenuKind::Win7);
        assert_eq!(start_mode_for(&resolve(Style::Win7Dark, &empty, &empty, true), &empty, false), StartMenuKind::Win7);
        assert_eq!(start_mode_for(&resolve(Style::Mac, &empty, &empty, true), &empty, false), StartMenuKind::Mac);
        assert_eq!(start_mode_for(&resolve(Style::Normal, &empty, &empty, true), &empty, false), StartMenuKind::Win11);
        // Legacy Opt::StartWin7 enables Win7 Start on non-Win7 presets when no explicit override is set.
        assert_eq!(start_mode_for(&resolve(Style::Normal, &empty, &empty, true), &empty, true), StartMenuKind::Win7);
        assert_eq!(start_mode_for(&resolve(Style::Mac, &empty, &empty, true), &empty, true), StartMenuKind::Win7);
        // Explicit user override beats both preset and legacy Opt::StartWin7.
        let ov_win11 = UserOverrides { start_mode: Some(StartMenuKind::Win11), ..Default::default() };
        assert_eq!(start_mode_for(&resolve(Style::Win7, &empty, &ov_win11, true), &ov_win11, true), StartMenuKind::Win11);
        let ov_win7 = UserOverrides { start_mode: Some(StartMenuKind::Win7), ..Default::default() };
        assert_eq!(start_mode_for(&resolve(Style::Normal, &empty, &ov_win7, true), &ov_win7, false), StartMenuKind::Win7);
        let ov_mac = UserOverrides { start_mode: Some(StartMenuKind::Mac), ..Default::default() };
        assert_eq!(start_mode_for(&resolve(Style::Win7, &empty, &ov_mac, true), &ov_mac, true), StartMenuKind::Mac);
        let ov_metro = UserOverrides { start_mode: Some(StartMenuKind::Metro), ..Default::default() };
        assert_eq!(start_mode_for(&resolve(Style::Win7, &empty, &ov_metro, true), &ov_metro, false), StartMenuKind::Metro);
        // WinXpClassic defaults to WinXpCascade, and WinXpCascade can be forced on any preset.
        assert_eq!(start_mode_for(&resolve(Style::WinXpClassic, &empty, &empty, true), &empty, false), StartMenuKind::WinXpCascade);
        let ov_xp = UserOverrides { start_mode: Some(StartMenuKind::WinXpCascade), ..Default::default() };
        assert_eq!(start_mode_for(&resolve(Style::Normal, &empty, &ov_xp, true), &ov_xp, true), StartMenuKind::WinXpCascade);

        // Win8Classic and Win81Classic default to Metro Start without needing legacy Opt::StartMetro.
        for s in [Style::Win8Classic, Style::Win81Classic] {
            let m = start_mode_for(&resolve(s, &empty, &empty, true), &empty, false);
            assert_eq!(m, StartMenuKind::Metro, "{s:?} must resolve to StartMenuKind::Metro");
            assert!(start_metro_for(m, 0), "{s:?} must activate Metro Start when Opt::StartMetro is 0");
        }
        // Classic WinXP, Win7, and Win10Hybrid are never hijacked by legacy Opt::StartMetro.
        assert!(!start_metro_for(StartMenuKind::WinXpCascade, 1));
        assert!(!start_metro_for(StartMenuKind::Win7, 1));
        assert!(!start_metro_for(StartMenuKind::Win10Hybrid, 1));
        // Modern presets still allow opt-in Metro Start via Opt::StartMetro.
        assert!(!start_metro_for(StartMenuKind::Win11, 0));
        assert!(start_metro_for(StartMenuKind::Win11, 1));
    }

    #[test]
    fn read_only_precedence_replaces_sync_glass_opt() {
        // user_override beats opt_explicit, glass_cfg, and preset
        assert_eq!(search_state_for(Some(SearchMode::Pill), true, false, true, 0, SearchMode::Icon), (true, true));
        assert_eq!(search_state_for(Some(SearchMode::Hidden), false, true, true, 1, SearchMode::Pill), (false, false));
        assert_eq!(search_state_for(Some(SearchMode::Icon), false, true, false, 1, SearchMode::Pill), (true, false));
        // opt_explicit beats glass_cfg and preset without writing glass.txt
        assert_eq!(search_state_for(None, true, false, true, 1, SearchMode::Pill), (false, false));
        assert_eq!(search_state_for(None, false, true, false, 0, SearchMode::Icon), (true, true));
        // glass_cfg fallback applies only for MacDock when no override or opt is set
        assert_eq!(search_state_for(None, false, false, true, 0, SearchMode::Pill), (false, false));
        assert_eq!(search_state_for(None, false, false, true, 1, SearchMode::Pill), (true, true));
        assert_eq!(search_state_for(None, false, false, true, 2, SearchMode::Pill), (true, false));
        // non-Mac falls back to preset
        assert_eq!(search_state_for(None, false, false, false, 0, SearchMode::Icon), (true, false));
        assert_eq!(search_state_for(None, false, false, false, 0, SearchMode::Pill), (true, true));
        // taskview and store respect opt_explicit > glass_fallback_if_mac > default
        assert!(!taskview_shown_for(true, true, true));
        assert!(!taskview_shown_for(false, true, false));
        assert!(taskview_shown_for(false, true, true));
        assert!(taskview_shown_for(false, false, false));
        assert!(!store_shown_for(true, true, true));
        assert!(!store_shown_for(false, true, false));
        assert!(store_shown_for(false, true, true));
        assert!(store_shown_for(false, false, false));
    }
}
