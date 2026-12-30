//! High-contrast source resolution + render policy. Pure, no Win32 calls except the message matcher.

use windows_sys::Win32::UI::WindowsAndMessaging::{
    WM_SETTINGCHANGE, WM_SYSCOLORCHANGE, WM_THEMECHANGE,
};

/// The channels Windows exposes through `GetSysColor` (COLORREF, `0x00BBGGRR`).
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct SystemHighContrastColors {
    pub window: u32,
    pub window_text: u32,
    pub active_text: u32,
    pub inactive_text: u32,
    pub highlight: u32,
    pub highlight_text: u32,
    pub button_face: u32,
    pub button_text: u32,
    pub gray_text: u32,
    pub hot_light: u32,
}

impl SystemHighContrastColors {
    pub fn empty() -> Self {
        Self::default()
    }
}

/// Where the HC colours come from.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum HighContrastSource {
    /// Live OS system colours (`GetSysColor`).
    #[default]
    SystemLive,
    /// One of the built-in Win11 presets.
    Preset,
    /// High contrast is off.
    Off,
}

/// Render policy derived from the active HC source. Programs apply it to every surface.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct HighContrastRenderPolicy {
    pub enabled: bool,
    pub source: HighContrastSource,
    pub disable_transparency: bool,
    pub disable_blur: bool,
    pub disable_acrylic: bool,
    pub disable_gradients: bool,
    pub disable_9slice: bool,
    pub disable_reveal: bool,
    pub disable_shadows: bool,
    /// Minimum border thickness, in dip.
    pub min_border_dip: f32,
    /// Focus ring thickness, in dip.
    pub focus_ring_dip: f32,
}

impl Default for HighContrastRenderPolicy {
    fn default() -> Self {
        Self {
            enabled: false,
            source: HighContrastSource::Off,
            disable_transparency: false,
            disable_blur: false,
            disable_acrylic: false,
            disable_gradients: false,
            disable_9slice: false,
            disable_reveal: false,
            disable_shadows: false,
            min_border_dip: 1.0,
            focus_ring_dip: 2.0,
        }
    }
}

/// Resolve the effective HC source. When OS HC is active and not overridden, `SystemLive` always wins.
pub fn resolve_hc_source(os_hc_active: bool, override_system: bool) -> HighContrastSource {
    if os_hc_active && !override_system {
        return HighContrastSource::SystemLive;
    }
    if override_system {
        return HighContrastSource::Preset;
    }
    HighContrastSource::Off
}

/// Build the render policy for a given source. Always kills transparency/blur/acrylic/gradients/9-slice/reveal/shadows
/// and forces `min_border_dip = 1`, `focus_ring_dip = 2`.
pub fn hc_render_policy(source: HighContrastSource) -> HighContrastRenderPolicy {
    let enabled = matches!(source, HighContrastSource::SystemLive | HighContrastSource::Preset);
    let mut p = HighContrastRenderPolicy::default();
    p.enabled = enabled;
    p.source = source;
    p.disable_transparency = enabled;
    p.disable_blur = enabled;
    p.disable_acrylic = enabled;
    p.disable_gradients = enabled;
    p.disable_9slice = enabled;
    p.disable_reveal = enabled;
    p.disable_shadows = enabled;
    p.min_border_dip = 1.0;
    p.focus_ring_dip = 2.0;
    p
}

/// `true` when `msg`/`lparam_str` is one of the HC-change triads
/// (`WM_SYSCOLORCHANGE`, `WM_THEMECHANGED`, `WM_SETTINGCHANGE`).
pub fn is_hc_change_message(msg: u32, lparam_str: &str) -> bool {
    match msg {
        WM_SYSCOLORCHANGE => true,
        WM_THEMECHANGED => true,
        WM_SETTINGCHANGE => {
            let s = lparam_str;
            s.eq_ignore_ascii_case("ImmersiveColorSet")
                || s.eq_ignore_ascii_case("HighContrast")
                || s.eq_ignore_ascii_case("ContrastScheme")
        }
        _ => false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn os_hc_active_wins_over_override() {
        assert_eq!(
            resolve_hc_source(true, true),
            HighContrastSource::SystemLive,
            "os_hc_active && !override_system => SystemLive"
        );
        assert_eq!(resolve_hc_source(true, false), HighContrastSource::SystemLive);
    }

    #[test]
    fn override_system_without_os_hc_is_preset() {
        assert_eq!(resolve_hc_source(false, true), HighContrastSource::Preset);
    }

    #[test]
    fn neither_is_off() {
        assert_eq!(resolve_hc_source(false, false), HighContrastSource::Off);
    }

    #[test]
    fn render_policy_disables_everything_and_forces_thickness() {
        let p = hc_render_policy(HighContrastSource::SystemLive);
        assert!(p.enabled);
        assert_eq!(p.source, HighContrastSource::SystemLive);
        assert!(p.disable_transparency && p.disable_blur && p.disable_acrylic);
        assert!(p.disable_gradients && p.disable_9slice && p.disable_reveal && p.disable_shadows);
        assert!((p.min_border_dip - 1.0).abs() < f32::EPSILON);
        assert!((p.focus_ring_dip - 2.0).abs() < f32::EPSILON);

        let off = hc_render_policy(HighContrastSource::Off);
        assert!(!off.enabled);
        assert!(!off.disable_transparency);
    }

    #[test]
    fn hc_change_message_matches_the_triad() {
        assert!(is_hc_change_message(WM_SYSCOLORCHANGE, ""));
        assert!(is_hc_change_message(WM_THEMECHANGE, ""));
        assert!(is_hc_change_message(WM_SETTINGCHANGE, "ImmersiveColorSet"));
        assert!(is_hc_change_message(WM_SETTINGCHANGE, "HighContrast"));
        assert!(is_hc_change_message(WM_SETTINGCHANGE, "ContrastScheme"));
        assert!(!is_hc_change_message(WM_SETTINGCHANGE, "Wallpaper"));
        assert!(!is_hc_change_message(0x0000, ""));
    }
}
