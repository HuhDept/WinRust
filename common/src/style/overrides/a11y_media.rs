//! Accessibility & media-domain overrides layered over `UserOverrides`. All fields are `Option`
//! with `Default = None`, so adding them is a zero-regression change for the 15 original themes.

/// A11y/media-specific user overrides (opt-in).
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct A11yMediaOverrides {
    pub hc_override_system: Option<bool>,
    pub era_sounds_enabled: Option<bool>,
    pub era_sound_pack: Option<String>,
    pub era_cursors_enabled: Option<bool>,
    pub era_cursor_pack: Option<String>,
    pub era_cursors_apply_system: Option<bool>,
    pub motion_instant: Option<bool>,
    pub conscious_scrollbars: Option<bool>,
}

impl A11yMediaOverrides {
    /// Returns `true` when no a11y/media override is set.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}
